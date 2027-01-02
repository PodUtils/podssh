//! What the endpoint asks of a warm connection. The mux's engine answers it
//! from its pool; [`super::over`] from one connection.

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use russh::client::{ChannelOpenHandle, Msg};
use russh::{Channel, ChannelOpenFailure};

use super::hang_up::{hang_up, Runs};

/// Some admission policies hold a shared configuration lock until writer handoff.
pub type Permission = Option<Box<dyn Send + Sync>>;

/// Counts payload accepted for a user's session, excluding nested transports.
pub trait UploadMeter: Send + Sync {
    fn sent(&self, bytes: usize);
}

pub type Meter = Arc<dyn UploadMeter>;

/// The place of a session on its connection: given back when it drops.
pub trait Place: Send + Sync {
    fn upload_meter(&self) -> Option<Meter> {
        None
    }

    /// How long the connection of this session has answered nothing, for the
    /// line of who waits; None while it answers.
    fn silence(&self) -> Option<Duration> {
        None
    }

    /// Whether something may go out on it, asked right before it does
    /// ([`Lease::take`]).
    fn allows(&self) -> Result<(), Refused> {
        Ok(())
    }

    fn check(&self) -> BoxFuture<'_, Result<Permission, Refused>> {
        Box::pin(async { self.allows().map(|()| None) })
    }

    /// Until all that the work needs is there; the last look comes after it.
    fn ready(&mut self) -> BoxFuture<'_, Result<(), Refused>> {
        Box::pin(async { Ok(()) })
    }

    /// Record the work that is about to go out, if admission is still open.
    fn admit(&mut self) -> Result<(), Refused> {
        Ok(())
    }

    /// The server took the command of this session.
    fn started(&self) {}

    /// Nothing of this session's command runs there any more, or ever did:
    /// the server gave its status or closed the session, or no byte of it
    /// went.
    fn over(&self) {}

    /// Why that silence is no end of it, where its road says so, for the same
    /// line.
    fn kept(&self) -> Option<String> {
        None
    }
}

/// Check after reserving capacity: no await separates admission from dispatch.
pub async fn submit(channel: &Channel<Msg>, place: &mut dyn Place, msg: russh::ChannelMsg) -> Result<(), Refused> {
    let send = channel
        .reserve_request()
        .await
        .map_err(|_| Refused::new("connection_lost", Kind::Retry, "the writer closed before dispatch"))?;
    hand_over(place, || send(msg)).await
}

pub async fn hand_over(place: &mut dyn Place, send: impl FnOnce()) -> Result<(), Refused> {
    place.ready().await?;
    let _permission = place.check().await?;
    place.admit()?;
    send();
    Ok(())
}

/// A place that nothing counts.
impl Place for () {}

/// A channel of a warm connection, nothing asked on it yet, and its place: a
/// session, or a stream to another host. Who takes it closes the channel,
/// then drops the place; until then the connection has work and stays.
pub struct Lease {
    channel: Channel<Msg>,
    place: Box<dyn Place>,
}

impl Lease {
    pub fn new(channel: Channel<Msg>, place: impl Place + 'static) -> Lease {
        Lease { channel, place: Box::new(place) }
    }

    /// The channel, for what goes out on it at once. There is no other way to
    /// it, so whoever sends a command or the bytes of a stream has asked the
    /// place in that moment, however long the lease was waited for. Refused,
    /// nothing went, and nothing is left at the server.
    pub fn take(mut self) -> Result<(Channel<Msg>, Box<dyn Place>), Refused> {
        match self.place.allows().and_then(|()| self.place.admit()) {
            Ok(()) => Ok((self.channel, self.place)),
            Err(why) => {
                self.leave();
                Err(why)
            }
        }
    }

    pub async fn take_checked(self) -> Result<(Channel<Msg>, Box<dyn Place>), Refused> {
        match self.place.check().await {
            Ok(_) => Ok((self.channel, self.place)),
            Err(why) => {
                self.leave();
                Err(why)
            }
        }
    }

