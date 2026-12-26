//! The window of a connection that others share: a mux carries a copy and
//! commands beside it, and each byte that the copy has queued on the way is
//! one that a command's answer waits behind. No key tells podssh that
//! somebody waits, so the copy never keeps more in flight than the path
//! holds: its rate times its own round trip, for all channels together.
//!
//! As BBR does it for a sender: the window doubles each round trip until the
//! rate stops to grow and a queue shows ([`Even::round`]), then stays at what
//! the path holds, and one round in [`CYCLE`] asks for a little more, so that
//! a path that became faster is seen. The rate is the best of the last
//! rounds and not of seconds, so a path that became slower is seen too.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// While the window grows: twice what the path was seen to carry.
const GROW: f64 = 2.0;
/// The rounds from one question for more to the next.
const CYCLE: u32 = 8;
/// The rounds from the end of the growth to the first such question.
const SOON: u32 = 3;
/// So many round trips of a round say whether a queue stands.
const ENOUGH: u8 = 5;
/// A rate under this part of the known one is no measure of the path.
const LITTLE: u64 = 4;
/// With no bulk for so long a copy ended.
const PAUSE: Duration = Duration::from_millis(500);
/// How long the rate of the last copy stands for the next one.
const KNOWN: Duration = Duration::from_secs(600);
/// What that round asks for: its queue is a twelfth of a round trip.
const MORE: f64 = 1.08;
/// And what the first one after the growth asks for, which may have ended early.
const FIRST_MORE: f64 = 1.25;
/// The rates that count: a cycle, and the rounds in which its answer comes.
const KEEP: usize = CYCLE as usize + 2;
/// Beyond the round trip: the least that keeps a path full whose ends run on
/// a busy machine, and the part of a long round trip.
const LEAST_MARGIN: Duration = Duration::from_millis(5);
const PART: u32 = 100;
/// A round trip longer than the path's own by a quarter and this has a queue.
const QUEUED: Duration = Duration::from_millis(10);
/// What a drain holds of the path's bytes: half after the window grew, as the
/// round trip was measured in a queue then, and later so much that the small
/// queue of [`MORE`] goes and the path carries on.
const FIRST_DRAIN: f64 = 0.5;
const DRAIN: f64 = 0.75;
/// The round trips over which the window comes back from a drain.
const BACK: f64 = 2.0;
/// A window goes out again once this part of it was used, so that what is in
/// flight stays near the window ([`low`]).
const STEP: u32 = 32;

/// Where the connection's window stands.
#[derive(Debug)]
pub(super) struct Even {
    growing: bool,
    /// Rounds without a faster rate, while it grows.
    flat: u8,
    /// Rounds since it stopped to grow.
    round: u32,
    /// The best rate when more was asked for.
    asked_at: u64,
    rates: VecDeque<u64>,
    /// The least round trip timed in this round.
    trip: Option<Duration>,
    /// A drain ended then: the window comes back over [`BACK`], as a whole
    /// one at once would be a queue of its own.
    back: Option<Instant>,
    /// What the drains hold.
    holds: f64,
    /// The largest message that came: one counts, and gives its window back,
    /// only when the whole of it is here.
    message: usize,
    /// The round trips timed in this round.
    trips: u8,
    /// When the last round of bulk ended.
    last: Option<Instant>,
    /// Where the window comes back from: a drain, or the start of a copy.
    from: f64,
}

impl Default for Even {
    fn default() -> Self {
        Even {
            growing: true,
            flat: 0,
            round: 0,
            asked_at: 0,
            rates: VecDeque::new(),
            trip: None,
            back: None,
            holds: FIRST_DRAIN,
            message: 0,
            trips: 0,
            last: None,
            from: 1.0,
        }
    }
}

impl Even {
    fn best(&self) -> u64 {
        self.rates.iter().copied().max().unwrap_or(0)
    }

    /// A message of `n` bytes came.
    pub(super) fn message(&mut self, n: usize) {
        self.message = self.message.max(n);
    }

    /// A round trip was timed.
    pub(super) fn trip(&mut self, took: Duration) {
        self.trip = Some(self.trip.map_or(took, |least| least.min(took)));
        self.trips = self.trips.saturating_add(1);
    }

