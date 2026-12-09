//! `tcpip-forward` from a stock `ssh -R` (T-123, GitHub #18), with no bind:
//! serve hands each forward to a [`Publish`] of its settings, the relay's
//! pair in the CLI (a name whose operator sessions reach the client) and a
//! stand-in in the tests. Each session that comes on the published name
//! opens a `forwarded-tcpip` channel to the client, toward the address and
//! port of the request, through an [`Opener`]. serve binds no socket for
//! `-R`; without a [`Publish`], each request is refused, as russh's default
//! refused it.
//!
//! One teardown for each way a forward ends (a `cancel-tcpip-forward`, the
//! connection's end, a failed publish): its [`Stop`] runs once, when the
//! forward leaves the table of its connection. A connection holds at most
//! [`MAX_REMOTE_FORWARDS`]; the same address and port twice is refused, as
//! a second publish of one forward would part its sessions between two
//! names.
//!
//! The client is told each name: by `SSH_MSG_DEBUG` at once (OpenSSH shows
//! it at `-v` alone, whatever its `always_display` says), and on the stderr
//! of the client's next session that runs a program, as a session rarely
//! exists yet when OpenSSH asks its forwards.
//!
//! Each channel opens its window as its reader takes the bytes, grown with
//! the path ([`Forwarded`], T-1102), as each channel of serve does (T-118).

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};

use russh::server::{Handle, Msg};
use russh::{Channel, ChannelWriteHalf};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::task::JoinHandle;

use super::channel::Window;
use super::inflow;
use super::{Rules, Settings};

/// The forwards of `-R` open at once on one connection.
pub const MAX_REMOTE_FORWARDS: usize = 8;

/// A forward to publish: the address and the port that the client named
/// (the far end of its channels), and the key that asked, for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub address: String,
    pub port: u32,
    pub who: String,
}

/// A forward published: the name that reaches it, the port that the client
/// is told (the asked one, or one chosen for port 0), how an operator
/// reaches it (words for the client's line, never a token), and its
/// teardown.
pub struct Published {
    pub name: String,
    pub port: u32,
    pub reach: Option<String>,
    pub stop: Stop,
}

/// What a forward's teardown does, once: the pair stopped at the relay, a
/// stand-in's row removed. It runs when its holder drops it.
pub struct Stop(Option<Box<dyn FnOnce() + Send>>);

impl Stop {
    pub fn new(stop: impl FnOnce() + Send + 'static) -> Stop {
        Stop(Some(Box::new(stop)))
    }

    /// A forward whose end needs nothing.
    pub fn nothing() -> Stop {
        Stop(None)
    }
}

impl Drop for Stop {
    fn drop(&mut self) {
        if let Some(stop) = self.0.take() {
            stop();
        }
    }
}

/// The answer of a publish, when it is ready.
pub type Publishing = Pin<Box<dyn Future<Output = Result<Published, String>> + Send>>;

/// What publishes a forward of `-R` with no bind.
pub trait Publish: Send + Sync {
    /// Publish `asked`; each session on its name opens its channel with
    /// `opener`. `Err` is why not, in words for serve's log. A publish runs
    /// inside the connection's loop, so it bounds its own time.
    fn publish(&self, asked: Asked, opener: Opener) -> Publishing;
}

/// The publisher of the settings, beside its words for `Debug`.
#[derive(Clone)]
pub struct Publisher(pub Arc<dyn Publish>);

impl std::fmt::Debug for Publisher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Publisher")
    }
}

/// Opens a `forwarded-tcpip` channel to the client for one forward.
#[derive(Clone)]
pub struct Opener {
    handle: Handle,
    address: String,
    /// The port published: a request of port 0 learns it once the publish
    /// answers, and OpenSSH takes a channel by that port alone.
    port: Arc<AtomicU32>,
}

impl Opener {
    /// A channel toward the forward's address and port, from `from`
    /// (the session's own end, as the operator's side names it).
    pub async fn open(&self, from: &str, from_port: u32) -> Result<Forwarded, String> {
        let port = self.port();
        let opened = self.handle.channel_open_forwarded_tcpip(self.address.clone(), port, from, from_port);
        match opened.await {
            Ok(channel) => Ok(Forwarded::new(channel, self.handle.clone())),
            Err(e) => Err(format!("the client did not open the forwarded channel: {}", podssh_ws::text::said(&e))),
        }
    }

    /// The port that its channels name now.
    pub fn port(&self) -> u32 {
        self.port.load(Ordering::SeqCst)
    }
}

/// A `forwarded-tcpip` channel to the client, as a stream of bytes. The
/// window opens as the stream's reader takes the bytes, and grows with the
/// path (T-1102): serve's handler leaves each channel's window to its
/// reader (T-118), so a stream that granted nothing would stop the client's
/// service after 512 KiB. A task reads the channel at all times into a
/// queue of serve's own, bounded in bytes (`inflow.rs`), so russh's loop
/// never waits on this channel. Its write is the channel's, and its
/// shutdown the channel's EOF; dropped, it closes the channel.
pub struct Forwarded {
    read: inflow::Reader<Window>,
    write: Pin<Box<dyn AsyncWrite + Send>>,
    /// The channel's writing half, for the close at the drop.
    half: Option<ChannelWriteHalf<Msg>>,
    /// The task that reads the channel: it ends with the channel.
    reading: JoinHandle<()>,
}

