//! The session channels of one connection, some opened before anybody asks:
//! a command that finds one open goes out in one flight, not two. No process
//! starts at the server for a channel with no request.
//!
//! **The server's limit.** A channel that waits open counts towards sshd's
//! `MaxSessions`, so one that a client needs is never kept back: a client
//! takes an open one first, and an open that was meant to be ahead goes to
//! the client that waits. A refusal while sessions of ours are open is read
//! as that limit: a client then waits for a session to end, and nothing more
//! is opened ahead until one did. A refusal with none open is the server's
//! word on sessions at all: it is said at once, and nothing is opened ahead
//! for [`QUIET`].
//!
//! An sshd frees the place of an ended session only after it read what came
//! with the close, and that can be our next open. So a refusal shortly after
//! an end ([`SETTLE`]) says nothing: the open is asked again, soon.
//!
//! One future opens channels ([`run`]), beside whatever its owner does; the
//! rest is a lock held for a few instructions.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};
use std::time::Duration;

use futures_util::future::BoxFuture;
use futures_util::stream::{FuturesUnordered, StreamExt};
use tokio::sync::{oneshot, Notify};
use tokio::time::Instant;

pub use super::russh_open::Russh;

/// How many sessions wait open when nothing else is said.
pub const AHEAD: usize = 3;
/// The most that may be asked for: sshd's `MaxSessions` is 10 by default.
pub const AHEAD_MOST: usize = 8;
/// How long nothing is opened ahead after a refusal that is not the limit.
pub const QUIET: Duration = Duration::from_secs(60);
/// How often a client that waits at the limit has one open tried above it:
/// a session whose end nobody told us of gives its place back unseen.
pub const PROBE: Duration = Duration::from_secs(2);

/// How long after the end of a session a refusal can be about its place.
pub const SETTLE: Duration = Duration::from_secs(2);
/// The first pause before an open is asked again within [`SETTLE`]; each
/// next one doubles, up to the most.
const AGAIN: Duration = Duration::from_millis(5);
const AGAIN_MOST: Duration = Duration::from_millis(160);

/// How often, and how far apart, the connection is asked whether it ended
/// once a channel that nobody used closed.
const ENDED_ASKS: u32 = 10;
const ENDED_STEP: Duration = Duration::from_millis(10);

/// Why the server gave no session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotOpened {
    /// It refused: its words.
    Refused(String),
    /// The connection ended, or broke: no session comes from it any more.
    Ended(String),
}