    /// Give it back with nothing sent: the channel closes, then the place is
    /// free.
    pub fn leave(self) {
        tokio::spawn(async move {
            let (mut reader, writer) = self.channel.split();
            hang_up(&writer, &mut reader, Runs::Nothing).await;
            drop(self.place);
        });
    }
}

/// What a refusal means for who asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It can work later, with nothing changed.
    Retry,
    /// It will not work until something is changed there or here.
    Refused,
    /// The request itself is wrong.
    Usage,
}

/// Why nothing was sent, in one line.
#[derive(Debug, Clone)]
pub struct Refused {
    /// A word for a program.
    pub code: &'static str,
    pub kind: Kind,
    pub text: String,
    /// The far side's reason for a channel that it did not open (RFC 4254,
    /// section 5.1), where it gave one.
    pub open: Option<ChannelOpenFailure>,
}

impl Refused {
    pub fn new(code: &'static str, kind: Kind, text: impl Into<String>) -> Refused {
        Refused { code, kind, text: text.into(), open: None }
    }
}

/// Says a line, with no newline, to the person who waits.
pub type Say = Arc<dyn Fn(&str) + Send + Sync>;

/// A connection that came to a listener on the far side. Its channel carries
/// nothing before `reply` accepts it, and `reply` dropped refuses it.
pub struct Arrival {
    pub channel: Channel<Msg>,
    pub reply: ChannelOpenHandle,
    /// The port that it came to; 0 for a socket path.
    pub port: u32,
    /// Where it came from; empty for a socket path.
    pub from: (String, u32),
    /// Held to the end of the stream: the connection has work until then.
    pub work: Box<dyn Send>,
}

/// Takes each connection of a listener. It is called inside the loop of the
/// far connection, so it must not wait: it starts a task.
pub type Sink = Arc<dyn Fn(Arrival) + Send + Sync>;

/// A listener on the far side: the port that it has (0 for a socket path).
/// Dropping `guard` ends the listener.
pub struct Listening {
    pub port: u32,
    pub guard: Box<dyn Send + Sync>,
}

/// A warm connection. Each future may be dropped at any time, which gives
/// up: what the far side opens or grants after that is the upstream's to
/// close, so that no channel and no port is left behind.
pub trait Upstream: Send + Sync + 'static {
    /// A session, waiting as long as it takes; `say` tells why it waits.
    fn session(&self, say: Say) -> BoxFuture<'_, Result<Lease, Refused>>;

    /// A `direct-tcpip` channel to `to`, for a connection that came from
    /// `from`.
    fn direct(&self, to: (String, u32), from: (String, u32)) -> BoxFuture<'_, Result<Lease, Refused>>;

    /// Listen on the far side; port 0 lets the far side choose.
    fn listen(&self, address: String, port: u32, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>>;

    /// A channel to the Unix socket at `path` on the far side.
    fn direct_path(&self, _path: String) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(async { Err(no_paths()) })
    }

    /// Listen on the Unix socket at `path` on the far side.
    fn listen_path(&self, _path: String, _sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        Box::pin(async { Err(no_paths()) })
    }
}

fn no_paths() -> Refused {
    let text = "this connection forwards no Unix socket";
    Refused {
        open: Some(ChannelOpenFailure::AdministrativelyProhibited),
        ..Refused::new("no-socket-forward", Kind::Refused, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn writer_slot_needs_current_permission() {
        struct Slot(bool, bool);
        impl Place for Slot {
            fn allows(&self) -> Result<(), Refused> {
                self.0.then_some(()).ok_or_else(|| Refused::new("locked", Kind::Refused, "locked"))
            }
            fn admit(&mut self) -> Result<(), Refused> {
                self.1.then_some(()).ok_or_else(|| Refused::new("stopped", Kind::Refused, "stopped"))
            }
        }
        for (open, live) in [(false, true), (true, false), (true, true)] {
            let mut sent = false;
            assert_eq!(hand_over(&mut Slot(open, live), || sent = true).await.is_ok(), open && live);
            assert_eq!(sent, open && live);
        }
    }
}
