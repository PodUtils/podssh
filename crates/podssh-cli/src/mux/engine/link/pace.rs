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
/// The longest pause; with its jitter it is a minute.
pub(super) const LONGEST: Duration = Duration::from_secs(50);
/// A way that refused is tried again after this time: somebody may have
/// signed in again.
pub(super) const REFUSED: Duration = LONGEST;
/// The minutes after each login in a row that the SSH server refused, the
/// last for each later one: a server can ban the address that comes too often
/// (fail2ban counts 5 in 10 minutes as a rule). A command is no reason to ask
/// sooner; a start, other settings and another key file are.
const LOGINS: [u64; 5] = [1, 2, 4, 8, 15];
/// Somebody who wants a connection waits for no planned time, but the last
/// dial ended this long ago.
pub(super) const AGAIN: Duration = Duration::from_secs(5);
/// After this many failures of a way the next one is tried.
const TURN: u32 = 3;
/// On a fallback, the first way is tried again after this time ...
const BACK_FIRST: Duration = Duration::from_secs(120);
/// ... which doubles with each failure up to this.
const BACK_MOST: Duration = Duration::from_secs(1800);

/// The pause after failure `fails` (from 1) of a trouble that lasts for
/// `lasts`: quick at first, as the machine can be back at any moment, then a
/// tenth of the time that it is away.
pub(super) fn pause(fails: u32, lasts: Duration) -> Duration {
    (Duration::from_millis(500) * fails.min(4)).max(lasts / 10).min(LONGEST)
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

/// How a dial failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    /// It can work later.
    Failed,
    /// Somebody must do something first: the program of the way said so, or
    /// the host key is another.
    Refused,
    /// The SSH server did not take the login.
    Login,
}

/// The times of the next tries.
pub(super) struct Pace {
    /// Failures since the last steady connection.
    fails: u32,
    /// Since when no connection was steady.
    trouble: Option<Instant>,
    /// The next try of a connection for new work.
    next: Instant,
    /// When the last dial ended.
    ended: Option<Instant>,
    /// No try before this, whoever wants one.
    floor: Instant,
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
    /// Logins refused in a row.
    logins: usize,
}

impl Pace {
    pub(super) fn new(ways: usize, seed: u64, now: Instant) -> Pace {
        Pace {
            fails: 0,
            trouble: None,
            next: now,
            ended: None,
            floor: now,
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
            (way.refused_until, way.logins) = (None, 0);
        }
        if let Some(back) = &mut self.back {
            *back = now;
        }
    }

    /// Somebody wants a connection: at once where the last dial is over
    /// [`AGAIN`] ago, else then. A machine that refused is asked again so
    /// soon only for one who is `sure`, as `start` is, and one that refused
    /// the login for nobody else at all.
    pub(super) fn wanted(&mut self, sure: bool, now: Instant) {
        let at = self.ended.map_or(now, |ended| ended + AGAIN).max(self.floor).max(now);
        if !self.refused(now) {
            self.next = self.next.min(at);
        } else if sure || at <= now && self.ways.iter().any(|way| way.logins == 0) {
            let asked = |way: &&mut Way| sure || way.logins == 0;
            self.ways.iter_mut().filter(asked).for_each(|way| way.refused_until = None);
            self.next = at;
            if self.ways[self.way].refused_until.is_some() {
                self.turn(now);
            }
        }
    }

    /// Whether the way of the next try waits as its login was refused.
    pub(super) fn login_refused(&self) -> bool {
        self.ways.iter().any(|way| way.logins > 0 && way.refused_until.is_some())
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
    /// when one before it was not steady either. A refusal stays one: an
    /// answer that is late again and again must not bring a login each time.
    pub(super) fn trouble(&mut self, steady: bool, now: Instant) {
        if self.refused(now) {
            self.trouble.get_or_insert(now);
        } else if steady || self.trouble.is_none() {
            self.next = now;
            self.trouble.get_or_insert(now);
        } else {
            self.failed(now);
        }
    }

    /// No try before `at`, where one is planned sooner.
    pub(super) fn not_before(&mut self, at: Instant) {
        self.next = self.next.max(at);
        self.floor = at;
    }

    fn failed(&mut self, now: Instant) {
        self.fails += 1;
        let lasts = now - *self.trouble.get_or_insert(now);
        self.next = now + self.jitter.on(pause(self.fails, lasts));
    }

    /// The dial for new work failed over the present way.
    /// `silent`: nobody answered on it, and each such try takes long, so the
    /// next way is for the next one.
    pub(super) fn dial_failed(&mut self, end: End, silent: bool, now: Instant) {
        self.failed(now);
        self.ended = Some(now);
        let way = &mut self.ways[self.way];
        way.fails += 1;
        let wait = match end {
            End::Failed => None,
            End::Refused => Some(REFUSED),
            End::Login => Some(Duration::from_secs(60 * LOGINS[way.logins.min(LOGINS.len() - 1)])),
        };
        way.logins = if end == End::Login { way.logins + 1 } else { 0 };
        way.refused_until = wait.map(|wait| now + self.jitter.on(wait));
        if wait.is_some() || silent || way.fails >= TURN {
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
        self.ended = Some(now);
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
    fn a_pause_is_quick_at_first_then_a_tenth_of_the_time_up_to_a_minute() {
        for (fails, lasts, ms) in [
            (1, 0, 500),
            (2, 1, 1000),
            (3, 2, 1500),
            (4, 4, 2000),
            (30, 20, 2000),
            (30, 60, 6000),
            (90, 180, 18_000),
            (90, 499, 49_900),
            (90, 501, 50_000),
            (9000, 90_000, 50_000),
        ] {
            assert_eq!(pause(fails, Duration::from_secs(lasts)), Duration::from_millis(ms), "{fails} after {lasts} s");
        }
    }

    /// The longest wait but that of a refused login is a minute with its
    /// jitter.
    #[test]
    fn no_wait_is_longer_than_a_minute() {
        let mut jitter = Jitter(7);
        assert!((0..2000).all(|_| jitter.on(LONGEST.max(REFUSED)) <= Duration::from_secs(60)));
    }

    /// When a wish is heard: the seconds since the last dial, whether that one
    /// refused, whether the one who asks is sure, and when the next dial is
    /// due, in seconds from now.
    #[test]
    fn a_wish_dials_at_once_but_not_twice_within_five_seconds() {
        for (since, end, sure, due) in [
            (6, End::Failed, false, Some(0)),
            (6, End::Refused, false, Some(0)),
            (6, End::Refused, true, Some(0)),
            (2, End::Failed, false, Some(3)),
            (2, End::Refused, true, Some(3)),
            (2, End::Refused, false, None),
            (6, End::Login, true, Some(0)),
            (2, End::Login, true, Some(3)),
            (6, End::Login, false, None),
            (50, End::Login, false, None),
        ] {
            let start = Instant::now();
            let mut pace = Pace::new(1, 1, start);
            // A trouble of an hour, so that the pause is long.
            pace.dial_failed(End::Failed, false, start);
            let last = start + Duration::from_secs(3600);
            pace.dial_failed(end, false, last);
            let now = last + Duration::from_secs(since);
            pace.wanted(sure, now);
            assert_eq!(pace.refused(now), due.is_none(), "{since} s, {end:?}, sure {sure}");
            let wait = (pace.next() - now).as_secs();
            let late = if since == 50 { 9 } else { 40 };
            assert!(due.map_or(wait >= late, |due| wait == due), "{since} s, {end:?}, sure {sure}: {wait}");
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
