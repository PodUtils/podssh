//! The listeners of one connection on the far side: `tcpip-forward` for a
//! port, `streamlocal-forward@openssh.com` for a path. Each has an owner here,
//! a standing tunnel of the mux or a client of it, and gets the connections
//! that come to its own port. One table holds both kinds, so that a port that
//! one of them has is refused to the other, with who has it.
//!
//! **No port is left behind.** Each request runs on a task of its own, which
//! outlives who asked: a grant that nobody waits for any more is cancelled as
//! it comes. The place of a listener that ends stays taken here until the
//! server has answered the cancel, so no connection of the old one goes to
//! the next.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::future::BoxFuture;
use russh::client::{ChannelOpenHandle, Msg};
use russh::Channel;
use tokio::sync::{oneshot, Notify};

use super::upstream::{Arrival, Kind, Listening, Refused, Sink};

/// How long the server may take to end a listener before its place is free
/// here again.
const CANCEL_LIMIT: Duration = Duration::from_secs(20);
/// The connections that wait for the server's word on which port it chose.
const EARLY_MOST: usize = 64;
/// What an sshd says before it refuses a forward by its settings.
const POLICY: [&str; 3] = ["disabled port forwarding", "disabled streamlocal forwarding", "port forwarding refused"];

/// Where a listener is on the far side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum At {
    /// The address as it is asked, and the port; 0 lets the server choose.
    Port(String, u32),
    Path(String),
}

impl At {
    /// Whether no other listener can be at `other` while one is here. Two
    /// addresses of one port can differ and still both be bound; the server
    /// says so where they are in each other's way.
    pub fn meets(&self, other: &At) -> bool {
        match (self, other) {
            (At::Port(a, p), At::Port(b, q)) => {
                *p != 0 && p == q && (a == b || each(a) || each(b) || (loopback(a) && loopback(b)))
            }
            (At::Path(a), At::Path(b)) => a == b,
            _ => false,
        }
    }
}

/// An address that means each interface.
fn each(address: &str) -> bool {
    matches!(address, "" | "*" | "0.0.0.0" | "::")
}

fn loopback(address: &str) -> bool {
    matches!(address, "localhost" | "127.0.0.1" | "::1")
}

impl std::fmt::Display for At {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            At::Port(_, 0) => f.write_str("a port of its choice"),
            At::Port(_, port) => write!(f, "port {port}"),
            At::Path(path) => f.write_str(&podssh_ws::text::one_line(path)),
        }
    }
}

/// Why a server did not do what it was asked.
#[derive(Debug, Clone)]
pub enum No {
    /// It refused, with no words, as an SSH server does.
    Denied,
    /// It refused and said why.
    Because(Refused),
    /// The connection ended first.
    Lost,
}

impl From<russh::Error> for No {
    fn from(e: russh::Error) -> No {
        match e {
            russh::Error::RequestDenied => No::Denied,
            _ => No::Lost,
        }
    }
}

/// How the server is asked: russh's connection, the helper
/// ([`super::helper`]) where its sshd forbids forwards, or a stand-in of a
/// test.
pub trait Far: Send + Sync + 'static {
    /// The port that the server chose, or 0 where one was named.
    fn listen<'a>(&'a self, at: &'a At) -> BoxFuture<'a, Result<u32, No>>;
    fn listen_guarded<'a>(
        &'a self,
        _at: &'a At,
        _place: &'a mut dyn super::upstream::Place,
    ) -> BoxFuture<'a, Result<u32, No>> {
        Box::pin(async {
            Err(No::Because(Refused::new("forward_refused", Kind::Refused, "listener lacks guarded dispatch")))
        })
    }
    fn cancel<'a>(&'a self, at: &'a At) -> BoxFuture<'a, Result<(), No>>;
}

mod on;
pub use on::On;

struct Held {
    at: At,
    /// Tells this listener from a later one at the same place.
    number: u64,
    /// Who has it, as the words after "is held by".
    owner: String,
    sink: Sink,
    /// It ended here, and the server has not said so yet.
    leaving: bool,
}

/// A connection for a port that the server has not told us of yet.
struct Early {
    address: String,
    arrival: Arrival,
}

#[derive(Default)]
struct State {
    held: Vec<Held>,
    numbers: u64,
    /// Requests for a port of the server's choice that have no answer yet.
    choosing: usize,
    early: Vec<Early>,
    /// The server's last words that forwarding is not allowed, and how many
    /// it said.
    policy: (u64, String),
}

/// The listeners of one connection, shared with its handler.
#[derive(Default)]
pub struct Listeners {
    state: Mutex<State>,
    freed: Notify,
}

impl std::fmt::Debug for Listeners {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Listeners({})", self.count())
    }
}

/// A listener that the server granted. It ends when this drops; [`end`]
/// tells when the server let it go.
///
/// [`end`]: Listener::end
pub struct Listener {
    /// The port that it has; 0 for a path.
    pub port: u32,
    guard: Option<Guard>,
}

