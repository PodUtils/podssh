//! An upstream on one connection of russh's client: a session waits for a
//! free place, each other channel opens at once. And [`Ports`], the forwards
//! of `-R` of a connection, which its handler asks for each channel that the
//! server opens; an upstream of more than one connection keeps one for each.
//!
//! An open or a grant that nobody waits for any more, as its client left, is
//! closed when it comes: each request to the server runs on a task of its
//! own, which outlives who asked.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures_util::future::BoxFuture;
use russh::client::{self, ChannelOpenHandle, Msg};
use russh::{Channel, ChannelOpenFailure};
use tokio::sync::{oneshot, Notify, OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;

use super::upstream::{Arrival, Kind, Lease, Listening, Place, Refused, Say, Sink, Upstream};

/// How often who waits for a place is told so.
const SAY_EVERY: Duration = Duration::from_secs(5);

/// How long the server may take to end a listener before its port is free
/// here again.
const CANCEL_LIMIT: Duration = Duration::from_secs(20);

/// How long after the end of a session a refused one is asked again: an sshd
/// frees the ended one's place only after it read everything that came with
/// the close, the next open too.
const SETTLE: Duration = Duration::from_secs(2);

/// The first pause before a session is asked again; each next one doubles,
/// up to the most.
const AGAIN: Duration = Duration::from_millis(5);
const AGAIN_MOST: Duration = Duration::from_millis(160);

/// Where a listener is on the far side.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum At {
    /// The address as it was asked, and the port.
    Tcp(String, u32),
    Path(String),
}

struct Listener {
    /// Tells this listener from a later one at the same place.
    number: u64,
    sink: Sink,
    /// It was dropped, and the server has not ended it yet.
    leaving: bool,
}

/// The listeners of one connection on the far side.
#[derive(Default)]
pub struct Ports {
    at: Mutex<HashMap<At, Listener>>,
    freed: Notify,
    numbers: AtomicU64,
}

impl Ports {
    fn at(&self) -> MutexGuard<'_, HashMap<At, Listener>> {
        self.at.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A `forwarded-tcpip` channel of the server on `address` and `port`,
    /// given to its listener; refused where none has it. For the client's
    /// handler.
    pub async fn arrived(
        &self,
        channel: Channel<Msg>,
        (address, port): (&str, u32),
        from: (&str, u32),
        reply: ChannelOpenHandle,
    ) {
        let sink = self.on_port(address, port);
        give(sink, Arrival { channel, reply, port, from: (from.0.to_string(), from.1), work: Box::new(()) }).await;
    }

    /// A `forwarded-streamlocal@openssh.com` channel, as [`Ports::arrived`].
    pub async fn arrived_path(&self, channel: Channel<Msg>, path: &str, reply: ChannelOpenHandle) {
        let sink = self.at().get(&At::Path(path.to_string())).filter(|l| !l.leaving).map(|l| l.sink.clone());
        give(sink, Arrival { channel, reply, port: 0, from: Default::default(), work: Box::new(()) }).await;
    }

    /// The listener of `port`: the port decides, as a server can name the
    /// address as it bound it, and the address between two on one port.
    fn on_port(&self, address: &str, port: u32) -> Option<Sink> {
        let all = self.at();
        // One that leaves counts until the server let it go.
        let mut on_port = all.iter().filter(|(at, _)| matches!(at, At::Tcp(_, p) if *p == port));
        let (_, first) = on_port.next()?;
        if on_port.next().is_none() {
            return (!first.leaving).then(|| first.sink.clone());
        }
        all.get(&At::Tcp(address.to_string(), port)).filter(|l| !l.leaving).map(|l| l.sink.clone())
    }

    /// Take the place `at`, once a listener that leaves it is gone; None
    /// where one stays.
    async fn take(&self, at: &At, sink: &Sink) -> Option<u64> {
        loop {
            let freed = self.freed.notified();
            tokio::pin!(freed);
            freed.as_mut().enable();
            {
                let mut all = self.at();
                match all.get(at) {
                    None => {
                        let number = self.number();
                        all.insert(at.clone(), Listener { number, sink: sink.clone(), leaving: false });
                        return Some(number);
                    }
                    Some(held) if !held.leaving => return None,
                    Some(_) => {}
                }
            }
            freed.await;
        }
    }

    fn number(&self) -> u64 {
        self.numbers.fetch_add(1, Ordering::Relaxed)
    }

    fn free(&self, at: &At, number: u64) {
        let mut all = self.at();
        if all.get(at).is_some_and(|l| l.number == number) {
            all.remove(at);
        }
        drop(all);
        self.freed.notify_waiters();
    }

    /// The listeners that the far side has for this connection.
    pub fn count(&self) -> usize {
        self.at().len()
    }
}

