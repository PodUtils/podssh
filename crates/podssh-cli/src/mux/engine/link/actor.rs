//! The task that owns the connections of a link, and each decision about
//! them.

#[path = "publish.rs"]
mod publish;

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use super::held::{Event, Held};
use super::pace::{End, Pace};
use super::state::{Ended, State};
use super::{Ask, BoxFuture, Conn, DialFailed, Dialer, Kind, Offered, Settings, Slots, Ticket, Took};

/// The code of a login that the SSH server did not take.
pub(super) const LOGIN_REFUSED: &str = "login_refused";
/// Two connections at most: the one for new work, and one that finishes.
const MOST: usize = 2;
/// One that waits for its road takes no place of the two, or nobody would dial
/// for as long as its far side keeps it. So many are held in all: each more
/// needs a road that let a login in and went away again under a command.
const ALL: usize = 8;
/// How often the work of a connection is looked at that leaves, or that
/// somebody just got. At rest only the questions and the tries wake the task.
const TICK: Duration = Duration::from_secs(1);
/// The longest wait with nothing planned.
const LONGEST: Duration = Duration::from_secs(3600);
/// A step of the clock that is this much longer than the wait was: the PC
/// slept.
const JUMP: Duration = Duration::from_secs(5);
/// After a replacement came up, the next one for a silence waits this long:
/// a connection that is slow again and again makes no storm of logins.
const APART: Duration = Duration::from_secs(10);

/// How long the end of the link waits for the ends of its connections.
const GOODBYES: Duration = Duration::from_secs(1);

/// What a dial is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wish {
    /// A connection for new work.
    Serve,
    /// The first way again, while a fallback serves.
    Back,
}

/// The one dial: first the place to dial in, then the try itself. The link's
/// task polls it, so a dial that is dropped has ended before another starts.
struct Dial<C> {
    wish: Wish,
    way: usize,
    step: Step<C>,
}