impl Listener {
    /// End it: true once the server said that the place is free, false where
    /// it gave no answer in time or the connection is gone.
    pub async fn end(mut self) -> bool {
        match self.guard.take() {
            Some(guard) => guard.leave().await.unwrap_or(false),
            None => false,
        }
    }
}

impl From<Listener> for Listening {
    fn from(listener: Listener) -> Listening {
        Listening { port: listener.port, guard: Box::new(listener) }
    }
}

struct Guard {
    far: Arc<dyn Far>,
    table: Arc<Listeners>,
    at: At,
    number: u64,
    left: bool,
}

impl Guard {
    /// Cancel at the server, on a task of its own; what it said.
    fn leave(mut self) -> oneshot::Receiver<bool> {
        self.cancel()
    }

    fn cancel(&mut self) -> oneshot::Receiver<bool> {
        self.left = true;
        let (tell, told) = oneshot::channel();
        self.table.leaving(self.number);
        let (far, table) = (self.far.clone(), self.table.clone());
        let (at, number) = (self.at.clone(), self.number);
        // With no runtime the process ends, and its connection with it.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return told };
        runtime.spawn(async move {
            let gone = tokio::time::timeout(CANCEL_LIMIT, far.cancel(&at)).await;
            table.free(number);
            let _ = tell.send(matches!(gone, Ok(Ok(()))));
        });
        told
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if !self.left {
            drop(self.cancel());
        }
    }
}

impl Listeners {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The listeners that the server has for this connection.
    pub fn count(&self) -> usize {
        self.state().held.len()
    }

    /// Who has `at` here, as the words after "is held by".
    pub fn holder(&self, at: &At) -> Option<String> {
        self.state().held.iter().find(|h| !h.leaving && h.at.meets(at)).map(|h| h.owner.clone())
    }

    /// A debug message of the server. An sshd says so why it refuses a
    /// forward by its settings; one whose port is taken gets no words.
    pub(crate) fn server_said(&self, text: &str) {
        if POLICY.iter().any(|words| text.contains(words))
            && let Some(text) = crate::refusal::clean(text)
        {
            let mut state = self.state();
            state.policy = (state.policy.0 + 1, text);
        }
    }

    /// A `forwarded-tcpip` channel of the server on `address` and `port`,
    /// given to its listener; None where it was, else what is left to refuse.
    pub(crate) fn arrived(
        &self,
        channel: Channel<Msg>,
        (address, port): (&str, u32),
        from: (&str, u32),
        reply: ChannelOpenHandle,
    ) -> Option<ChannelOpenHandle> {
        let arrival = Arrival { channel, reply, port, from: (from.0.to_string(), from.1), work: Box::new(()) };
        let sink = {
            let mut state = self.state();
            match on_port(&state.held, address, port) {
                Some(sink) => sink,
                None if state.choosing > 0 && state.early.len() < EARLY_MOST => {
                    state.early.push(Early { address: address.to_string(), arrival });
                    return None;
                }
                None => return Some(arrival.reply),
            }
        };
        sink(arrival);
        None
    }

    /// A `forwarded-streamlocal@openssh.com` channel, as [`Self::arrived`].
    pub(crate) fn arrived_path(
        &self,
        channel: Channel<Msg>,
        path: &str,
        reply: ChannelOpenHandle,
    ) -> Option<ChannelOpenHandle> {
        let sink = {
            let state = self.state();
            let held = state.held.iter().find(|h| !h.leaving && matches!(&h.at, At::Path(p) if p == path));
            held.map(|h| h.sink.clone())
        };
        let Some(sink) = sink else { return Some(reply) };
        sink(Arrival { channel, reply, port: 0, from: Default::default(), work: Box::new(()) });
        None
    }

    /// Ask the server to listen at `at` for `owner`, whose words come after
    /// "is held by" in a refusal of the same place. Dropping the future gives
    /// up, and what the server grants after that ends at once.
    pub async fn listen(
        self: &Arc<Self>,
        far: Arc<dyn Far>,
        at: At,
        owner: String,
        sink: Sink,
    ) -> Result<Listener, Refused> {
        self.listen_with(far, at, owner, sink, None).await
    }

    pub async fn listen_with(
        self: &Arc<Self>,
        far: Arc<dyn Far>,
        at: At,
        owner: String,
        sink: Sink,
        place: Option<Box<dyn super::upstream::Place>>,
    ) -> Result<Listener, Refused> {
        let (tell, told) = oneshot::channel();
        let table = self.clone();
        tokio::spawn(async move {
            let _ = tell.send(table.ask(far, at, owner, sink, place).await);
        });
        told.await.unwrap_or_else(|_| Err(lost()))
    }

