//! The connection of a warm mux, which keeps itself alive (GitHub #458). It
//! dials, watches for silence, dials again after a loss, and gives the
//! connection that NEW work takes. No SSH and no system is here: [`Dialer`],
//! [`Conn`] and [`Slots`] bring them, so that each rule is tested with paused
//! time.
//!
//! The rules:
//! - Work stays on the connection that it was given. Nothing is moved, and
//!   nothing is repeated.
//! - Silence is not the end. A connection that does not answer keeps its work
//!   until its transport ends or [`Settings::silent_limit`] is over; one
//!   replacement beside it takes the new work. Where the replacement answers
//!   for [`Settings::gone_after`] and it does not, the machine lives and the
//!   connection is gone.
//! - A connection that can come back by itself is not gone ([`Conn::resumes`]):
//!   a session whose far side keeps it while its road is away, and a way whose
//!   program lives. It stays with its work, whoever else answers.
//! - One that stalls again and again gets no new work ([`held::Held::sick`]).
//! - New work is held back, and not sent, while an answer of the connection is
//!   late, and where no byte came for some seconds until it answered a
//!   question: it goes on once the answer comes, else on the next connection.
//! - One dial at a time, and two connections at most, with those that wait for
//!   their road ([`Conn::away`], [`Conn::patience`]) eight.
//! - A dial that runs is thrown away only by [`Link::change`] and
//!   [`Link::retire`], never for another wish: it can take 15 s and more.

mod actor;
mod dialing;
mod held;
mod pace;
mod place;
pub(crate) mod ssh;
mod state;

#[cfg(test)]
mod flap_tests;
#[cfg(test)]
mod hung_tests;
#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod rest_tests;
#[cfg(test)]
mod script;
#[cfg(test)]
mod silence_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod waits_tests;
#[cfg(test)]
mod way_tests;

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

pub(crate) use actor::Using;
pub(crate) use place::{Hurry, Place, Slots, Ticket, Toward};
#[cfg(test)]
pub(crate) use state::Ended;
pub(crate) use state::{Phase, State, Waits};

pub(crate) use crate::ssh::transport::carriage::Away;

pub(crate) type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A line for the person who waits.
pub(crate) type Say = Arc<dyn Fn(&str) + Send + Sync>;

/// What a failure asks of the one who meets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// It can work later with nothing changed.
    Retry,
    /// It will not work until somebody changes something.
    Refused,
}

/// The code of a dial that no machine answered.
pub(crate) const NO_ANSWER: &str = "dial_timeout";

/// Why no connection was given. `code` is a word of the contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refused {
    pub code: &'static str,
    pub kind: Kind,
    pub text: String,
}

/// Why a dial failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DialFailed {
    pub code: &'static str,
    pub kind: Kind,
    pub text: String,
    /// What the program that dials gave, where one does.
    pub exit_code: Option<i32>,
}

/// How long the parts of a dial took, where its connection knows them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Took {
    pub dial: Option<Duration>,
    pub login: Option<Duration>,
}

/// What makes the connections of one machine.
pub(crate) trait Dialer: Send + Sync + 'static {
    type Conn: Conn;

    /// One try over way `way` (0 is the first, each other a fallback), to the
    /// end of the login; within `answer` the first byte of the machine must
    /// come, else it ends with [`NO_ANSWER`]. Dropping the future gives it up.
    fn dial(&self, way: usize, answer: Option<Duration>) -> BoxFuture<'_, Result<Self::Conn, DialFailed>>;

    /// How many ways there are, one at least.
    fn ways(&self) -> usize {
        1
    }

    /// What a dial over way `way` loads.
    fn toward(&self, _way: usize) -> Toward {
        Toward::default()
    }

    /// The state of the files that the logins read their keys from: another
    /// number once one of them changed.
    fn keys(&self) -> u64 {
        0
    }
}

