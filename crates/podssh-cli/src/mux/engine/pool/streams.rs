//! The streams of a pool: channels to other hosts and to Unix sockets of the
//! far side, and the listeners there that a client asks for.

use std::sync::{Arc, Weak};
use std::time::Duration;

use futures_util::future::BoxFuture;
use podssh_ssh::russh;
use podssh_ssh::russh::client::Msg;
use podssh_ssh::russh::Channel;
use podssh_ssh::warm::listeners::At;
use podssh_ssh::warm::upstream::{Kind, Lease, Listening, Refused, Say, Sink, Upstream};

use super::super::tunnels::Tunnels;
use super::{Pool, Ssh, Stream};

/// How long the server may take to open a channel to another host.
const DIRECT_LIMIT: Duration = Duration::from_secs(60);

impl Upstream for Pool {
    fn session(&self, say: Say) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(self.lease(None, None, say))
    }

    fn direct(&self, to: (String, u32), from: (String, u32)) -> BoxFuture<'_, Result<Lease, Refused>> {
        let shown = podssh_ws::dial::authority(&to.0, to.1 as u16);
        Box::pin(async move {
            let opened = self
                .stream(shown.clone(), |ssh| {
                    let (to, from) = (to.clone(), from.clone());
                    Box::pin(async move { ssh.channel_open_direct_tcpip(to.0, to.1, from.0, from.1).await })
                })
                .await;
            let here = to.0 == "localhost" || to.0 == "::1" || to.0.starts_with("127.");
            match (opened, self.tunnels.get().and_then(Weak::upgrade)) {
                (Err(refused), Some(tunnels)) if refused.code == "forward_refused" && here => {
                    self.by_helper(&tunnels, shown, to, from).await
                }
                (opened, _) => opened,
            }
        })
    }

    fn direct_path(&self, path: String) -> BoxFuture<'_, Result<Lease, Refused>> {
        let shown = podssh_ws::text::one_line(&path);
        Box::pin(self.stream(shown, move |ssh| {
            let path = path.clone();
            Box::pin(async move { ssh.channel_open_direct_streamlocal(path).await })
        }))
    }

    fn listen(&self, address: String, port: u32, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        Box::pin(self.lent(At::Port(address, port), sink))
    }

    fn listen_path(&self, path: String, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        Box::pin(self.lent(At::Path(path), sink))
    }
}

type Opening = BoxFuture<'static, Result<Channel<Msg>, russh::Error>>;

impl Pool {
    async fn lent(&self, at: At, sink: Sink) -> Result<Listening, Refused> {
        self.log.verbose(&format!("mux: a client asked the far side to listen on {at}"));
        self.gate.check()?;
        match self.tunnels.get().and_then(Weak::upgrade) {
            Some(tunnels) => tunnels.lend(at, sink).await,
            None => Err(Refused::new("not_running", Kind::Retry, "the mux is ending")),
        }
    }

    /// A stream to the machine's own loopback through the helper, where the
    /// server forbids each.
    async fn by_helper(
        &self,
        tunnels: &Tunnels,
        shown: String,
        to: (String, u32),
        from: (String, u32),
    ) -> Result<Lease, Refused> {
        let conn = self.current(None, Arc::new(|_| {})).await?;
        let place = Stream { _work: conn.work(), conn: conn.clone(), gate: self.gate.clone() };
        let helper = conn.side.helper(tunnels.marks()).await?;
        self.gate.check()?;
        let opening = helper.handle().channel_open_direct_tcpip(to.0.as_str(), to.1, from.0.as_str(), from.1);
        let (opened, said) = podssh_ssh::refusal::open(opening).await;
        opened.map(|channel| Lease::new(channel, place)).map_err(|e| {
            let text = format!("{shown}: {}", podssh_ssh::refusal::describe(&e, said.as_deref()));
            let open = if let russh::Error::ChannelOpenFailure(reason) = e { Some(reason) } else { None };
            Refused { open, ..Refused::new("forward_target_down", Kind::Retry, text) }
        })
    }

    /// A stream to `shown`, which `open` opens on the connection that serves:
    /// on the next one where that broke before the server answered.
    async fn stream(&self, shown: String, open: impl Fn(Ssh) -> Opening + Send + Sync) -> Result<Lease, Refused> {
        loop {
            let conn = self.current(None, Arc::new(|_| {})).await?;
            let place = Stream { _work: conn.work(), conn: conn.clone(), gate: self.gate.clone() };
            let opened = tokio::time::timeout(DIRECT_LIMIT, podssh_ssh::refusal::open(open(conn.ssh.clone()))).await;
            let (e, said) = match opened {
                Ok((Ok(channel), _)) => return Ok(Lease::new(channel, place)),
                Ok((Err(e), said)) => (e, said),
                Err(_) => {
                    let text = format!("{shown}: no answer from the server within {} s", DIRECT_LIMIT.as_secs());
                    return Err(Refused::new("forward_target_down", Kind::Retry, text));
                }
            };
            let text = format!("{shown}: {}", podssh_ssh::refusal::describe(&e, said.as_deref()));
            let russh::Error::ChannelOpenFailure(reason) = e else {
                self.left(&conn, text).await?;
                continue;
            };
            let (code, kind) = match reason {
                russh::ChannelOpenFailure::AdministrativelyProhibited => ("forward_refused", Kind::Refused),
                _ => ("forward_target_down", Kind::Retry),
            };
            return Err(Refused { open: Some(reason), ..Refused::new(code, kind, text) });
        }
    }
}
