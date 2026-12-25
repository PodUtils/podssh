//! What the engine's clients get from its connection: sessions, some open
//! before they are asked for ([`podssh_ssh::warm::sessions`]), and channels
//! to other hosts. The commands of `exec` and the SSH server on the local
//! stream both ask here ([`Upstream`]). At the server's limit of sessions a
//! client waits here, and hears why every few seconds.

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use podssh_ssh::russh::client::Msg;
use podssh_ssh::russh::{self, Channel};
use podssh_ssh::warm::sessions::{self, Counts, NotOpened, Russh, Sessions};
use podssh_ssh::warm::upstream::{self, Kind, Lease, Listening, Refused, Say, Sink, Upstream};
use podssh_ssh::Log;
use tokio::time::Instant;

use super::conn::Conn;

/// How often a client that waits hears why.
const SAY_EVERY: Duration = Duration::from_secs(5);
/// How often a connection is looked at with no session open on it.
const LOOK: Duration = Duration::from_secs(5);
/// How long the server may take to open a channel to another host.
const DIRECT_LIMIT: Duration = Duration::from_secs(60);

pub(super) struct Pool {
    conn: Conn,
    sessions: Sessions<Russh<Conn>>,
    host: String,
    log: Arc<Log>,
}

impl Pool {
    /// The pool of `conn`, with `ahead` sessions open before they are asked
    /// for, and its opener on a task of its own.
    pub(super) fn start(conn: Conn, host: &str, ahead: usize, log: &Arc<Log>) -> Arc<Pool> {
        let (sessions, opener) = Sessions::new(Russh(conn.clone()), ahead);
        tokio::spawn(opener);
        Arc::new(Pool { conn, sessions, host: host.to_string(), log: log.clone() })
    }

    /// The numbers of now, for the status.
    #[allow(dead_code)]
    pub(super) fn counts(&self) -> Counts {
        self.sessions.counts()
    }

    /// Until the connection has ended: a session that waits open hears it. The
    /// look now and then is for a pool that has none.
    pub(super) async fn closed(&self) {
        while !self.conn.is_closed() {
            tokio::select! {
                () = self.sessions.ended() => return,
                () = tokio::time::sleep(LOOK) => {}
            }
        }
    }

    /// The connection ended: no client waits for it any more.
    pub(super) fn end(&self, why: &str) {
        self.sessions.end(why);
    }

    /// Why a client waits, in words.
    fn why_waiting(&self) -> String {
        match self.sessions.counts().most {
            Some(most) => format!("the server takes {most} sessions at once, and each is in use"),
            None => "the server has not opened the session yet".into(),
        }
    }
}

/// The place of a session, as its client holds it.
struct Held {
    _place: sessions::Place<Russh<Conn>>,
}

impl upstream::Place for Held {}

/// The word of the JSON contract for `kind`.
pub(super) fn word(kind: Kind) -> &'static str {
    match kind {
        Kind::Retry => "retry",
        Kind::Refused => "refused",
        Kind::Usage => "usage",
    }
}

fn refused(e: NotOpened) -> Refused {
    match e {
        NotOpened::Refused(why) => {
            let text = format!("the server opened no session: open failed: {why}");
            Refused::new("session_refused", Kind::Refused, text)
        }
        NotOpened::Ended(why) => Refused::new("connection_lost", Kind::Retry, why),
    }
}

impl Upstream for Pool {
    fn session(&self, say: Say) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(async move {
            let asked = Instant::now();
            let got = self.sessions.get();
            tokio::pin!(got);
            loop {
                tokio::select! {
                    biased;
                    got = &mut got => {
                        let (channel, place) = got.map_err(refused)?;
                        return Ok(Lease { channel, place: Box::new(Held { _place: place }) });
                    }
                    () = tokio::time::sleep(SAY_EVERY) => {
                        let waited = asked.elapsed().as_secs();
                        say(&format!("waiting for {}, {waited} s: {}", self.host, self.why_waiting()));
                    }
                }
            }
        })
    }

    fn direct(&self, to: (String, u32), from: (String, u32)) -> BoxFuture<'_, Result<Channel<Msg>, Refused>> {
        Box::pin(async move {
            let opening = self.conn.channel_open_direct_tcpip(to.0.as_str(), to.1, from.0.as_str(), from.1);
            let opened = tokio::time::timeout(DIRECT_LIMIT, podssh_ssh::refusal::open(opening)).await;
            let shown = podssh_ws::dial::authority(&to.0, to.1 as u16);
            let (e, said) = match opened {
                Ok((Ok(channel), _)) => return Ok(channel),
                Ok((Err(e), said)) => (e, said),
                Err(_) => {
                    let text = format!("{shown}: no answer from the server within {} s", DIRECT_LIMIT.as_secs());
                    return Err(Refused::new("forward_target_down", Kind::Retry, text));
                }
            };
            let (code, kind) = match &e {
                russh::Error::ChannelOpenFailure(russh::ChannelOpenFailure::AdministrativelyProhibited) => {
                    ("forward_refused", Kind::Refused)
                }
                russh::Error::ChannelOpenFailure(_) => ("forward_target_down", Kind::Retry),
                _ => ("connection_lost", Kind::Retry),
            };
            let text = format!("{shown}: {}", podssh_ssh::refusal::describe(&e, said.as_deref()));
            let open = match e {
                russh::Error::ChannelOpenFailure(reason) => Some(reason),
                _ => None,
            };
            Err(Refused { open, ..Refused::new(code, kind, text) })
        })
    }

    fn listen(&self, address: String, port: u32, _sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        let shown = podssh_ws::dial::authority(&address, port as u16);
        self.log.verbose(&format!("mux: a client asked the far side to listen on {shown}"));
        let text = format!("{shown}: this mux opens no far listener yet");
        Box::pin(async move { Err(Refused::new("forward_refused", Kind::Refused, text)) })
    }
}

/// Give up `lease` whose client went: its command ends as it does when the
/// ssh that held it goes. The place counts at the server until the server
/// closed the channel, so the place waits for that.
pub(super) fn leave(
    writer: russh::ChannelWriteHalf<Msg>,
    mut reader: russh::ChannelReadHalf,
    place: Box<dyn upstream::Place>,
) {
    tokio::spawn(async move {
        let close = writer.close();
        tokio::pin!(close);
        let mut asked = false;
        loop {
            tokio::select! {
                _ = &mut close, if !asked => asked = true,
                msg = reader.wait() => {
                    if matches!(msg, None | Some(russh::ChannelMsg::Close)) {
                        break;
                    }
                }
            }
        }
        drop(place);
    });
}