/// A connection, logged in.
pub(crate) trait Conn: Send + Sync + 'static {
    /// Resolves with the reason once the transport ended.
    fn closed(&self) -> BoxFuture<'_, String>;
    /// One question that the far side must answer: its round trip.
    fn probe(&self) -> BoxFuture<'_, Result<Duration, ()>>;
    /// When the last byte came.
    fn last_heard(&self) -> Instant;
    /// The commands and streams that run on it or that are being opened, not
    /// the channels that are only held ready.
    fn busy(&self) -> usize;
    /// Whether work ran on it: then its login was good, and its loss is no
    /// refusal.
    fn worked(&self) -> bool {
        self.busy() > 0
    }
    /// Whether somebody waits for what comes on it, so that its silence must
    /// be seen soon. A listener on the far side is that and no work: with
    /// nothing else on it a silent connection may end.
    fn awaited(&self) -> bool {
        self.busy() > 0
    }
    /// A second login says nothing about a session that can change links, nor
    /// about a way whose program lives. Another transport keeps the plain rule.
    fn resumes(&self) -> bool {
        false
    }
    /// How long another connection must answer at least before this one, which
    /// is silent, counts as gone: for a road that ends by itself where it
    /// broke, so that its silence is a pause as a rule.
    fn patience(&self) -> Duration {
        Duration::ZERO
    }
    /// Its link is away and comes back by itself, as the road under it says:
    /// a session of the resumable layer, which ends by itself at its own
    /// deadline or once the far side does not know it. `None` for a transport
    /// that ends with its link, and for one that cannot say.
    fn away(&self) -> Option<Away> {
        None
    }
    /// End it now, whether or not the far side answers.
    fn end(&self);
    fn took(&self) -> Took {
        Took::default()
    }
}

/// The settings of one machine. A limit of zero is no limit.
#[derive(Clone)]
pub(crate) struct Settings {
    /// The machine's name, for the lines of a wait.
    pub name: String,
    pub dial_limit: Duration,
    /// How long a dial may have no byte of the machine. Where nobody `given` it,
    /// each dial in a row that ends by it doubles it for the next one.
    pub answer_limit: Duration,
    pub answer_given: bool,
    /// How long a connection that nobody uses stays; then none is made before
    /// somebody wants one.
    pub idle_limit: Duration,
    /// From this second since 1970 on, by `wall`, it makes no connection.
    pub valid_until: Option<i64>,
    /// How long a connection may give no answer before it is ended.
    pub silent_limit: Duration,
    /// The user said how long: then it ends one that waits for its road too.
    pub silent_given: bool,
    /// How long another connection must answer before a silent one counts as
    /// gone; it is longer after a long silence.
    pub gone_after: Duration,
    /// One connection, and no other after it.
    pub once: bool,
    /// Where the jitter of this machine starts.
    pub seed: u64,
    /// The clock of the state's times, which also tells that the PC slept.
    pub wall: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

impl Settings {
    pub(crate) fn new(name: impl Into<String>) -> Self {
        Settings {
            name: name.into(),
            dial_limit: Duration::from_secs(240),
            answer_limit: Duration::ZERO,
            answer_given: false,
            idle_limit: Duration::ZERO,
            valid_until: None,
            silent_limit: Duration::from_secs(600),
            silent_given: false,
            gone_after: Duration::from_secs(30),
            once: false,
            seed: rand::random(),
            wall: Arc::new(SystemTime::now),
        }
    }
}

/// The first line of a wait comes after this time, each other after
/// [`SAY_EVERY`].
const SAY_FIRST: Duration = Duration::from_millis(1500);
const SAY_EVERY: Duration = Duration::from_secs(5);
/// How often new work that is held back looks for the answer.
const HELD: Duration = Duration::from_millis(20);

/// What the task that owns the connections is asked.
enum Ask<D> {
    Change {
        dialer: D,
        drop_now: bool,
    },
    Set(Settings),
    Stands(bool),
    #[cfg_attr(not(test), allow(dead_code))]
    Kick,
    /// Somebody waits for a connection ([`Pace::wanted`](pace::Pace::wanted)).
    Want {
        sure: bool,
    },
    Woke,
    Retire,
    End,
}

/// What new work finds, and how many changes and wishes were heard by then.
struct Offered<C> {
    offer: Offer<C>,
    changes: u64,
    wants: u64,
}

enum Offer<C> {
    /// Nothing yet: wait.
    Wait,
    Ready(Arc<held::Door<C>>),
    No(Refused),
}

/// The connection of one machine. Dropping it ends each connection.
pub(crate) struct Link<D: Dialer> {
    name: String,
    wall: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    asks: mpsc::UnboundedSender<Ask<D>>,
    state: watch::Receiver<State>,
    offer: watch::Receiver<Offered<D::Conn>>,
    /// The changes asked so far: an offer from before the last one is none.
    changes: AtomicU64,
    /// The wishes for a connection: a refusal from before one is no answer
    /// to it.
    wants: AtomicU64,
    hurry: Hurry,
    /// The [`Using`] that live.
    users: Arc<AtomicUsize>,
}

impl<D: Dialer> Link<D> {
    /// Start to connect, on the runtime of the caller.
    pub(crate) fn start(dialer: D, settings: Settings, slots: Arc<dyn Slots>) -> Link<D> {
        let (asks, asked) = mpsc::unbounded_channel();
        let (state_out, state) = watch::channel(State::default());
        let (offer_out, offer) = watch::channel(Offered { offer: Offer::Wait, changes: 0, wants: 0 });
        let (name, wall) = (settings.name.clone(), settings.wall.clone());
        let (hurry, users) = (Hurry::default(), Arc::<AtomicUsize>::default());
        let actor = actor::Actor::new(dialer, settings, slots, state_out, offer_out, (hurry.clone(), users.clone()));
        tokio::spawn(actor.run(asked));
        Link { name, wall, asks, state, offer, changes: AtomicU64::new(0), wants: AtomicU64::new(0), hurry, users }
    }

