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

use super::super::sent::{Receipt, Sent};
use super::super::tunnels::Tunnels;
use super::{Pool, Stream};

/// How long the server may take to open a channel to another host.
const DIRECT_LIMIT: Duration = Duration::from_secs(60);

impl Upstream for Pool {
    fn session(&self, say: Say) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(self.lease(None, None, say))
    }

    fn direct(&self, to: (String, u32), from: (String, u32)) -> BoxFuture<'_, Result<Lease, Refused>> {
        let shown = podssh_ws::dial::authority(&to.0, to.1 as u16);
        Box::pin(async move {
            let target = Target::Tcp(to.clone(), from.clone());
            let opened = self.stream(&shown, target, None).await;
            let here = to.0 == "localhost" || to.0 == "::1" || to.0.starts_with("127.");
            match (opened, self.tunnels.get().and_then(Weak::upgrade)) {
                (Err(refused), Some(tunnels)) if refused.code == "forward_refused" && here => {
                    self.stream(&shown, Target::Tcp(to, from), Some(&tunnels)).await
                }
                (opened, _) => opened,
            }
        })
    }

    fn direct_path(&self, path: String) -> BoxFuture<'_, Result<Lease, Refused>> {
        let shown = podssh_ws::text::one_line(&path);
        Box::pin(async move { self.stream(&shown, Target::Path(path), None).await })
    }

    fn listen(&self, address: String, port: u32, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        Box::pin(self.lent(At::Port(address, port), sink))
    }

    fn listen_path(&self, path: String, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        Box::pin(self.lent(At::Path(path), sink))
    }
}

enum Target {
    Tcp((String, u32), (String, u32)),
    Path(String),
}

impl Pool {
    async fn lent(&self, at: At, sink: Sink) -> Result<Listening, Refused> {
        self.log.verbose(&format!("mux: a client asked the far side to listen on {at}"));
        self.gate.check_async().await?;
        match self.tunnels.get().and_then(Weak::upgrade) {
            Some(tunnels) => tunnels.lend(at, sink).await,
            None => Err(Refused::new("not_running", Kind::Retry, "the mux is ending")),
        }
    }

    async fn stream(&self, shown: &str, target: Target, helper: Option<&Tunnels>) -> Result<Lease, Refused> {
        // Probe before an open can have a side effect. Only this question can
        // move to a replacement connection without an ambiguous target connect.
        use crate::mux::engine::link::Conn;
        let connection = async {
            loop {
                let conn = self.current(None, Arc::new(|_| {})).await?;
                tokio::select! {
                    answer = conn.probe() => {
                        if answer.is_ok() { return Ok(conn); }
                        self.left(&conn, "connection ended before stream dispatch".into()).await?;
                    }
                    () = self.link.moved(&conn) => {}
                    () = self.sent.until_shut() => return Err(super::super::places::ending()),
                    why = self.gate.shuts() => return Err(why),
                }
            }
        };
        let conn = tokio::time::timeout(DIRECT_LIMIT, connection)
            .await
            .map_err(|_| Refused::new("forward_target_down", Kind::Retry, "no answer before the stream open"))??;
        let place = Stream { _work: conn.work(), conn: conn.clone(), gate: self.gate.clone(), sent: self.sent.clone() };
        let open = async {
            if let Some(tunnels) = helper {
                let helper = conn.side.helper(tunnels.marks()).await?;
                self.open(helper.handle(), shown, target, true).await
            } else {
                self.open(&conn.ssh, shown, target, false).await
            }
        };
        let channel = tokio::time::timeout(DIRECT_LIMIT, open).await.map_err(|_| {
            Refused::new("forward_target_down", Kind::Refused, format!("{shown}: open timed out; outcome unknown"))
        })??;
        Ok(Lease::new(channel, place))
    }

    async fn open<H: russh::client::Handler>(
        &self,
        ssh: &russh::client::Handle<H>,
        shown: &str,
        target: Target,
        helper: bool,
    ) -> Result<Channel<Msg>, Refused> {
        let (send, answer) = ssh
            .reserve_open(move |channel_ref| match target {
                Target::Path(socket_path) => Msg::ChannelOpenDirectStreamLocal { socket_path, channel_ref },
                Target::Tcp((host_to_connect, port_to_connect), (originator_address, originator_port)) => {
                    Msg::ChannelOpenDirectTcpIp {
                        host_to_connect,
                        port_to_connect,
                        originator_address,
                        originator_port,
                        channel_ref,
                    }
                }
            })
            .await
            .map_err(|_| Refused::new("forward_target_down", Kind::Retry, "the writer closed before dispatch"))?;
        let receipt = {
            let _permission = self.gate.permission().await?;
            dispatch(&self.sent, send)?
        };
        let (opened, said) = podssh_ssh::refusal::open(answer).await;
        // An open reply ends uncertainty about a later target connect.
        if opened.is_ok() || !helper && matches!(opened, Err(russh::Error::ChannelOpenFailure(_))) {
            receipt.over();
        }
        opened.map_err(|e| {
            let text = format!("{shown}: {}", podssh_ssh::refusal::describe(&e, said.as_deref()));
            match e {
                _ if helper => Refused::new("forward_target_down", Kind::Refused, format!("{text}; outcome unknown")),
                russh::Error::ChannelOpenFailure(reason) => {
                    let (code, kind) = match reason {
                        russh::ChannelOpenFailure::AdministrativelyProhibited => ("forward_refused", Kind::Refused),
                        _ => ("forward_target_down", Kind::Retry),
                    };
                    Refused { open: Some(reason), ..Refused::new(code, kind, text) }
                }
                _ => Refused::new("forward_target_down", Kind::Refused, format!("{text}; outcome unknown")),
            }
        })
    }
}

fn dispatch(sent: &Arc<Sent>, send: impl FnOnce()) -> Result<Receipt, Refused> {
    let receipt = sent.admit(None, Box::new(|| false)).ok_or_else(super::super::places::ending)?;
    send();
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopped_stream_never_hands_off() {
        let sent = Arc::new(Sent::default());
        let first = dispatch(&sent, || {}).unwrap();
        sent.shut();
        assert!(dispatch(&sent, || panic!("late stream")).is_err());
        drop(first);
        assert_eq!(sent.left().rows.len(), 1);
    }
}