/// How channels are opened: russh's connection, or a stand-in of a test.
pub trait Open: Send + Sync {
    type Channel: Send + 'static;
    fn open(&self) -> BoxFuture<'_, Result<Self::Channel, NotOpened>>;
    /// Whether the server closed this channel, which nobody uses. It is asked
    /// again when `cx` wakes.
    fn poll_closed(channel: &mut Self::Channel, cx: &mut Context<'_>) -> Poll<()>;
    /// Give up a channel that nobody uses.
    fn close(channel: Self::Channel);
    /// Whether the connection itself has ended.
    fn ended(&self) -> bool;
    /// What a channel that opens now is like. One that waits open and is of
    /// another kind still serves, and is replaced once nobody waits.
    fn kind(&self) -> u32 {
        0
    }
}

/// A channel with its [`Open::kind`].
type Kinded<C> = (u32, C);

type Answer<O> = Result<Given<O>, NotOpened>;

struct Waiter<O: Open> {
    give: oneshot::Sender<Answer<O>>,
    /// It does not wait at the limit: the server's refusal is its answer.
    now: bool,
}

struct State<O: Open> {
    /// Open, and nobody's.
    spares: VecDeque<Kinded<O::Channel>>,
    /// The clients that wait, the first first.
    waiters: VecDeque<Waiter<O>>,
    /// Given out, their guards alive.
    held: usize,
    /// When a session of ours ended last.
    ended: Option<Instant>,
    /// Nothing is opened before this, after a refusal within [`SETTLE`], and
    /// the pause that led to it.
    again: Option<(Instant, Duration)>,
    /// How many were open when the server refused one more.
    most: Option<usize>,
    /// Since when more are open than that.
    above: Option<Instant>,
    /// Nothing is opened ahead before this.
    quiet: Option<Instant>,
    /// Why no session comes any more.
    over: Option<String>,
}

impl<O: Open> State<O> {
    /// More are open than a refusal showed: the limit is higher, once they are
    /// open for a while, as one that ended there is held here until its client
    /// has its last output. The moment to look again.
    fn raise(&mut self, now: Instant) -> Option<Instant> {
        let open = self.held + self.spares.len();
        if self.most.is_none_or(|most| most >= open) {
            self.above = None;
            return None;
        }
        let at = *self.above.get_or_insert(now) + SETTLE;
        if now >= at {
            (self.most, self.above) = (Some(open), None);
        }
        (now < at).then_some(at)
    }
}

struct Shared<O: Open> {
    state: Mutex<State<O>>,
    /// The opener has something to look at.
    look: Notify,
    /// No session comes any more.
    done: Notify,
    ahead: AtomicUsize,
}

impl<O: Open> Shared<O> {
    fn lock(&self) -> MutexGuard<'_, State<O>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The numbers of a pool, for a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub held: usize,
    pub waiting: usize,
    pub spares: usize,
    /// The server's limit, once one refusal showed it.
    pub most: Option<usize>,
}

/// The sessions of one connection. Dropping it closes the open ones that
/// nobody took; those given out live on.
pub struct Sessions<O: Open> {
    shared: Arc<Shared<O>>,
}

impl<O: Open> Drop for Sessions<O> {
    fn drop(&mut self) {
        let spares = {
            let mut state = self.shared.lock();
            state.over.get_or_insert_with(|| "the mux is ending".into());
            state.waiters.clear();
            std::mem::take(&mut state.spares)
        };
        self.shared.look.notify_one();
        spares.into_iter().for_each(|(_, channel)| O::close(channel));
    }
}

/// The place of one session: it is free again when this drops.
pub struct Place<O: Open>(Arc<Shared<O>>);

impl<O: Open> Drop for Place<O> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.held -= 1;
        state.ended = Some(Instant::now());
        drop(state);
        self.0.look.notify_one();
    }
}

/// A channel on its way to a client: one that the client no longer takes
/// goes back to the open ones.
struct Given<O: Open> {
    channel: Option<Kinded<O::Channel>>,
    shared: Arc<Shared<O>>,
}

impl<O: Open> Given<O> {
    fn take(mut self) -> Option<(O::Channel, Place<O>)> {
        let (_, channel) = self.channel.take()?;
        Some((channel, Place(self.shared.clone())))
    }
}

impl<O: Open> Drop for Given<O> {
    fn drop(&mut self) {
        let Some(channel) = self.channel.take() else { return };
        let mut state = self.shared.lock();
        state.held -= 1;
        if state.over.is_some() {
            drop(state);
            return O::close(channel.1);
        }
        state.spares.push_front(channel);
        drop(state);
        self.shared.look.notify_one();
    }
}