enum Step<C> {
    Queued(BoxFuture<'static, Ticket>),
    Runs { since: Instant, try_: BoxFuture<'static, Result<C, DialFailed>> },
}

enum Stepped<C> {
    Slot(Ticket),
    Done { since: Instant, result: Result<C, DialFailed> },
}

pub(super) struct Actor<D: Dialer> {
    dialer: Arc<D>,
    settings: Settings,
    slots: Arc<dyn Slots>,
    state_out: watch::Sender<State>,
    offer_out: watch::Sender<Offered<D::Conn>>,
    /// The generation of the connection on offer.
    offered: Option<u64>,
    /// The changes done so far.
    changes: u64,
    /// The wishes heard so far.
    wants: u64,
    held: Vec<Held<D::Conn>>,
    dial: Option<Dial<D::Conn>>,
    pace: Pace,
    /// The key files of the last login that was refused.
    keys: u64,
    /// The connection for new work.
    chosen: Option<u64>,
    generation: u64,
    replaced: Option<Instant>,
    retiring: bool,
    /// The last trouble: what a wait names.
    failure: Option<DialFailed>,
    retry_at: Option<(Instant, SystemTime)>,
    drops: u64,
    /// The last connections that ended beside another one, [`ALL`] at most,
    /// and how many did.
    ends: Vec<Ended>,
    ended: usize,
    failed_tries: u32,
    events: mpsc::UnboundedSender<Event>,
    happened: mpsc::UnboundedReceiver<Event>,
}

impl<D: Dialer> Actor<D> {
    pub(super) fn new(
        dialer: D,
        settings: Settings,
        slots: Arc<dyn Slots>,
        state_out: watch::Sender<State>,
        offer_out: watch::Sender<Offered<D::Conn>>,
    ) -> Self {
        let (events, happened) = mpsc::unbounded_channel();
        let pace = Pace::new(dialer.ways(), settings.seed, Instant::now());
        Actor {
            dialer: Arc::new(dialer),
            settings,
            slots,
            state_out,
            offer_out,
            offered: None,
            changes: 0,
            wants: 0,
            held: Vec::new(),
            dial: None,
            pace,
            keys: 0,
            chosen: None,
            generation: 0,
            replaced: None,
            retiring: false,
            failure: None,
            retry_at: None,
            drops: 0,
            ends: Vec::new(),
            ended: 0,
            failed_tries: 0,
            events,
            happened,
        }
    }

    pub(super) async fn run(mut self, mut asked: mpsc::UnboundedReceiver<Ask<D>>) {
        loop {
            let now = Instant::now();
            self.step(now);
            self.publish(now);
            let next = self.next(now);
            let wall = (self.settings.wall)();
            tokio::select! {
                biased;
                ask = asked.recv() => match ask {
                    Some(Ask::End) | None => break,
                    Some(ask) => self.asked(ask),
                },
                Some(event) = self.happened.recv() => self.happened(event),
                stepped = Self::dialing(&mut self.dial) => self.stepped(stepped),
                () = tokio::time::sleep_until(next) => {}
            }
            // The timer's clock stands still in a sleep on some systems and
            // runs on in others: the wall clock tells it on each.
            let passed = (self.settings.wall)().duration_since(wall).unwrap_or_default();
            if passed > next - now + JUMP {
                self.woke();
            }
        }
        self.dial = None;
        // The state stays open until each has said goodbye.
        let ending: Vec<_> = self.held.drain(..).map(|held| (held.conn.clone(), held.end()).0).collect();
        let goodbyes = async {
            for conn in &ending {
                conn.closed().await;
            }
        };
        let _ = tokio::time::timeout(GOODBYES, goodbyes).await;
    }

    /// The next step of the dial; never, with none.
    async fn dialing(dial: &mut Option<Dial<D::Conn>>) -> Stepped<D::Conn> {
        match dial {
            None => std::future::pending().await,
            Some(Dial { step: Step::Queued(slot), .. }) => Stepped::Slot(slot.await),
            Some(Dial { step: Step::Runs { since, try_ }, .. }) => {
                let result = try_.await;
                Stepped::Done { since: *since, result }
            }
        }
    }

    fn asked(&mut self, ask: Ask<D>) {
        let now = Instant::now();
        match ask {
            Ask::Change { dialer, drop_now } => {
                self.changes += 1;
                self.dial = None;
                self.pace = Pace::new(dialer.ways(), self.settings.seed ^ self.generation, now);
                self.dialer = Arc::new(dialer);
                self.failure = None;
                self.failed_tries = 0;
                self.replaced = None;
                for held in &mut self.held {
                    held.stale = true;
                }
                if drop_now {
                    for held in std::mem::take(&mut self.held) {
                        self.release(held, "the machine changed");
                    }
                }
            }
            Ask::Set(settings) => self.settings = settings,
            Ask::Kick => self.pace.now(now),
            Ask::Want { sure } => {
                self.wants += 1;
                let sure = sure || self.has_other_keys();
                self.pace.wanted(sure, now);
                self.held.iter_mut().for_each(|held| held.wanted(now));
            }
            Ask::Woke => self.woke(),
            Ask::Retire => {
                self.retiring = true;
                self.dial = None;
            }
            // The loop takes it.
            Ask::End => {}
        }
    }

    /// Whether a key file changed since the server refused the login.
    fn has_other_keys(&self) -> bool {
        self.pace.login_refused() && self.dialer.keys() != self.keys
    }

    fn woke(&mut self) {
        let now = Instant::now();
        self.held.iter_mut().for_each(|held| held.woke(now));
        self.pace.hurry(now);
    }

    fn happened(&mut self, event: Event) {
        let now = Instant::now();
        match event {
            // The next step looks at it.
            Event::Entered => {}
            Event::Probed { generation, answer } => {
                if let Some(held) = self.held.iter_mut().find(|h| h.generation == generation) {
                    held.probed(answer, now);
                }
            }
            Event::Closed { generation, why } => {
                if let Some(at) = self.held.iter().position(|h| h.generation == generation) {
                    self.lost(at, why, now);
                }
            }
        }
    }

    /// The connection at `at` is gone, its work with it.
    fn lost(&mut self, at: usize, why: String, now: Instant) {
        let held = self.held.remove(at);
        self.drops += 1;
        // The silence was the trouble already.
        if !held.stale && self.chosen == Some(held.generation) && held.silence.is_none() {
            self.pace.trouble(held.steady(now), now);
        }
        let last = !held.stale && self.held.iter().all(|h| h.stale);
        if last {
            self.failure =
                Some(DialFailed { code: "connection_lost", kind: Kind::Retry, text: why.clone(), exit_code: None });
        }
        if !last || held.away.is_some() {
            self.record(held.generation, held.work(), why);
        }
        held.end();
    }

    fn stepped(&mut self, stepped: Stepped<D::Conn>) {
        let now = Instant::now();
        let Some(Dial { wish, way, .. }) = self.dial.take() else { return };
        match stepped {
            Stepped::Slot(ticket) => {
                let try_ = self.try_(way, ticket);
                self.dial = Some(Dial { wish, way, step: Step::Runs { since: now, try_ } });
            }
            Stepped::Done { since, result: Ok(conn) } => self.connected(conn, way, now - since),
            Stepped::Done { result: Err(_), .. } if wish == Wish::Back => self.pace.back_failed(now),
            Stepped::Done { result: Err(failed), .. } => {
                self.failed_tries += 1;
                let end = match (failed.kind, failed.code) {
                    (Kind::Refused, LOGIN_REFUSED) => End::Login,
                    (Kind::Refused, _) => End::Refused,
                    _ => End::Failed,
                };
                self.pace.dial_failed(end, now);
                if end == End::Login {
                    self.keys = self.dialer.keys();
                }
                self.failure = Some(failed);
            }
        }
    }

    /// The try over `way`, within the limit; its place is given back at its
    /// end.
    fn try_(&self, way: usize, ticket: Ticket) -> BoxFuture<'static, Result<D::Conn, DialFailed>> {
        let (dialer, limit) = (self.dialer.clone(), self.settings.dial_limit);
        Box::pin(async move {
            let dialed = dialer.dial(way);
            let result = if limit.is_zero() {
                dialed.await
            } else {
                tokio::time::timeout(limit, dialed).await.unwrap_or_else(|_| {
                    Err(DialFailed {
                        code: "dial_timeout",
                        kind: Kind::Retry,
                        text: format!("no connection within {} s", limit.as_secs()),
                        exit_code: None,
                    })
                })
            };
            drop(ticket);
            result
        })
    }

    fn connected(&mut self, conn: D::Conn, way: usize, whole: Duration) {
        let now = Instant::now();
        self.generation += 1;
        if self.held.iter().any(|h| !h.stale) {
            self.replaced = Some(now);
        }
        let took = conn.took();
        let took = Took { dial: took.dial.or(Some(whole)), login: took.login };
        let since = (self.settings.wall)();
        self.held.push(Held::new(conn, self.generation, way, took, since, self.events.clone()));
        self.pace.connected(way, now);
        self.failed_tries = 0;
        self.failure = None;
    }

    /// Every decision that a moment asks for.
    fn step(&mut self, now: Instant) {
        self.look(now);
        self.chosen = self.choose();
        self.bury(now);
        self.let_go(now);
        if let Some(chosen) = self.serving() {
            if chosen.steady(now) {
                let way = chosen.way;
                self.pace.steady(way);
            }
        }
        if self.dial.is_none() && self.has_other_keys() {
            self.pace.wanted(true, now);
        }
        // A wait for a place that nothing needs any more; a dial that runs
        // stays.
        let wish = self.wish(now);
        if self.dial.as_ref().is_some_and(|d| matches!(d.step, Step::Queued(_)) && wish.is_none()) {
            self.dial = None;
        }
        if let (Some(wish), None) = (wish, &self.dial) {
            self.start(wish);
        }
    }

    fn look(&mut self, now: Instant) {
        let wall = (self.settings.wall)();
        for held in &mut self.held {
            let began = held.look(now, wall);
            if held.silence.is_none() {
                held.silent_since = None;
            }
            if !began {
                continue;
            }
            held.silent_since = held.silence.and_then(|s| wall.checked_sub(now - s.since));
            if !held.stale && self.chosen == Some(held.generation) {
                self.pace.trouble(held.steady(now), now);
                if let Some(at) = self.replaced {
                    self.pace.not_before(at + APART);
                }
            }
        }
        let (limit, gave) = (self.settings.silent_limit, self.settings.silent_given);
        while let Some(at) = self.held.iter().position(|h| h.over_limit(limit, gave, now)) {
            self.lost(at, format!("no answer for {} s", limit.as_secs()), now);
        }
    }

    /// End each silent connection that is gone while the machine lives, as the
    /// one for new work proves.
    fn bury(&mut self, now: Instant) {
        let after = self.settings.gone_after;
        while let Some(at) =
            self.serving().and_then(|other| self.held.iter().position(|h| h.is_gone(other, after, now)))
        {
            let why = "the machine answers on another connection, and not on this one";
            self.lost(at, why.to_string(), now);
        }
    }

    /// The connection for new work: one that answers before one that does
    /// not, then the first way, then the one with work, so that the idle one
    /// can go and nothing is moved; else the present one stays.
    fn choose(&self) -> Option<u64> {
        let rank = |h: &&Held<D::Conn>| {
            (!h.answers(), h.way, h.conn.busy() == 0, self.chosen != Some(h.generation), h.generation)
        };
        self.held.iter().filter(|h| !h.stale).min_by_key(rank).map(|h| h.generation)
    }

    /// The chosen connection, where it answers.
    fn serving(&self) -> Option<&Held<D::Conn>> {
        self.held.iter().find(|h| Some(h.generation) == self.chosen && h.answers())
    }

    /// End each idle connection that new work does not need.
    fn let_go(&mut self, now: Instant) {
        let served = self.serving().is_some();
        // Two that do not answer: the idle one makes room for the next try.
        let full = self.full() && self.dial.is_none() && now >= self.pace.next();
        let mut room = !served && full && !self.retiring;
        let mut at = 0;
        while at < self.held.len() {
            let held = &self.held[at];
            let spare = Some(held.generation) != self.chosen && served;
            let gives_room = room && held.silence.is_some() && (!held.conn.resumes() || self.held.len() >= ALL);
            if (held.stale || self.retiring || spare || gives_room) && held.leaves(now) {
                room &= !gives_room;
                let idle = self.held.remove(at);
                self.release(idle, "no work remains");
            } else {
                at += 1;
            }
        }
        if self.held.iter().all(|h| Some(h.generation) != self.chosen) {
            self.chosen = self.choose();
        }
    }

    /// Whether there is no place for one more.
    fn full(&self) -> bool {
        self.held.len() >= ALL || self.held.iter().filter(|h| h.silence.is_none() || !h.conn.resumes()).count() >= MOST
    }

    /// What a dial is needed for now, whether or not one runs.
    fn wish(&self, now: Instant) -> Option<Wish> {
        if self.retiring || self.over() || self.full() {
            return None;
        }
        match self.serving() {
            Some(chosen) => (chosen.way > 0 && self.pace.back().is_some_and(|at| at <= now)).then_some(Wish::Back),
            // A connection in doubt answers or is silent in a moment.
            None if self.held.iter().any(|h| !h.stale && h.silence.is_none()) => None,
            None => (self.pace.next() <= now).then_some(Wish::Serve),
        }
    }

    /// The one connection of [`Settings::once`] was made.
    fn over(&self) -> bool {
        self.settings.once && self.generation > 0
    }

    fn start(&mut self, wish: Wish) {
        let way = if wish == Wish::Back { 0 } else { self.pace.way() };
        let slots = self.slots.clone();
        let slot = Box::pin(async move { slots.take().await });
        self.dial = Some(Dial { wish, way, step: Step::Queued(slot) });
    }

    /// When the next step is due.
    fn next(&self, now: Instant) -> Instant {
        // A connection that is not the one for new work leaves once idle.
        let moves = self.retiring && !self.held.is_empty() || self.held.len() > 1;
        let looks = moves
            || self
                .held
                .iter()
                .any(|h| h.stale || h.begins(now) || h.away.is_some() || h.silence.is_some() && h.conn.resumes());
        let tick = match (looks, self.pace.login_refused()) {
            (true, _) => TICK,
            // A key file may change.
            (_, true) => super::pace::LONGEST,
            _ => LONGEST,
        };
        let tick = now + tick;
        let looks = self.held.iter().map(|h| h.next_look(self.settings.silent_limit));
        let times = looks.chain([self.pace.next()]).chain(self.pace.back());
        times.filter(|at| *at > now).min().map_or(tick, |at| at.min(tick))
    }
}
