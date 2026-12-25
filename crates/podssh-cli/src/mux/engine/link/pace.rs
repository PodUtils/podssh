//! When the next dial is due, and over which way.

use std::time::Duration;

use tokio::time::Instant;

/// A connection that answered this long after its login ends the trouble
/// before it, and so does one that carried work. One that fell sooner with
/// none counts as a failed try, so that a server that ends each login is not
/// dialed without a pause: this is the longest
/// of the quick pauses, so such a server meets no more dials than one that
/// takes none.
pub(super) const STEADY: Duration = Duration::from_secs(2);
/// A way that refused is not tried again before this time.
pub(super) const REFUSED: Duration = Duration::from_secs(300);
/// After this many failures of a way the next one is tried.
const TURN: u32 = 3;
/// On a fallback, the first way is tried again after this time ...
const BACK_FIRST: Duration = Duration::from_secs(120);
/// ... which doubles with each failure up to this.
const BACK_MOST: Duration = Duration::from_secs(1800);

/// The pause after failure `fails` (from 1) of a trouble that lasts for
/// `lasts`: quick at first, as the machine can be back at any moment.
pub(super) fn pause(fails: u32, lasts: Duration) -> Duration {
    if lasts > Duration::from_secs(300) {
        Duration::from_secs(15)
    } else if lasts > Duration::from_secs(60) {
        Duration::from_secs(5)
    } else {
        Duration::from_millis(500) * fails.min(4)
    }
}

/// A fifth of a wait at most, added so that the machines of a home do not
/// dial in step (splitmix64: no cryptography, only a spread).
pub(super) struct Jitter(pub(super) u64);

impl Jitter {
    pub(super) fn on(&mut self, wait: Duration) -> Duration {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        wait + wait.mul_f64((z % 1024) as f64 / 1024.0 / 5.0)
    }
}

/// The times of the next tries.
pub(super) struct Pace {
    /// Failures since the last steady connection.
    fails: u32,
    /// Since when no connection was steady.
    trouble: Option<Instant>,
    /// The next try of a connection for new work.
    next: Instant,
    jitter: Jitter,
    ways: Vec<Way>,
    /// The way of the next try.
    way: usize,
    /// The next try of the first way while a fallback serves.
    back: Option<Instant>,
    back_wait: Duration,
}

#[derive(Default, Clone)]
struct Way {
    fails: u32,
    refused_until: Option<Instant>,
}

impl Pace {
    pub(super) fn new(ways: usize, seed: u64, now: Instant) -> Pace {
        Pace {
            fails: 0,
            trouble: None,
            next: now,
            jitter: Jitter(seed),
            ways: vec![Way::default(); ways.max(1)],
            way: 0,
            back: None,
            back_wait: BACK_FIRST,
        }
    }

    pub(super) fn next(&self) -> Instant {
        self.next
    }

    pub(super) fn way(&self) -> usize {
        self.way
    }

    /// The next try of the first way, while a fallback serves.
    pub(super) fn back(&self) -> Option<Instant> {
        self.back
    }

    /// Try now, a way that refused too.
    pub(super) fn now(&mut self, now: Instant) {
        self.next = now;
        for way in &mut self.ways {
            way.refused_until = None;
        }
        if let Some(back) = &mut self.back {
            *back = now;
        }
    }

    /// The network came back or changed: no reason to wait, but a refusal
    /// stays one.
    pub(super) fn hurry(&mut self, now: Instant) {
        if !self.refused(now) {
            self.next = now;
        }
    }

    /// Whether each way refused, and none may be tried yet.
    pub(super) fn refused(&self, now: Instant) -> bool {
        self.ways.iter().all(|w| w.refused_until.is_some_and(|at| at > now))
    }

    /// A connection was lost, or gave no answer: at once, or after a pause
    /// when one before it was not steady either.
    pub(super) fn trouble(&mut self, steady: bool, now: Instant) {
        if steady || self.trouble.is_none() {
            self.next = now;
            self.trouble.get_or_insert(now);
        } else {
            self.failed(now);
        }
    }

    /// No try before `at`, where one is planned sooner.
    pub(super) fn not_before(&mut self, at: Instant) {
        self.next = self.next.max(at);
    }

    fn failed(&mut self, now: Instant) {
        self.fails += 1;
        let lasts = now - *self.trouble.get_or_insert(now);
        self.next = now + self.jitter.on(pause(self.fails, lasts));
    }

    /// The dial for new work failed over the present way.
    pub(super) fn dial_failed(&mut self, refused: bool, now: Instant) {
        self.failed(now);
        let until = refused.then(|| now + self.jitter.on(REFUSED));
        let way = &mut self.ways[self.way];
        way.fails += 1;
        way.refused_until = until;
        if refused || way.fails >= TURN {
            way.fails = 0;
            self.turn(now);
        }
        if self.refused(now) {
            let first = self.ways.iter().enumerate().filter_map(|(i, w)| Some((w.refused_until?, i))).min();
            if let Some((at, way)) = first {
                (self.next, self.way) = (at, way);
            }
        }
    }

    /// The next way that has not refused; the present one when each has.
    fn turn(&mut self, now: Instant) {
        let count = self.ways.len();
        let open = |i: &usize| self.ways[*i].refused_until.is_none_or(|at| at <= now);
        if let Some(way) = (1..=count).map(|n| (self.way + n) % count).find(open) {
            self.way = way;
        }
    }

    /// A dial over `way` came up.
    pub(super) fn connected(&mut self, way: usize, now: Instant) {
        self.way = way;
        self.ways[way] = Way::default();
        if way == 0 {
            self.back = None;
        } else if self.back.is_none() {
            self.back = Some(now + self.back_wait);
        }
    }

    /// The first way failed again while a fallback serves.
    pub(super) fn back_failed(&mut self, now: Instant) {
        self.back_wait = (self.back_wait * 2).min(BACK_MOST);
        self.back = Some(now + self.jitter.on(self.back_wait));
    }

    /// The connection for new work answers, a while after its login.
    pub(super) fn steady(&mut self, way: usize) {
        self.fails = 0;
        self.trouble = None;
        if way == 0 {
            self.back_wait = BACK_FIRST;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_is_quick_for_a_minute_then_five_seconds_then_fifteen() {
        for (fails, lasts, ms) in [
            (1, 0, 500),
            (2, 1, 1000),
            (3, 2, 1500),
            (4, 4, 2000),
            (30, 60, 2000),
            (30, 61, 5000),
            (90, 300, 5000),
            (90, 301, 15000),
            (9000, 90_000, 15000),
        ] {
            assert_eq!(pause(fails, Duration::from_secs(lasts)), Duration::from_millis(ms), "{fails} after {lasts} s");
        }
    }

    #[test]
    fn forty_machines_do_not_dial_in_step() {
        let wait = Duration::from_secs(5);
        let mut waits: Vec<Duration> = (0..40).map(|seed| Jitter(seed).on(wait)).collect();
        waits.sort();
        assert!(waits.iter().all(|w| (wait..=wait.mul_f64(1.2)).contains(w)));
        waits.dedup_by_key(|w| w.as_millis() / 10);
        assert!(waits.len() > 20, "{} moments for 40 machines", waits.len());
    }
}