    /// A copy may begin at `now` after a pause: the path is known from the last
    /// one, so the window does not grow from the start again, but comes to its
    /// size over [`BACK`]. The rate counts for [`KNOWN`].
    pub(super) fn begin(&mut self, now: Instant, base: Duration) {
        let Some(last) = self.last else { return };
        let pause = now.saturating_duration_since(last);
        if pause > KNOWN {
            *self = Even { message: self.message, ..Even::default() };
        } else if pause > (base * 3).max(PAUSE) && self.back.is_none_or(|back| back < last) {
            self.back = Some(now);
            let full = self.best() as f64 * base.as_secs_f64();
            self.from = (f64::from(crate::run::WINDOW) / full.max(1.0)).min(1.0);
        }
    }

    /// The path's rate over the last seconds is `recent`: far less than what is
    /// known here. Either it became slower, or what was sent was little.
    fn forget(&mut self, recent: u64) {
        self.rates.clear();
        self.rates.push_back(recent);
        (self.growing, self.flat, self.asked_at) = (true, 0, 0);
    }

    /// A round ended that carried bulk at `rate`, on a path of `base`. True
    /// when the window stops to grow: what it queued must go, and only then
    /// is the path's own round trip seen, which a first window may have hidden.
    #[must_use]
    pub(super) fn round(&mut self, now: Instant, rate: u64, recent: u64, base: Option<Duration>) -> bool {
        self.last = Some(now);
        let trips = std::mem::take(&mut self.trips);
        let before = self.best();
        // A listing or a log is no measure of the path.
        if rate < before / LITTLE {
            if recent < before / LITTLE {
                self.forget(recent);
            }
            self.trip = None;
            return false;
        }
        self.rates.push_back(rate);
        if self.rates.len() > KEEP {
            self.rates.pop_front();
        }
        let trip = self.trip.take();
        if self.growing {
            if rate.saturating_mul(4) >= before.saturating_mul(5) {
                self.flat = 0;
                return false;
            }
            // A full path still carries what it did: a round far under that says
            // that this side or the server was busy.
            if rate.saturating_mul(4) < before.saturating_mul(3) {
                return false;
            }
            self.flat += 1;
            let queued = trip.zip(base).is_some_and(|(trip, base)| trip > base + base / 4 + QUEUED);
            if queued && trips >= ENOUGH || self.flat >= 3 {
                // A loss can look like a full path: more is asked for soon.
                (self.growing, self.round) = (false, CYCLE - SOON);
            }
            return !self.growing;
        }
        self.round += 1;
        match self.round % CYCLE {
            0 => self.asked_at = self.best(),
            // The answer: more came than the path carried before.
            1 | 2 if self.asked_at > 0 && rate.saturating_mul(20) > self.asked_at.saturating_mul(21) => {
                (self.growing, self.flat, self.asked_at) = (true, 0, 0);
            }
            _ => {}
        }
        false
    }

    /// A drain ended at `now`.
    pub(super) fn drained(&mut self, now: Instant) {
        self.back = Some(now);
        self.from = self.holds;
        self.holds = if self.growing { FIRST_DRAIN } else { DRAIN };
    }

    /// The bytes that the whole connection may have in flight at `now`, on a
    /// path whose own round trip is `base`; none before a rate.
    pub(super) fn window(&self, now: Instant, base: Duration, draining: bool) -> Option<f64> {
        let rate = self.best();
        if rate == 0 {
            return None;
        }
        if draining {
            // With no margin: each trip that is shorter than the last makes it less.
            return Some(rate as f64 * base.as_secs_f64() * self.holds);
        }
        // Half a step more, so that the window is the path's on average.
        let full = rate as f64 * (base + LEAST_MARGIN.max(base / PART)).as_secs_f64() * (1.0 + 0.5 / f64::from(STEP));
        let full = full + self.message as f64;
        let gain = match self.growing {
            true => GROW,
            false if self.round == CYCLE => FIRST_MORE,
            false if self.round.is_multiple_of(CYCLE) => MORE,
            false => 1.0,
        };
        let since = self.back.map_or(Duration::MAX, |back| now.saturating_duration_since(back));
        let part = (since.as_secs_f64() / (base.as_secs_f64() * BACK).max(0.001)).min(1.0);
        Some(full * gain * (self.from + (1.0 - self.from) * part))
    }
}

/// The room left under which a window goes back to `target`.
pub(super) fn low(target: u32) -> u32 {
    target - (target / STEP).max(2 * super::PACKET).min(target / 2)
}

#[cfg(test)]
#[path = "even_tests.rs"]
mod tests;
