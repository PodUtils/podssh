//! One connection as the link holds it: its probes, its silence, and the
//! door through which new work gets it.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::{Away, Conn, Took, Waits};

/// A connection is asked this long after its last answer, whatever bytes came
/// since: a far side that asks by itself sends some each time, and the round
/// trip would never be measured.
const ASK_EVERY: Duration = Duration::from_secs(10);
/// The same while somebody waits for it, for work that runs or at a far
/// listener, and for [`USED`] after somebody came: the next command must not
/// be the first to find that nothing answers.
const ASK_EVERY_BUSY: Duration = Duration::from_secs(3);
const USED: Duration = Duration::from_secs(300);
/// The same for [`JUST`] after somebody came: with an answer this often no
/// command of a row finds the connection [`QUIET`].
const ASK_EVERY_USED: Duration = Duration::from_millis(1500);
const JUST: Duration = Duration::from_secs(60);
/// A connection that gave no byte for this long may have ended with no sign:
/// a command is sent on it only once it answered a question.
pub(super) const QUIET: Duration = Duration::from_secs(2);
/// An answer that takes longer is late: the connection is silent.
pub(super) const LATE: Duration = Duration::from_secs(2);
/// A command that comes while an answer takes longer than two round trips and
/// this is held back, not sent: the answer lets it go, or the silence that
/// begins at [`LATE`] sends it to the next connection.
const SLOW: Duration = Duration::from_secs(1);
/// One that was silent twice within this time is sick: its way stalls, and
/// will again.
const SICK: Duration = Duration::from_secs(600);
/// TCP's longest pause between two tries, and a little more.
const RETRY_MOST: Duration = Duration::from_secs(130);
/// A connection handed out is not ended as idle for this long, so that the
/// caller has time to count its work.
pub(crate) const HANDED: Duration = Duration::from_secs(2);
/// Whose connection ends hears it a little sooner than the link: what was on
/// it this long ago ended with it.
const ENDS: Duration = Duration::from_secs(3);

/// What the tasks of a connection tell the link.
pub(super) enum Event {
    Closed { generation: u64, why: String },
    Probed { generation: u64, answer: Result<Duration, ()> },
    Entered,
}

/// Where new work gets a connection. Once shut, nothing gets it: so no
/// caller holds a connection that ends as idle in the same moment.
pub(super) struct Door<C> {
    conn: Arc<C>,
    /// Tells the link that somebody came in: work begins, and is looked at
    /// more often.
    came: UnboundedSender<Event>,
    /// When it was handed out last; `None` once shut.
    open: Mutex<Option<Instant>>,
    /// When somebody came in last.
    used: Mutex<Option<Instant>>,
    /// The question that waits for its answer: since when, and the time that
    /// the answer takes at most.
    asked: Mutex<Option<(Instant, Duration)>>,
}

impl<C: Conn> Door<C> {
    /// Whether a command must not go in now: no byte came for [`QUIET`], or
    /// the answer that is under way is later than it ever was. Each byte
    /// counts as one.
    pub(super) fn holds(&self, now: Instant) -> bool {
        let heard = self.conn.last_heard();
        let asked = *self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        self.conn.away().is_some()
            || now >= heard + QUIET
            || asked.is_some_and(|(since, most)| now >= since.max(heard) + most)
    }

    fn asks(&self, asked: Option<(Instant, Duration)>) {
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner) = asked;
    }

    fn used(&self, within: Duration, now: Instant) -> bool {
        self.used.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|at| now < at + within)
    }

    pub(super) fn enter(&self) -> Option<Arc<C>> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.as_mut().map(|last| {
            *last = Instant::now();
            *self.used.lock().unwrap_or_else(PoisonError::into_inner) = Some(*last);
            let _ = self.came.send(Event::Entered);
            self.conn.clone()
        })
    }

    /// Whether somebody came in within `time`.
    fn entered(&self, time: Duration, now: Instant) -> bool {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.is_some_and(|last| now < last + time)
    }

    pub(super) fn is_of(&self, conn: &Arc<C>) -> bool {
        Arc::ptr_eq(&self.conn, conn)
    }

    /// Shut it, unless somebody came in after `since`.
    fn shut(&self, since: Instant) -> bool {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if open.is_some_and(|last| last > since) {
            return false;
        }
        *open = None;
        true
    }
}