impl<O: Open> Sessions<O> {
    /// The sessions of `opener`, `ahead` of them opened before they are asked
    /// for, and the future that opens them, which the owner keeps polled.
    pub fn new(opener: O, ahead: usize) -> (Sessions<O>, impl Future<Output = ()> + use<O>) {
        let state = State {
            spares: VecDeque::new(),
            waiters: VecDeque::new(),
            held: 0,
            ended: None,
            again: None,
            most: None,
            above: None,
            quiet: None,
            over: None,
        };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            look: Notify::new(),
            done: Notify::new(),
            ahead: AtomicUsize::new(ahead.min(AHEAD_MOST)),
        });
        (Sessions { shared: shared.clone() }, run(opener, shared))
    }

    /// A session: an open one at once, else the next that opens. Dropping
    /// the future gives up, and what was on its way goes to the next.
    pub async fn get(&self) -> Result<(O::Channel, Place<O>), NotOpened> {
        self.ask(false, false).await
    }

    /// A session as [`Sessions::get`] gives it, before all that wait: one
    /// that makes room for them.
    pub async fn get_first(&self) -> Result<(O::Channel, Place<O>), NotOpened> {
        self.ask(false, true).await
    }

    /// A session as [`Sessions::get`] gives it, or the server's refusal at its
    /// limit too, for a client that does something else then.
    pub async fn get_or_refusal(&self) -> Result<(O::Channel, Place<O>), NotOpened> {
        self.ask(true, false).await
    }

    async fn ask(&self, now: bool, first: bool) -> Result<(O::Channel, Place<O>), NotOpened> {
        let waits = {
            let mut state = self.shared.lock();
            if let Some(why) = &state.over {
                return Err(NotOpened::Ended(why.clone()));
            }
            // Those that wait go first; with one waiting no channel is spare.
            match live(&mut state.spares, O::poll_closed) {
                Some((_, channel)) => {
                    state.held += 1;
                    drop(state);
                    self.shared.look.notify_one();
                    return Ok((channel, Place(self.shared.clone())));
                }
                None => {
                    let (give, take) = oneshot::channel();
                    let waiter = Waiter { give, now };
                    match first {
                        true => state.waiters.push_front(waiter),
                        false => state.waiters.push_back(waiter),
                    }
                    take
                }
            }
        };
        self.shared.look.notify_one();
        let ended = || NotOpened::Ended("the mux is ending".into());
        waits.await.map_err(|_| ended())??.take().ok_or_else(ended)
    }

    /// Until no session comes any more, as the connection ended: an open
    /// session that waits hears it at once.
    pub async fn ended(&self) {
        loop {
            let done = self.shared.done.notified();
            tokio::pin!(done);
            done.as_mut().enable();
            if self.shared.lock().over.is_some() {
                return;
            }
            done.await;
        }
    }

    /// No session comes any more: each client that waits hears `why`.
    pub fn end(&self, why: &str) {
        end(&self.shared, why);
    }

    pub fn counts(&self) -> Counts {
        let state = self.shared.lock();
        let waiting = state.waiters.iter().filter(|w| !w.give.is_closed()).count();
        Counts { held: state.held, waiting, spares: state.spares.len(), most: state.most }
    }
}

