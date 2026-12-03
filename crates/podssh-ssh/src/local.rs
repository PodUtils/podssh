//! `-L` and `-D` (T-038): each connection that a local listener takes goes
//! to the destination over a new channel: `direct-tcpip` to HOST:PORT,
//! `direct-streamlocal@openssh.com` to a socket on the server, or, for
//! `-D`, where its SOCKS request says. The caller binds the listeners
//! before anything connects, as the probe of the operator's ruling of
//! 2026-10-08 asks; this crate binds nothing. `~C -KL` and `-KD` close the
//! listeners of a forward that serves (T-291).

use std::fmt;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::stream::{FuturesUnordered, StreamExt};
use russh::client::{Handle, Msg};
use russh::{Channel, ChannelOpenFailure};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::handler::Client;
use crate::log::Log;
use crate::socks;

/// How long the server may take to open a channel: a target that does not
/// answer must not hold a local client for ever.
const OPEN_LIMIT: Duration = Duration::from_secs(60);
/// How long a SOCKS client may take to say where it goes.
const SOCKS_LIMIT: Duration = Duration::from_secs(30);

pub type Reader = Box<dyn AsyncRead + Send + Unpin>;
pub type Writer = Box<dyn AsyncWrite + Send + Unpin>;

/// A connection that a listener took.
pub struct Accepted {
    pub read: Reader,
    pub write: Writer,
    /// The client's address, which the channel names as its originator; a
    /// Unix socket's client has none.
    pub from: Option<SocketAddr>,
}

/// A listener that the caller bound.
pub trait Listen: Send + Sync {
    /// The next connection.
    fn accept(&self) -> Pin<Box<dyn Future<Output = io::Result<Accepted>> + Send + '_>>;

    /// Where it listens, for `~C -KL` and `-KD` (T-291); none when it cannot
    /// say.
    fn place(&self) -> Option<Listening> {
        None
    }

    /// Close it: its accept ends, and so does its socket once the accept
    /// lets go of it; the connections that it took go on. False when it
    /// cannot be closed.
    fn close(&self) -> bool {
        false
    }

    /// Whether it was closed: an accept that fails then is no failure.
    fn closed(&self) -> bool {
        false
    }
}

/// Where a listener listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listening {
    Tcp(SocketAddr),
    Path(String),
}

/// Where the connections of a forward go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// `direct-tcpip` to HOST:PORT, which the server opens.
    Tcp { host: String, port: u16 },
    /// `direct-streamlocal@openssh.com` to a socket on the server.
    Socket(String),
    /// `-D`: where each SOCKS request says.
    Socks,
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Target::Tcp { host, port } => f.write_str(&podssh_ws::dial::authority(host, *port)),
            Target::Socket(path) => write!(f, "the socket {path} of the server"),
            Target::Socks => f.write_str("where each SOCKS request says"),
        }
    }
}

/// One `-L` or `-D`: its listeners and its target; `shown` names it in a
/// line, as `-L 8080:db:5432`.
#[derive(Clone)]
pub struct LocalForward {
    pub shown: String,
    pub target: Target,
    pub listeners: Vec<Arc<dyn Listen>>,
}

impl fmt::Debug for LocalForward {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalForward")
            .field("shown", &self.shown)
            .field("target", &self.target)
            .field("listeners", &self.listeners.len())
            .finish()
    }
}

/// `work`, with the forwards served on `handle` meanwhile.
pub async fn alongside<T>(
    handle: &Handle<Client>,
    forwards: &[LocalForward],
    log: &Arc<Log>,
    work: impl Future<Output = T>,
) -> T {
    if forwards.is_empty() {
        return work.await;
    }
    tokio::pin!(work);
    let serving = serve(handle, forwards, log);
    tokio::pin!(serving);
    tokio::select! {
        out = &mut work => out,
        () = &mut serving => work.await,
    }
}