/// Silence: since when the answer is missing, and from when the limit counts
/// (the PC's own sleep is no silence of the machine).
#[derive(Debug, Clone, Copy)]
pub(super) struct Silence {
    pub since: Instant,
    pub counted: Instant,
}

/// A task that ends with its owner.
struct Task(JoinHandle<()>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(super) struct Held<C: Conn> {
    pub conn: Arc<C>,
    pub door: Arc<Door<C>>,
    pub generation: u64,
    pub way: usize,
    pub since: SystemTime,
    pub opened: Instant,
    /// Made with settings that a change replaced: no new work gets it.
    pub stale: bool,
    pub silence: Option<Silence>,
    pub silent_since: Option<SystemTime>,
    /// When its last two silences began, the last one first.
    silences: [Option<Instant>; 2],
    /// It is silent as its road is away, and comes back by itself.
    pub away: Option<Away>,
    /// When it was so last: from then on its silence is the machine's.
    was_away: Option<Instant>,
    /// Since when its road is lost, and until when, on the wall clock: read
    /// once, as the state must stay the same.
    waits: Option<(Away, SystemTime, Option<SystemTime>)>,
    /// The most work that was seen on it within [`ENDS`].
    work: (usize, Instant),
    pub round_trip: Option<Duration>,
    pub took: Took,
    /// The question that waits for its answer, and since when.
    probing: Option<(Instant, Task)>,
    /// Ask at the next step, however short ago the last answer is.
    ask_now: bool,
    /// After a sleep: no new work before a byte came after this moment.
    doubt: Option<Instant>,
    /// Since when it answers, where it does.
    well: Instant,
    /// When the last question ended, with an answer or not; at first the
    /// login.
    asked: Instant,
    events: UnboundedSender<Event>,
    _closed: Task,
}

impl<C: Conn> Held<C> {
    pub(super) fn new(
        conn: C,
        generation: u64,
        way: usize,
        took: Took,
        since: SystemTime,
        events: UnboundedSender<Event>,
    ) -> Held<C> {
        let conn = Arc::new(conn);
        let (watched, out) = (conn.clone(), events.clone());
        let closed = tokio::spawn(async move {
            let why = watched.closed().await;
            let _ = out.send(Event::Closed { generation, why });
        });
        let now = Instant::now();
        Held {
            door: Arc::new(Door {
                conn: conn.clone(),
                came: events.clone(),
                open: Mutex::new(Some(now)),
                used: Mutex::default(),
                asked: Mutex::default(),
            }),
            conn,
            generation,
            way,
            since,
            opened: now,
            stale: false,
            silence: None,
            silent_since: None,
            silences: [None; 2],
            away: None,
            was_away: None,
            waits: None,
            work: (0, now),
            round_trip: None,
            took,
            probing: None,
            ask_now: false,
            doubt: None,
            well: now,
            asked: now,
            events,
            _closed: Task(closed),
        }
    }

    /// Whether new work may go on it as far as its answers tell.
    pub(super) fn answers(&self) -> bool {
        self.away.is_none() && self.silence.is_none() && self.doubt.is_none()
    }

    /// Whether it stalls again and again. New work that came back to it after
    /// each stall would wait for the next one, and the healthy connection would
    /// be given up each time.
    pub(super) fn sick(&self, now: Instant) -> bool {
        self.silences[1].is_some_and(|before| now < before + SICK)
    }

    pub(super) fn steady(&self, now: Instant) -> bool {
        now - self.opened >= super::pace::STEADY || self.conn.worked()
    }

    pub(super) fn probed(&mut self, answer: Result<Duration, ()>, now: Instant) {
        self.probing = None;
        self.door.asks(None);
        self.asked = now;
        if let Ok(round_trip) = answer {
            self.round_trip = Some(round_trip);
            self.silence = None;
            self.doubt = None;
        }
    }

    /// How long an answer takes at most where nothing is wrong. Before the
    /// first one the login tells it, which took more than two round trips.
    fn longest(&self) -> Option<Duration> {
        let trips = self.round_trip.map(|trip| trip * 2).or(self.took.login).or(self.took.dial);
        trips.map(|trips| trips + SLOW)
    }

    /// Somebody wants to send on it: where it was [`QUIET`], its answer
    /// decides, so ask now.
    pub(super) fn wanted(&mut self, now: Instant) {
        self.ask_now |= self.probing.is_none() && now >= self.conn.last_heard() + QUIET;
    }

    /// The PC slept, or its network changed: ask now, and count nothing that
    /// passed before.
    pub(super) fn woke(&mut self, now: Instant) {
        self.doubt = Some(now);
        self.ask_now = true;
        if let Some((started, _)) = &mut self.probing {
            *started = now;
            self.door.asks(self.longest().map(|most| (now, most)));
        }
        if let Some(silence) = &mut self.silence {
            silence.counted = now;
        }
    }

    /// Read the silence again, and ask where it is time; true when the
    /// silence begins with this step. `wall` is the time of `now`.
    pub(super) fn look(&mut self, now: Instant, wall: SystemTime) -> bool {
        let began = self.hear(now);
        self.away = self.conn.away();
        if self.away.is_some() {
            self.was_away = Some(now);
        }
        match self.away {
            Some(away) if self.waits.is_some_and(|(shown, ..)| shown == away) => {}
            Some(away) => {
                let since = wall.checked_sub(now.saturating_duration_since(away.lost)).unwrap_or(wall);
                let until = wall.checked_add(away.until.saturating_duration_since(now));
                self.waits = Some((away, since, until));
            }
            None => self.waits = None,
        }
        let busy = self.conn.busy();
        if busy >= self.work.0 || now > self.work.1 + ENDS {
            self.work = (busy, now);
        }
        began
    }

    /// It as the state tells it, while its road is lost.
    pub(super) fn waits(&self, limit: Option<Duration>) -> Option<Waits> {
        let (away, since, mut until) = self.waits?;
        if let (Some(limit), Some(quiet)) = (limit.filter(|d| !d.is_zero()), self.silence) {
            // The explicit silence clock can begin before the layer sees loss.
            if let Some(end) = quiet.counted.checked_add(limit).filter(|end| *end < away.until) {
                until = since.checked_add(end.saturating_duration_since(away.lost));
            }
        }
        Some(Waits { connection: self.generation, since, until, work: self.conn.busy() })
    }

    /// What ends with it.
    pub(super) fn work(&self) -> usize {
        self.work.0.max(self.conn.busy())
    }

    fn hear(&mut self, now: Instant) -> bool {
        let heard = self.conn.last_heard();
        if !self.answers() {
            self.well = now;
        }
        if self.silence.is_some_and(|s| heard > s.since) {
            self.silence = None;
        }
        if self.doubt.is_some_and(|since| heard > since) {
            self.doubt = None;
        }
        if self.probing.is_none() && (self.ask_now || now >= self.ask_at()) {
            self.ask_now = false;
            self.ask(now);
        }
        let owed = self.owed(heard);
        if self.silence.is_none() && owed.is_some_and(|since| now >= since + LATE) {
            self.silence = owed.map(|since| Silence { since, counted: since });
            self.silences = [Some(now), self.silences[0]];
            return true;
        }
        false
    }

    fn ask_at(&self) -> Instant {
        let after = match self.conn.awaited() || self.door.used(USED, self.asked) {
            _ if self.door.used(JUST, self.asked) => ASK_EVERY_USED,
            true => ASK_EVERY_BUSY,
            false => ASK_EVERY,
        };
        self.asked + after
    }

    /// Since when an answer is missing. Each byte counts as one: the reply
    /// can stand behind much output.
    fn owed(&self, heard: Instant) -> Option<Instant> {
        self.probing.as_ref().map(|(started, _)| (*started).max(heard))
    }

    fn ask(&mut self, now: Instant) {
        let (conn, out, generation) = (self.conn.clone(), self.events.clone(), self.generation);
        let task = tokio::spawn(async move {
            let answer = conn.probe().await;
            let _ = out.send(Event::Probed { generation, answer });
        });
        self.probing = Some((now, Task(task)));
        self.door.asks(self.longest().map(|most| (now, most)));
    }

    /// When [`Held::look`] has something to do next, apart from the ticks.
    pub(super) fn next_look(&self, limit: Duration) -> Instant {
        let heard = self.conn.last_heard();
        match (self.silence, self.owed(heard)) {
            (Some(silence), _) if !limit.is_zero() => silence.counted.checked_add(limit).unwrap_or(heard),
            (Some(_), _) => heard + Duration::from_secs(86_400),
            (None, Some(since)) => since + LATE,
            (None, None) => self.ask_at(),
        }
    }

    /// Whether its work may begin at any moment: then it is looked at more
    /// often than its questions need.
    pub(super) fn begins(&self, now: Instant) -> bool {
        self.door.entered(HANDED + Duration::from_secs(1), now)
    }

    /// Since when it answers without a pause.
    pub(super) fn answers_since(&self) -> Option<Instant> {
        self.answers().then_some(self.well)
    }

    /// Whether it is gone, while the machine lives: `other`, made after its
    /// silence began, answers without a pause for `after`, and this one
    /// answers nothing. After a break of the network a connection that lives
    /// needs up to as long again for its next try (TCP doubles its pauses, up
    /// to two minutes), so `other` must answer for as long as the silence was
    /// before it. A session can lose its road before the layer detects it,
    /// or still be draining buffered bytes after a resume.
    pub(super) fn is_gone(&self, other: &Held<C>, after: Duration, now: Instant) -> bool {
        if self.conn.resumes() {
            return false;
        }
        let (Some(silence), Some(well)) = (self.silence, other.answers_since()) else { return false };
        let before = other.opened.saturating_duration_since(silence.since).min(RETRY_MOST);
        !after.is_zero() && now >= well.max(silence.counted) + after.max(before).max(self.conn.patience())
    }

    /// Whether its silence is no reason to hold back another connection: it
    /// may come back by itself.
    pub(super) fn waits_for_its_road(&self) -> bool {
        self.silence.is_some() && (self.conn.resumes() || !self.conn.patience().is_zero())
    }

    /// Whether the silence is over `limit`. While its road is away the road
    /// knows the limit, but where the user `gave` one.
    pub(super) fn over_limit(&self, limit: Duration, gave: bool, now: Instant) -> bool {
        let counted = if gave { self.silence.map(|silence| silence.counted) } else { self.counts() };
        !limit.is_zero() && counted.is_some_and(|since| now.saturating_duration_since(since) >= limit)
    }

    /// From when its silence counts as the machine's own; `None` while it
    /// answers, or its road is away.
    fn counts(&self) -> Option<Instant> {
        let silence = self.silence.filter(|_| self.away.is_none())?;
        Some(self.was_away.map_or(silence.counted, |at| at.max(silence.counted)))
    }

    /// Whether no work is on it and none can come: the door is shut then.
    pub(super) fn leaves(&self, now: Instant) -> bool {
        // Give the close watcher time to collect the road's final error after
        // the SSH channels have already released their places.
        let closing = self.away.is_some() && self.work.0 > 0 && now <= self.work.1 + ENDS;
        !closing && self.conn.busy() == 0 && now.checked_sub(HANDED).is_some_and(|since| self.door.shut(since))
    }

    /// Shut the door, whatever is behind it, and end the connection.
    pub(super) fn end(self) {
        self.door.shut(Instant::now());
        self.conn.end();
    }
}