/// The first open channel that the server did not close meanwhile, as an
/// sshd with a `ChannelTimeout` closes an idle one: a request on that one
/// would be lost.
fn live<C>(spares: &mut VecDeque<Kinded<C>>, closed: fn(&mut C, &mut Context<'_>) -> Poll<()>) -> Option<Kinded<C>> {
    let mut cx = Context::from_waker(std::task::Waker::noop());
    while let Some(mut channel) = spares.pop_front() {
        if closed(&mut channel.1, &mut cx).is_pending() {
            return Some(channel);
        }
    }
    None
}

fn end<O: Open>(shared: &Shared<O>, why: &str) {
    let (waiters, spares) = {
        let mut state = shared.lock();
        state.over.get_or_insert_with(|| why.to_string());
        (std::mem::take(&mut state.waiters), std::mem::take(&mut state.spares))
    };
    shared.done.notify_waiters();
    for waiter in waiters {
        let _ = waiter.give.send(Err(NotOpened::Ended(why.to_string())));
    }
    drop(spares);
}

/// The opener: as many opens under way as clients wait and spares lack,
/// within the server's limit.
async fn run<O: Open>(opener: O, shared: Arc<Shared<O>>) {
    let mut opening = FuturesUnordered::new();
    let mut probed = Instant::now();
    // A channel that closed can be the connection's end, which russh says a
    // moment later: it is asked a few times then, and at no other time.
    let mut asks = 0;
    loop {
        // One that came back from a client that gave up.
        hand_out(&shared);
        let now = Instant::now();
        let mut wake = None;
        if asks > 0 {
            if opener.ended() {
                return end(&shared, "the connection ended");
            }
            asks -= 1;
            wake = Some(now + ENDED_STEP);
        }
        let kind = opener.kind();
        replaced(&shared, kind);
        let start = {
            let mut state = shared.lock();
            if state.over.is_some() {
                return;
            }
            if let Some(at) = state.raise(now) {
                wake = Some(wake.map_or(at, |wake: Instant| wake.min(at)));
            }
            let ahead = match state.quiet {
                Some(until) if now < until => {
                    wake = Some(wake.map_or(until, |wake: Instant| wake.min(until)));
                    0
                }
                _ => shared.ahead.load(Ordering::Relaxed),
            };
            let wanted = (state.waiters.len() + ahead).saturating_sub(state.spares.len() + opening.len());
            let open = state.held + state.spares.len() + opening.len();
            let mut room = state.most.map_or(usize::MAX, |most| most.saturating_sub(open));
            // One that takes a refusal for its answer gets the server's own.
            let now_or_never = state.waiters.iter().filter(|w| w.now).count();
            room = room.max(now_or_never.saturating_sub(opening.len()));
            // At the limit with somebody waiting: one try above it now and
            // then.
            if room == 0 && !state.waiters.is_empty() && opening.is_empty() {
                if now >= probed + PROBE {
                    room = 1;
                } else {
                    let at = probed + PROBE;
                    wake = Some(wake.map_or(at, |wake: Instant| wake.min(at)));
                }
            }
            match state.again {
                Some((at, _)) if now < at => {
                    wake = Some(wake.map_or(at, |wake: Instant| wake.min(at)));
                    0
                }
                _ => wanted.min(room),
            }
        };
        for _ in 0..start {
            let open = opener.open();
            opening.push(async move { open.await.map(|channel| (kind, channel)) });
        }
        tokio::select! {
            Some(outcome) = opening.next(), if !opening.is_empty() => match outcome {
                Ok(channel) => deliver(&shared, channel),
                Err(NotOpened::Ended(why)) => return end(&shared, &why),
                Err(NotOpened::Refused(why)) => {
                    probed = Instant::now();
                    refused(&shared, why, opening.len());
                }
            },
            () = shared.look.notified() => {}
            () = until(wake) => {}
            () = one_closed(&shared) => {
                asks = ENDED_ASKS;
            }
        }
    }
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Until the server closed one of the open channels, which then goes.
fn one_closed<O: Open>(shared: &Shared<O>) -> impl Future<Output = ()> + '_ {
    std::future::poll_fn(move |cx| {
        let mut state = shared.lock();
        let before = state.spares.len();
        state.spares.retain_mut(|(_, channel)| O::poll_closed(channel, cx).is_pending());
        match state.spares.len() < before {
            true => Poll::Ready(()),
            false => Poll::Pending,
        }
    })
}

/// A new channel, for the first client that still waits, else kept.
fn deliver<O: Open>(shared: &Arc<Shared<O>>, channel: Kinded<O::Channel>) {
    let mut state = shared.lock();
    state.again = None;
    state.spares.push_back(channel);
    drop(state);
    hand_out(shared);
}

/// Each open channel to a client that waits, in their order.
fn hand_out<O: Open>(shared: &Arc<Shared<O>>) {
    loop {
        let (waiter, channel) = {
            let mut state = shared.lock();
            state.waiters.retain(|w| !w.give.is_closed());
            if state.waiters.is_empty() {
                return;
            }
            let Some(channel) = live(&mut state.spares, O::poll_closed) else { return };
            let Some(waiter) = state.waiters.pop_front() else { return };
            state.held += 1;
            (waiter, channel)
        };
        // A client that went at this moment: `Given` puts the channel back.
        let _ = waiter.give.send(Ok(Given { channel: Some(channel), shared: shared.clone() }));
    }
}

/// The server refused an open; `opening` more are under way.
fn refused<O: Open>(shared: &Arc<Shared<O>>, why: String, opening: usize) {
    let waiter = {
        let mut state = shared.lock();
        let now = Instant::now();
        if state.ended.is_some_and(|at| now < at + SETTLE) {
            let pause = state.again.map_or(AGAIN, |(_, pause)| (pause * 2).min(AGAIN_MOST));
            state.again = Some((now + pause, pause));
            return;
        }
        let open = state.held + state.spares.len();
        if open > 0 {
            // Those that ended there and are still held here make it look
            // higher.
            state.most = Some(state.most.map_or(open, |most| most.min(open)));
            state.above = None;
            // The opens that are still under way may serve the others.
            let now_or_never = state.waiters.iter().filter(|w| w.now).count();
            let last = state.waiters.iter().rposition(|w| w.now).filter(|_| now_or_never > opening);
            last.and_then(|at| state.waiters.remove(at))
        } else {
            state.quiet = Some(now + QUIET);
            state.waiters.pop_front()
        }
    };
    if let Some(waiter) = waiter {
        let _ = waiter.give.send(Err(NotOpened::Refused(why)));
    }
}

#[path = "sessions_burst.rs"]
mod burst;

#[path = "replaced.rs"]
mod kinds;
use kinds::replaced;

#[cfg(test)]
#[path = "sessions_tests.rs"]
mod tests;