    async fn ask(
        self: Arc<Self>,
        far: Arc<dyn Far>,
        at: At,
        owner: String,
        sink: Sink,
        mut place: Option<Box<dyn super::upstream::Place>>,
    ) -> Result<Listener, Refused> {
        let words = self.state().policy.0;
        let chosen = matches!(at, At::Port(_, 0));
        // A named place is held before the server binds it: a connection that
        // comes there at once finds its listener.
        let number = match chosen {
            true => {
                self.state().choosing += 1;
                None
            }
            false => Some(self.take(&at, &owner, &sink).await?),
        };
        let answer = match &mut place {
            Some(place) => {
                let answer = far.listen_guarded(&at, &mut **place).await;
                if !matches!(answer, Err(No::Lost)) {
                    place.over();
                }
                answer
            }
            None => far.listen(&at).await,
        };
        let given = match answer {
            Ok(given) => given,
            Err(e) => {
                match number {
                    Some(number) => self.free(number),
                    None => drop(self.chose(None)),
                }
                return Err(match e {
                    No::Denied => self.denied(&at, words),
                    No::Because(refused) => refused,
                    No::Lost => lost(),
                });
            }
        };
        let (at, number) = match (at, number) {
            (At::Port(address, _), None) => {
                let at = At::Port(address, given);
                let number = self.chose(Some((at.clone(), owner, sink)));
                (at, number)
            }
            (at, number) => (at, number.unwrap_or_default()),
        };
        let port = if let At::Port(_, port) = at { port } else { 0 };
        let named = port > 0 && port <= u32::from(u16::MAX) || matches!(at, At::Path(_));
        // Its drop ends what the server granted.
        let guard = Guard { far, table: self, at, number, left: false };
        if !named {
            let text = "the server granted a listener and named no TCP port that it has";
            return Err(Refused::new("forward_refused", Kind::Refused, text));
        }
        Ok(Listener { port, guard: Some(guard) })
    }

    /// The server said no, and `words` of its policy were heard before that.
    fn denied(&self, at: &At, words: u64) -> Refused {
        let policy = self.state().policy.clone();
        if policy.0 > words {
            let text = format!("the server does not listen on {at}: {}", policy.1);
            return Refused::new("forward_refused", Kind::Refused, text);
        }
        let text =
            format!("the server does not listen on {at}: another program there has it, or its settings forbid it");
        Refused::new("port_held", Kind::Retry, text)
    }

    /// Take the place `at` once a listener that leaves it is gone; refused
    /// where one stays.
    async fn take(&self, at: &At, owner: &str, sink: &Sink) -> Result<u64, Refused> {
        loop {
            let freed = self.freed.notified();
            tokio::pin!(freed);
            freed.as_mut().enable();
            {
                let mut state = self.state();
                match state.held.iter().find(|h| h.at.meets(at)) {
                    None => return Ok(state.add(at.clone(), owner.to_string(), sink.clone())),
                    Some(held) if !held.leaving => {
                        let text = format!("{at} is held by {}", held.owner);
                        return Err(Refused::new("port_held", Kind::Retry, text));
                    }
                    Some(_) => {}
                }
            }
            freed.await;
        }
    }

    /// The server's answer to a port of its choice: the listener's number,
    /// and the connections that came before we knew of it go to it.
    fn chose(&self, given: Option<(At, String, Sink)>) -> u64 {
        let (number, ready, rest) = {
            let mut state = self.state();
            state.choosing -= 1;
            let number = given.map(|(at, owner, sink)| state.add(at, owner, sink)).unwrap_or_default();
            let early = std::mem::take(&mut state.early);
            let (mut ready, mut rest) = (Vec::new(), Vec::new());
            for one in early {
                match on_port(&state.held, &one.address, one.arrival.port) {
                    Some(sink) => ready.push((sink, one.arrival)),
                    None => rest.push(one),
                }
            }
            if state.choosing > 0 {
                state.early.append(&mut rest);
            }
            (number, ready, rest)
        };
        ready.into_iter().for_each(|(sink, arrival)| sink(arrival));
        // A reply that drops refuses its channel.
        drop(rest);
        number
    }

    fn leaving(&self, number: u64) {
        if let Some(held) = self.state().held.iter_mut().find(|h| h.number == number) {
            held.leaving = true;
        }
    }

    fn free(&self, number: u64) {
        self.state().held.retain(|h| h.number != number);
        self.freed.notify_waiters();
    }
}

impl State {
    fn add(&mut self, at: At, owner: String, sink: Sink) -> u64 {
        self.numbers += 1;
        self.held.push(Held { at, number: self.numbers, owner, sink, leaving: false });
        self.numbers
    }
}

/// The listener of `port`: the port decides, as a server can name the address
/// as it bound it, and the address between two on one port. One that leaves
/// counts until the server let it go: what still comes to it is refused, and
/// goes to no other one.
fn on_port(held: &[Held], address: &str, port: u32) -> Option<Sink> {
    let on: Vec<(&String, &Held)> = held
        .iter()
        .filter_map(|h| if let At::Port(a, p) = &h.at { (*p == port).then_some((a, h)) } else { None })
        .collect();
    let found = match on.as_slice() {
        [(_, one)] => Some(*one),
        many => many.iter().find(|(a, _)| *a == address).map(|(_, h)| *h),
    };
    found.filter(|h| !h.leaving).map(|h| h.sink.clone())
}

fn lost() -> Refused {
    Refused::new("connection_lost", Kind::Retry, "the connection ended before the server answered")
}

#[cfg(test)]
#[path = "listeners_tests.rs"]
mod tests;