    /// The connection for NEW work, waited for. `say` gets the reason of the
    /// wait after 1.5 s and then every 5 s. It fails only at `deadline`, when
    /// the machine refuses, or when this link retires. A machine that refused
    /// is asked again first where its last dial is over 5 s ago. The caller
    /// counts its work in [`Conn::busy`] within [`held::HANDED`]; the
    /// connection stays that long for it.
    pub(crate) async fn current(&self, deadline: Option<Instant>, say: Say) -> Result<Arc<D::Conn>, Refused> {
        self.waited(false, deadline, say).await
    }

    /// [`Link::current`], and a refusal from before this call is no answer:
    /// it comes from a dial after it.
    pub(crate) async fn fresh(&self, deadline: Option<Instant>, say: Say) -> Result<Arc<D::Conn>, Refused> {
        self.waited(true, deadline, say).await
    }

    async fn waited(&self, sure: bool, deadline: Option<Instant>, say: Say) -> Result<Arc<D::Conn>, Refused> {
        let started = Instant::now();
        let (mut want, mut _hurried, mut _waits) = (None, None, None);
        let mut next_line = started + SAY_FIRST;
        let mut offer = self.offer.clone();
        loop {
            let mut held = false;
            {
                let now = offer.borrow_and_update();
                match &now.offer {
                    _ if now.changes < self.changes.load(Ordering::SeqCst) => {}
                    Offer::Ready(door) if door.holds(Instant::now()) => held = true,
                    Offer::Ready(door) => {
                        if let Some(conn) = door.enter() {
                            return Ok(conn);
                        }
                    }
                    Offer::No(refused) if want.is_some_and(|want| now.wants >= want) => return Err(refused.clone()),
                    Offer::No(_) | Offer::Wait => {}
                }
            }
            if deadline.is_some_and(|at| at <= Instant::now()) {
                return Err(self.late(started));
            }
            if want.is_none() {
                // Before the wish: who hears it sees that somebody waits.
                _hurried = (!sure).then(|| self.hurry.one());
                _waits = Some(self.using());
                want = Some(self.wants.fetch_add(1, Ordering::SeqCst) + 1);
                self.ask(Ask::Want { sure });
            }
            let until = deadline.map_or(next_line, |at| at.min(next_line));
            // An answer lets it go, and nothing else tells of one.
            let until = if held { until.min(Instant::now() + HELD) } else { until };
            tokio::select! {
                changed = offer.changed() => if changed.is_err() {
                    let text = format!("the mux of {} ended", self.name);
                    return Err(Refused { code: "not_running", kind: Kind::Refused, text });
                },
                () = tokio::time::sleep_until(until) => if Instant::now() >= next_line {
                    say(&self.waits(started));
                    next_line = Instant::now() + SAY_EVERY;
                },
            }
        }
    }