async fn give(sink: Option<Sink>, arrival: Arrival) {
    match sink {
        Some(sink) => sink(arrival),
        None => arrival.reply.reject(ChannelOpenFailure::AdministrativelyProhibited).await,
    }
}

/// Ends its listener at the server when it drops, and frees its place here
/// once the server answered.
struct Guard<H: client::Handler + 'static>
where
    client::Handle<H>: Send + Sync,
{
    handle: Arc<client::Handle<H>>,
    ports: Arc<Ports>,
    at: At,
    number: u64,
}

impl<H: client::Handler + 'static> Drop for Guard<H>
where
    client::Handle<H>: Send + Sync,
{
    fn drop(&mut self) {
        if let Some(held) = self.ports.at().get_mut(&self.at).filter(|l| l.number == self.number) {
            held.leaving = true;
        }
        let (handle, ports) = (self.handle.clone(), self.ports.clone());
        let (at, number) = (self.at.clone(), self.number);
        // At the end of the process the connection ends each listener.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        runtime.spawn(async move {
            let cancel = async {
                match &at {
                    At::Tcp(address, port) => handle.cancel_tcpip_forward(address.as_str(), *port).await,
                    At::Path(path) => handle.cancel_streamlocal_forward(path.as_str()).await,
                }
            };
            let _ = tokio::time::timeout(CANCEL_LIMIT, cancel).await;
            ports.free(&at, number);
        });
    }
}

/// One connection, with `places` sessions at once.
pub struct Over<H: client::Handler> {
    handle: Arc<client::Handle<H>>,
    ports: Arc<Ports>,
    places: Arc<Semaphore>,
    /// When a session ended last.
    ended: Arc<Mutex<Option<Instant>>>,
    name: String,
}

/// The place of one session of an [`Over`].
struct Held {
    permit: Option<OwnedSemaphorePermit>,
    ended: Arc<Mutex<Option<Instant>>>,
}

impl Place for Held {}

impl Drop for Held {
    fn drop(&mut self) {
        // The time first: who takes the place then knows of this end.
        *self.ended.lock().unwrap_or_else(|p| p.into_inner()) = Some(Instant::now());
        drop(self.permit.take());
    }
}

impl<H: client::Handler + 'static> Over<H>
where
    client::Handle<H>: Send + Sync,
{
    /// `ports` is the one that the connection's handler asks; `name` is the
    /// machine's, for the lines.
    pub fn new(handle: Arc<client::Handle<H>>, ports: Arc<Ports>, places: usize, name: &str) -> Over<H> {
        Over { handle, ports, places: Arc::new(Semaphore::new(places)), ended: Arc::default(), name: name.to_string() }
    }

    /// The places that no session has now.
    pub fn free(&self) -> usize {
        self.places.available_permits()
    }

    async fn place(&self, say: &Say) -> Result<OwnedSemaphorePermit, Refused> {
        let wait = self.places.clone().acquire_owned();
        tokio::pin!(wait);
        let mut waited = Duration::ZERO;
        loop {
            match tokio::time::timeout(SAY_EVERY, &mut wait).await {
                Ok(place) => return place.map_err(|_| self.gone()),
                Err(_) => {
                    waited += SAY_EVERY;
                    let secs = waited.as_secs();
                    say(&format!("waiting for a free session on {}, {secs} s: each one is in use", self.name));
                }
            }
        }
    }

    fn gone(&self) -> Refused {
        Refused::new("connection-lost", Kind::Retry, format!("the connection to {} is gone", self.name))
    }

    /// A channel that `open` opens on a task of its own, closed where nobody
    /// waits for it any more. `keep` lives as long as the task.
    async fn open<F, K>(&self, open: F, keep: K) -> Result<(Channel<Msg>, K), Refused>
    where
        F: std::future::Future<Output = Result<Channel<Msg>, russh::Error>> + Send + 'static,
        K: Send + 'static,
    {
        let (tell, told) = oneshot::channel();
        tokio::spawn(async move {
            let (opened, text) = client::with_open_failure_text(open).await;
            if let Err((Ok(channel), _, _)) = tell.send((opened, text, keep)) {
                let _ = channel.close().await;
            }
        });
        let (opened, text, keep) = told.await.map_err(|_| self.gone())?;
        match opened {
            Ok(channel) => Ok((channel, keep)),
            Err(russh::Error::ChannelOpenFailure(reason)) => {
                let text = text.filter(|t| !t.is_empty()).unwrap_or_else(|| reason.description().to_string());
                let text = podssh_ws::text::one_line(&text);
                Err(Refused { open: Some(reason), ..Refused::new("open-refused", Kind::Refused, text) })
            }
            Err(_) => Err(self.gone()),
        }
    }

    /// Ask for a listener on a task of its own: a grant that nobody waits
    /// for any more drops its guard there, which ends it.
    async fn ask(&self, at: At, sink: Sink) -> Result<Listening, Refused> {
        let (tell, told) = oneshot::channel();
        let (handle, ports, name) = (self.handle.clone(), self.ports.clone(), self.name.clone());
        tokio::spawn(async move {
            let _ = tell.send(listen(handle, ports, &name, at, sink).await);
        });
        told.await.unwrap_or_else(|_| Err(self.gone()))
    }
}

