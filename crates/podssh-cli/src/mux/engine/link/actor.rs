//! The task that owns the connections of a link, and each decision about
//! them.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use super::held::{Event, Held};
use super::pace::Pace;
use super::state::{Phase, State};
use super::{Ask, BoxFuture, Conn, DialFailed, Dialer, Kind, Offer, Offered, Refused, Settings, Slots, Ticket, Took};

/// Two connections at most: the one for new work, and one that finishes.
const MOST: usize = 2;
/// How often the work of the connections is looked at ...
const TICK: Duration = Duration::from_secs(1);
/// ... and the clock, with no connection.
const TICK_DOWN: Duration = Duration::from_secs(5);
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
    held: Vec<Held<D::Conn>>,
    dial: Option<Dial<D::Conn>>,
    pace: Pace,
    /// The connection for new work.
    chosen: Option<u64>,
    generation: u64,
    replaced: Option<Instant>,
    retiring: bool,
    /// The last trouble: what a wait names.
    failure: Option<DialFailed>,
    retry_at: Option<(Instant, SystemTime)>,
    drops: u64,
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
            held: Vec::new(),
            dial: None,
            pace,
            chosen: None,
            generation: 0,
            replaced: None,
            retiring: false,
            failure: None,
            retry_at: None,
            drops: 0,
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
                    self.held.drain(..).for_each(Held::end);
                }
            }
            Ask::Set(settings) => self.settings = settings,
            Ask::Kick => self.pace.now(now),
            Ask::Woke => self.woke(),
            Ask::Retire => {
                self.retiring = true;
                self.dial = None;
            }
            // The loop takes it.
            Ask::End => {}
        }
    }

    fn woke(&mut self) {
        let now = Instant::now();
        self.held.iter_mut().for_each(|held| held.woke(now));
        self.pace.hurry(now);
    }

    fn happened(&mut self, event: Event) {
        let now = Instant::now();
        match event {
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
        if !held.stale && self.held.iter().all(|h| h.stale) {
            self.failure = Some(DialFailed { code: "connection_lost", kind: Kind::Retry, text: why, exit_code: None });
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
                self.pace.dial_failed(failed.kind == Kind::Refused, now);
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
        self.let_go(now);
        if let Some(chosen) = self.serving() {
            if chosen.steady(now) {
                let way = chosen.way;
                self.pace.steady(way);
            }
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
            let began = held.look(now);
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
        let limit = self.settings.silent_limit;
        while let Some(at) = self.held.iter().position(|h| h.over_limit(limit, now)) {
            self.lost(at, format!("no answer for {} s", limit.as_secs()), now);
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
        let full = self.held.len() >= MOST && self.dial.is_none() && now >= self.pace.next();
        let mut room = !served && full && !self.retiring;
        let mut at = 0;
        while at < self.held.len() {
            let held = &self.held[at];
            let spare = Some(held.generation) != self.chosen && served;
            let gives_room = room && held.silence.is_some();
            if (held.stale || self.retiring || spare || gives_room) && held.leaves(now) {
                room &= !gives_room;
                self.held.remove(at).end();
            } else {
                at += 1;
            }
        }
        if self.held.iter().all(|h| Some(h.generation) != self.chosen) {
            self.chosen = self.choose();
        }
    }

    /// What a dial is needed for now, whether or not one runs.
    fn wish(&self, now: Instant) -> Option<Wish> {
        if self.retiring || self.over() || self.held.len() >= MOST {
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
        let tick = now + if self.held.is_empty() { TICK_DOWN } else { TICK };
        let looks = self.held.iter().map(|h| h.next_look(self.settings.silent_limit));
        let times = looks.chain([self.pace.next()]).chain(self.pace.back());
        times.filter(|at| *at > now).min().map_or(tick, |at| at.min(tick))
    }

    fn publish(&mut self, now: Instant) {
        let state = self.state(now);
        let refused = (state.phase == Phase::Refused).then(|| Refused {
            code: state.reason_code.unwrap_or("internal"),
            kind: Kind::Refused,
            text: state.waiting_reason.clone().unwrap_or_default(),
        });
        self.state_out.send_if_modified(|old| {
            let changed = *old != state;
            *old = state;
            changed
        });
        let ready = self.serving().map(|h| (h.generation, h.door.clone()));
        let offered = ready.as_ref().map(|(generation, _)| *generation);
        let offer = match (ready, refused) {
            (Some((_, door)), _) => Offer::Ready(door),
            (None, Some(refused)) => Offer::No(refused),
            (None, None) if self.retiring => Offer::No(Refused {
                code: "busy_elsewhere",
                kind: Kind::Retry,
                text: format!("another process takes over the connection to {}", self.settings.name),
            }),
            (None, None) => Offer::Wait,
        };
        let same = |old: &Offered<D::Conn>| match (&old.offer, &offer) {
            _ if old.changes != self.changes => false,
            (Offer::Ready(_), Offer::Ready(_)) => self.offered == offered,
            (Offer::Wait, Offer::Wait) => true,
            (Offer::No(a), Offer::No(b)) => a == b,
            _ => false,
        };
        let same = same(&self.offer_out.borrow());
        if !same {
            self.offered = offered;
            self.offer_out.send_replace(Offered { offer, changes: self.changes });
        }
    }

    fn state(&mut self, now: Instant) -> State {
        let chosen = self.held.iter().find(|h| Some(h.generation) == self.chosen);
        let queued = self.dial.as_ref().is_some_and(|d| matches!(d.step, Step::Queued(_)));
        let phase = match chosen {
            Some(held) if held.silence.is_some() => Phase::Silent,
            Some(_) => Phase::Up,
            None if self.dial.is_some() => Phase::Connecting,
            None if self.pace.refused(now) => Phase::Refused,
            None => Phase::Down,
        };
        let failure = self.failure.as_ref();
        let (code, reason) = match phase {
            Phase::Up => (None, None),
            Phase::Silent => {
                let tried = failure.map(|f| format!("; a second connection failed: {}", f.text)).unwrap_or_default();
                (Some("machine_silent"), Some(format!("the machine does not answer{tried}")))
            }
            _ if queued => (Some("dial_queued"), Some("other machines of this home connect now".to_string())),
            Phase::Down if self.held.len() >= MOST => {
                let text = "both connections with the old settings still have work";
                (Some("sessions_full"), Some(text.to_string()))
            }
            _ => (failure.map(|f| f.code), failure.map(|f| f.text.clone())),
        };
        let waits = !self.retiring && !self.over() && self.dial.is_none() && !matches!(phase, Phase::Up);
        let ms = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
        let (took, retry_at) = (chosen.map(|h| h.took).unwrap_or_default(), waits.then(|| self.pace.next()));
        let state = State {
            phase,
            since: chosen.map(|h| h.since),
            silent_since: chosen.and_then(|h| h.silent_since),
            round_trip_ms: chosen.and_then(|h| h.round_trip).map(ms),
            drops: self.drops,
            failed_tries: self.failed_tries,
            waiting_reason: reason,
            reason_code: code,
            dial_exit_code: failure.and_then(|f| f.exit_code).filter(|_| phase != Phase::Up),
            retry_at: None,
            way: chosen.map_or(self.dial.as_ref().map_or(self.pace.way(), |d| d.way), |h| h.way),
            dial_ms: took.dial.map(ms),
            login_ms: took.login.map(ms),
            generation: self.chosen.unwrap_or(0),
            connections: self.held.len(),
            retiring: self.retiring,
        };
        State { retry_at: self.at(retry_at, now), ..state }
    }

    /// `next` on the wall clock, read once for each time that is planned, so
    /// that a state that stays the same wakes nobody.
    fn at(&mut self, next: Option<Instant>, now: Instant) -> Option<SystemTime> {
        let next = next?;
        match self.retry_at {
            Some((of, at)) if of == next => Some(at),
            _ => {
                let at = (self.settings.wall)() + next.saturating_duration_since(now);
                self.retry_at = Some((next, at));
                Some(at)
            }
        }
    }
}