    /// Whether new work gets `conn` now.
    pub(crate) fn serves(&self, conn: &Arc<D::Conn>) -> bool {
        let now = self.offer.borrow();
        let current = now.changes == self.changes.load(Ordering::SeqCst);
        current && matches!(&now.offer, Offer::Ready(door) if door.is_of(conn))
    }

    /// [`Link::serves`], and no answer of `conn` is late: a command may go
    /// out on it now.
    pub(crate) fn takes(&self, conn: &Arc<D::Conn>) -> bool {
        let late = matches!(&self.offer.borrow().offer, Offer::Ready(door) if door.holds(Instant::now()));
        !late && self.serves(conn)
    }

    /// Until new work does not get `conn` any more.
    pub(crate) async fn moved(&self, conn: &Arc<D::Conn>) {
        let mut offer = self.offer.clone();
        while self.serves(conn) && offer.changed().await.is_ok() {}
    }

    fn waits(&self, started: Instant) -> String {
        let first = if self.state.borrow().is_first() { "the first connection of " } else { "" };
        format!("waiting for {first}{}, {} s: {}", self.name, started.elapsed().as_secs(), self.why())
    }

    fn why(&self) -> String {
        self.state.borrow().why((self.wall)())
    }

    /// The answer at the deadline of a wait.
    fn late(&self, started: Instant) -> Refused {
        if let Offer::No(refused) = &self.offer.borrow().offer {
            return refused.clone();
        }
        let code = self.state.borrow().reason_code.unwrap_or("dial_timeout");
        let text = format!("no connection to {} within {} s: {}", self.name, started.elapsed().as_secs(), self.why());
        Refused { code, kind: Kind::Retry, text }
    }

    /// The state for the status, the pool and the tunnels. Each connection
    /// that new work gets has a generation of its own.
    pub(crate) fn watch(&self) -> watch::Receiver<State> {
        self.state.clone()
    }

    /// Dial with other settings from now on: a dial with the old ones is
    /// dropped. An old connection ends at once with `drop_now`, else once its
    /// work ended. No work that comes after this call gets it.
    pub(crate) fn change(&self, dialer: D, drop_now: bool) {
        self.changes.fetch_add(1, Ordering::SeqCst);
        self.ask(Ask::Change { dialer, drop_now });
    }

    /// Other limits from now on, for the connections that exist too.
    pub(crate) fn set(&self, settings: Settings) {
        self.ask(Ask::Set(settings));
    }

    /// Somebody uses it as long as this lives, also with no work on it.
    pub(crate) fn using(&self) -> Using {
        Using::one_more(&self.users)
    }

    /// Whether a standing tunnel wants the connection.
    pub(crate) fn stands(&self, yes: bool) {
        self.ask(Ask::Stands(yes));
    }

    /// Try now what waits for its time.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn kick(&self) {
        self.ask(Ask::Kick);
    }

    /// Somebody wants a connection, and does not wait for it: a machine that
    /// refused is asked again too, 5 s after its last dial at the soonest.
    pub(crate) fn want(&self) {
        self.wants.fetch_add(1, Ordering::SeqCst);
        self.ask(Ask::Want { sure: true });
    }

    /// The network changed, or the PC slept: ask each connection at once
    /// whether it still answers. A jump of the clock does this by itself.
    pub(crate) fn woke(&self) {
        self.ask(Ask::Woke);
    }

    /// Make no new connection; the present ones stay until their work ends.
    pub(crate) fn retire(&self) {
        self.ask(Ask::Retire);
    }

    /// End each connection, with a moment for the goodbye.
    pub(crate) async fn end(&self) {
        self.ask(Ask::End);
        let mut state = self.state.clone();
        while state.changed().await.is_ok() {}
    }

    /// After [`Link::end`] nobody hears it, and nothing is left to do.
    fn ask(&self, ask: Ask<D>) {
        let _ = self.asks.send(ask);
    }
}