async fn listen<H: client::Handler + 'static>(
    handle: Arc<client::Handle<H>>,
    ports: Arc<Ports>,
    name: &str,
    at: At,
    sink: Sink,
) -> Result<Listening, Refused>
where
    client::Handle<H>: Send + Sync,
{
    let shown = match &at {
        At::Tcp(_, 0) => "a port of its choice".to_string(),
        At::Tcp(_, port) => format!("port {port}"),
        At::Path(path) => podssh_ws::text::one_line(path),
    };
    let taken = |text: String| Refused::new("listen-refused", Kind::Refused, text);
    // A place that is named is held before the server binds it: a connection
    // that comes there at once finds its listener.
    let mut guard = None;
    if !matches!(at, At::Tcp(_, 0)) {
        let Some(number) = ports.take(&at, &sink).await else {
            return Err(taken(format!("{shown} of {name} is forwarded already, by another program here")));
        };
        guard = Some(number);
    }
    let answer = match &at {
        At::Tcp(address, port) => handle.tcpip_forward(address.as_str(), *port).await,
        At::Path(path) => handle.streamlocal_forward(path.as_str()).await.map(|()| 0),
    };
    let given = match answer {
        Ok(given) => given,
        Err(e) => {
            if let Some(number) = guard {
                ports.free(&at, number);
            }
            return Err(match e {
                russh::Error::RequestDenied => {
                    taken(format!("{name} does not listen on {shown}: another program has it, or its sshd forbids it"))
                }
                _ => Refused::new("connection-lost", Kind::Retry, format!("the connection to {name} is gone")),
            });
        }
    };
    let (at, number) = match (at, guard) {
        (At::Tcp(address, _), None) => {
            let (at, number) = (At::Tcp(address, given), ports.number());
            // The server chose it, so no listener of this connection has it
            // but one that it has just ended.
            ports.at().insert(at.clone(), Listener { number, sink, leaving: false });
            (at, number)
        }
        (at, number) => (at, number.unwrap_or_default()),
    };
    let port = if let At::Tcp(_, port) = at { port } else { 0 };
    let guard = Guard { handle, ports, at, number };
    // Its drop asks the server to end what it granted.
    if port > u32::from(u16::MAX) || (port == 0 && matches!(guard.at, At::Tcp(..))) {
        return Err(taken(format!("{name} granted a listener and named no TCP port that it has")));
    }
    Ok(Listening { port, guard: Box::new(guard) })
}

impl<H: client::Handler + 'static> Upstream for Over<H>
where
    client::Handle<H>: Send + Sync,
{
    fn session(&self, say: Say) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(async move {
            let mut permit = Some(self.place(&say).await?);
            let mut pause = AGAIN;
            loop {
                let handle = self.handle.clone();
                match self.open(async move { handle.channel_open_session().await }, permit.take()).await {
                    Ok((channel, permit)) => {
                        let place = Held { permit, ended: self.ended.clone() };
                        return Ok(Lease { channel, place: Box::new(place) });
                    }
                    Err(refused) => {
                        let ended = *self.ended.lock().unwrap_or_else(|p| p.into_inner());
                        if refused.open.is_none() {
                            return Err(refused);
                        }
                        if ended.is_none_or(|at| at.elapsed() > SETTLE) {
                            let text = format!("{} opened no session: {}", self.name, refused.text);
                            return Err(Refused { text, ..refused });
                        }
                    }
                }
                tokio::time::sleep(pause).await;
                pause = (pause * 2).min(AGAIN_MOST);
                permit = Some(self.place(&say).await?);
            }
        })
    }

    fn direct(&self, to: (String, u32), from: (String, u32)) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(async move {
            let handle = self.handle.clone();
            let open = async move { handle.channel_open_direct_tcpip(to.0, to.1, from.0, from.1).await };
            self.open(open, ()).await.map(|(channel, place)| Lease { channel, place: Box::new(place) })
        })
    }

    fn listen(&self, address: String, port: u32, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        Box::pin(self.ask(At::Tcp(address, port), sink))
    }

    fn direct_path(&self, path: String) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(async move {
            let handle = self.handle.clone();
            let open = async move { handle.channel_open_direct_streamlocal(path).await };
            self.open(open, ()).await.map(|(channel, place)| Lease { channel, place: Box::new(place) })
        })
    }

    fn listen_path(&self, path: String, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        Box::pin(self.ask(At::Path(path), sink))
    }
}