impl Forwarded {
    pub(super) fn new(channel: Channel<Msg>, handle: Handle) -> Forwarded {
        let window = Window::growing(handle, channel.id());
        let (read, half) = channel.split();
        let (queue, taken) = inflow::queue(inflow::MOST);
        let reading = tokio::spawn(inflow::take(read, queue, window.clone(), Arc::default()));
        let write = Box::pin(half.make_writer());
        Forwarded { read: inflow::Reader::new(taken, window), write, half: Some(half), reading }
    }
}

impl AsyncRead for Forwarded {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.read).poll_read(cx, buf)
    }
}

impl AsyncWrite for Forwarded {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        self.write.as_mut().poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.write.as_mut().poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.write.as_mut().poll_shutdown(cx)
    }
}

impl Drop for Forwarded {
    // The close goes out on a task, as russh's own stream sends it; the
    // reading task ends when the client answers it, or with the
    // connection. With no runtime left, the reading task is stopped here.
    fn drop(&mut self) {
        let Some(half) = self.half.take() else { return };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    let _ = half.close().await;
                });
            }
            Err(_) => self.reading.abort(),
        }
    }
}

/// The forwards of one connection, each stopped as it leaves, and the
/// lines of those published that no session of the client showed yet.
#[derive(Default)]
pub(super) struct Forwards {
    live: HashMap<(String, u32), Published>,
    untold: Vec<String>,
}

impl Forwards {
    /// Answer a `tcpip-forward`: the line that tells the client its name,
    /// with `port` set to the port published; for a refusal, the line that
    /// tells the client why, said in serve's log as well.
    pub(super) async fn ask(
        &mut self,
        settings: &Settings,
        rules: Result<Arc<Rules>, String>,
        who: &str,
        address: &str,
        port: &mut u32,
        handle: Handle,
    ) -> Result<String, String> {
        let shown = format!("-R {address}:{port}");
        let refused = |why: &str| {
            settings.say(&format!("key {who}: {shown} refused: {why}"));
            Err(format!("podssh serve: {shown} refused: {why}"))
        };
        if let Some(why) = refusal(settings, rules.as_deref(), address, *port, self.live.len()) {
            return refused(&why);
        }
        if *port != 0 && self.live.contains_key(&(address.to_string(), *port)) {
            return refused("that address and port are forwarded already on this connection");
        }
        let Some(Publisher(publish)) = settings.remote.as_ref() else {
            return refused("serve binds no socket for -R; serve --publish-remote publishes it at the relay, and serve --remote-listen listens for it");
        };
        let asked = Asked { address: address.to_string(), port: *port, who: who.to_string() };
        let at = Arc::new(AtomicU32::new(*port));
        let opener = Opener { handle, address: address.to_string(), port: at.clone() };
        let published = match publish.publish(asked, opener).await {
            Ok(published) => published,
            Err(why) => return refused(&why),
        };
        let key = (address.to_string(), published.port);
        // A port chosen for port 0 that another forward here holds: its
        // channels could not be told apart. Dropped, it stops at once.
        if self.live.contains_key(&key) || published.port == 0 || published.port > u32::from(u16::MAX) {
            return refused(&format!("the port published, {}, is not one this connection can tell", published.port));
        }
        at.store(published.port, Ordering::SeqCst);
        settings.say(&format!("key {who}: {shown} published as {}", published.name));
        let line = told(address, published.port, &published);
        *port = published.port;
        self.live.insert(key, published);
        // Bounded: a client that asks and cancels with no session keeps
        // the last lines alone.
        if self.untold.len() >= MAX_REMOTE_FORWARDS {
            self.untold.remove(0);
        }
        self.untold.push(line.clone());
        Ok(line)
    }

    /// Answer a `cancel-tcpip-forward`: its forward stops, once.
    pub(super) fn cancel(&mut self, address: &str, port: u32) -> bool {
        self.live.remove(&(address.to_string(), port)).is_some()
    }

    /// The lines that no session showed yet, for the stderr of the session
    /// that starts now; each is shown once.
    pub(super) fn untold(&mut self) -> Vec<String> {
        std::mem::take(&mut self.untold)
    }

    /// The forwards open now.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.live.len()
    }
}

/// The client's line of a forward published: its name, and how an
/// operator reaches it. `\r\n`, as a shell's terminal is raw by then.
fn told(address: &str, port: u32, published: &Published) -> String {
    let reach = published.reach.as_deref().map(|r| format!("; {r}")).unwrap_or_default();
    format!("podssh serve: -R {address}:{port} is published as {}{reach}\r\n", published.name)
}

/// Why a forward is refused before any publish: forwarding turned off, the
/// key's rules, a port out of range, or the connection's cap.
fn refusal(
    settings: &Settings,
    rules: Result<&Rules, &String>,
    address: &str,
    port: u32,
    open: usize,
) -> Option<String> {
    if settings.no_forwarding {
        return Some("--no-forwarding".into());
    }
    match rules {
        Err(why) => return Some(why.clone()),
        Ok(rules) if rules.no_port_forwarding => return Some("the key's no-port-forwarding (or restrict)".into()),
        Ok(_) => {}
    }
    if port > u32::from(u16::MAX) {
        return Some(format!("port {port} is past 65535"));
    }
    if address.len() > 255 || address.chars().any(char::is_control) {
        return Some("the address is no host name or address".into());
    }
    if open >= MAX_REMOTE_FORWARDS {
        return Some(format!("{MAX_REMOTE_FORWARDS} forwards are open on this connection already"));
    }
    None
}

#[cfg(test)]
#[path = "remote_forward_tests.rs"]
mod tests;