/// Until the connection behind `handle` has ended: what `-N` waits for while
/// its forwards serve, which hold the handle too.
pub async fn closed(handle: &Handle<Client>) {
    while !handle.is_closed() {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

type Next<'a> =
    Pin<Box<dyn Future<Output = (&'a LocalForward, &'a Arc<dyn Listen>, io::Result<Accepted>)> + Send + 'a>>;

fn next<'a>(forward: &'a LocalForward, listener: &'a Arc<dyn Listen>) -> Next<'a> {
    Box::pin(async move { (forward, listener, listener.accept().await) })
}

/// Each listener's connections, until no listener is left: a listener whose
/// accept fails is closed with a line. Channels open at the same time.
pub async fn serve(handle: &Handle<Client>, forwards: &[LocalForward], log: &Arc<Log>) {
    // In the list of ~# from now on (T-041), and open again if ~C had
    // closed a forward of that name; one whose listeners ~C closed stays
    // closed on the next connection of `--persist` (T-291).
    // Up from now on (T-840): its listeners serve on a live link.
    for forward in forwards {
        if forward.listeners.iter().any(|l| !l.closed()) {
            crate::tally::opened(&forward.shown).set_state(&forward.shown, crate::tally::State::Up, None, None);
        } else {
            crate::tally::of(&forward.shown);
        }
    }
    let _serving = Serving::new(forwards);
    let mut accepting: FuturesUnordered<Next> =
        forwards.iter().flat_map(|f| f.listeners.iter().map(move |l| next(f, l))).collect();
    let mut opening = FuturesUnordered::new();
    loop {
        tokio::select! {
            Some((forward, listener, accepted)) = accepting.next() => match accepted {
                Ok(conn) => {
                    accepting.push(next(forward, listener));
                    opening.push(carry(handle, forward, conn, log));
                }
                Err(_) if listener.closed() => log.verbose(&format!("{}: a listener is closed", forward.shown)),
                Err(e) => log.info(&format!("{}: a listener failed and is closed: {}", forward.shown, podssh_ws::text::said(&e))),
            },
            Some(()) = opening.next() => {}
            else => break,
        }
    }
}

/// The forwards that serve now, which `~C -KL` and `-KD` may close (T-291):
/// a process runs one chain of connections, as the table of the forwards'
/// counts says. An entry for each [`serve`], gone with it.
type Entry = (u64, String, bool, Vec<Arc<dyn Listen>>);
static SERVING: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Serving(Vec<u64>);

impl Serving {
    fn new(forwards: &[LocalForward]) -> Serving {
        let mut serving = SERVING.lock().unwrap_or_else(|e| e.into_inner());
        let ids = forwards
            .iter()
            .map(|f| {
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                serving.push((id, f.shown.clone(), f.target == Target::Socks, f.listeners.clone()));
                id
            })
            .collect();
        Serving(ids)
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        SERVING.lock().unwrap_or_else(|e| e.into_inner()).retain(|(id, ..)| !self.0.contains(id));
    }
}

/// Close each listener that `at` names, of the forwards of `-D` when
/// `dynamic`, else of `-L` (T-291). For each forward whose listeners it
/// closed, once each: its name, and whether none of its listeners is left
/// (`-KL 127.0.0.1:8080` leaves the one of ::1).
pub fn close(dynamic: bool, at: impl Fn(&Listening) -> bool) -> Vec<(String, bool)> {
    let serving = SERVING.lock().unwrap_or_else(|e| e.into_inner());
    let mut closed: Vec<(String, bool)> = Vec::new();
    for (_, name, _, listeners) in serving.iter().filter(|(_, _, socks, _)| *socks == dynamic) {
        let mut any = false;
        for listener in listeners.iter().filter(|l| !l.closed() && l.place().is_some_and(|p| at(&p))) {
            any |= listener.close();
        }
        if any && !closed.iter().any(|(n, _)| n == name) {
            closed.push((name.clone(), listeners.iter().all(|l| l.closed())));
        }
    }
    closed
}

/// One connection: its channel opened, then its bytes copied both ways in a
/// task of its own, so that a slow one holds no other.
async fn carry(handle: &Handle<Client>, forward: &LocalForward, conn: Accepted, log: &Arc<Log>) {
    let Accepted { mut read, mut write, from } = conn;
    let (target, socks) = match &forward.target {
        Target::Socks => match tokio::time::timeout(SOCKS_LIMIT, socks::read_request(&mut read, &mut write)).await {
            Ok(Ok(request)) => (Target::Tcp { host: request.host, port: request.port }, Some(request.version)),
            Ok(Err(why)) => {
                log.verbose(&format!("{}: a SOCKS client: {why}", forward.shown));
                return;
            }
            Err(_) => {
                log.verbose(&format!(
                    "{}: a SOCKS client asked nothing within {} s",
                    forward.shown,
                    SOCKS_LIMIT.as_secs()
                ));
                return;
            }
        },
        other => (other.clone(), None),
    };
    let counts = crate::tally::of(&forward.shown);
    let opening = crate::refusal::open(open(handle, &target, from));
    let channel = match tokio::time::timeout(OPEN_LIMIT, opening).await {
        Ok((Ok(channel), _)) => channel,
        failed => {
            counts.failed();
            let (why, refusal) = match &failed {
                Ok((Err(e), said)) => (open_failure(e, said.as_deref()), refusal_of(e)),
                _ => (format!("no answer within {} s", OPEN_LIMIT.as_secs()), socks::Refusal::General),
            };
            if let Ok((Err(e), _)) = &failed
                && refuses_the_forward(e)
            {
                // The code's words alone, as the result file's `reason`
                // holds them; the line below says the server's text too.
                let reason = open_failure(e, None);
                counts.set_state(&forward.shown, crate::tally::State::Refused, Some(&reason), None);
            }
            log.info(&format!("{}: the server could not open {target}: {why}", forward.shown));
            if let Some(version) = socks {
                let _ = socks::answer(&mut write, version, Err(refusal)).await;
            }
            return;
        }
    };
    if let Some(version) = socks
        && socks::answer(&mut write, version, Ok(())).await.is_err()
    {
        return;
    }
    // A channel that opened: the forward serves, whatever a refusal said
    // before (T-840).
    counts.set_state(&forward.shown, crate::tally::State::Up, None, None);
    log.verbose(&format!("{}: a connection to {target}", forward.shown));
    tokio::spawn(async move {
        let local = tokio::io::join(read, write);
        let _ = crate::tally::copy(local, channel.into_stream(), &counts).await;
    });
}

/// The channel to `target`, with the client's address as its originator.
async fn open(
    handle: &Handle<Client>,
    target: &Target,
    from: Option<SocketAddr>,
) -> Result<Channel<Msg>, russh::Error> {
    let (address, port) = from.map_or(("127.0.0.1".to_string(), 0), |a| (a.ip().to_string(), u32::from(a.port())));
    match target {
        Target::Tcp { host, port: to } => {
            handle.channel_open_direct_tcpip(host.clone(), u32::from(*to), address, port).await
        }
        Target::Socket(path) => handle.channel_open_direct_streamlocal(path.clone()).await,
        Target::Socks => unreachable!("a SOCKS request names its target first"),
    }
}

/// The server's reason, as RFC 4254 names it, then its own text, `said`
/// (T-1111).
pub(crate) fn open_failure(e: &russh::Error, said: Option<&str>) -> String {
    match e {
        // OpenSSH's words; a reason of the server's own is made safe, and
        // never russh's name of it.
        russh::Error::ChannelOpenFailure(reason) => crate::refusal::reason_words(reason, said),
        other => crate::run::describe(other),
    }
}

/// Whether a channel that did not open says that the server refuses the
/// forward itself (T-840): its policy (`AllowTcpForwarding no`), or a kind
/// of channel that it lacks. A target that is down, or a server short of
/// room, is a fault of one connection, and the forward still serves.
fn refuses_the_forward(e: &russh::Error) -> bool {
    matches!(
        e,
        russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited | ChannelOpenFailure::UnknownChannelType
        )
    )
}

/// The SOCKS5 code of a channel that did not open.
fn refusal_of(e: &russh::Error) -> socks::Refusal {
    match e {
        russh::Error::ChannelOpenFailure(ChannelOpenFailure::AdministrativelyProhibited) => socks::Refusal::NotAllowed,
        russh::Error::ChannelOpenFailure(ChannelOpenFailure::ConnectFailed) => socks::Refusal::Refused,
        _ => socks::Refusal::General,
    }
}

#[cfg(test)]
#[path = "local_tests.rs"]
mod tests;
