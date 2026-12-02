//! The window of a channel of `podssh serve` that grows with the path: a
//! session channel's (T-1083), a forward's and the gateway's (T-1102). A
//! client that sends faster than one window a round trip gets a larger
//! one, up to [`CAP`], and the growth of every channel of the process
//! together is [`TOTAL_GROWTH`] at most. Each channel's bytes wait for its
//! reader in a queue of serve's own that holds [`CAP`], never in russh's
//! queue of 100 messages, so that russh's loop never waits on one channel
//! (T-118).
//!
//! The window opens as the reader takes the bytes (T-118,
//! `Handler::window_on_read`), so a grant adds what the reader took and,
//! where the path asks for more, the growth too: russh's grant only adds,
//! and no patch is needed. A window never shrinks; a grant is never taken
//! back.
//!
//! **What serve measures.** The round trip is the time from a grant to the
//! first byte past the limit before it: the client cannot send that byte
//! before the grant reached it, so each sample is the round trip or longer,
//! and the least of them is kept for the channel's life (a path whose round
//! trip grows later keeps the smaller window: the safe side). The rate is
//! the bytes that the reader took over an interval of [`INTERVAL`], or of
//! the round trip where it is longer: not the bytes that came, as a client
//! sends a whole window at once, and that burst is no rate of the path or
//! of the reader. A reader slower than the client holds the grants back, so
//! its rate is what is measured, and the window does not grow past what
//! that reader takes in a round trip.
//!
//! **The bound.** The bytes that wait in serve for one channel are at most
//! its window: [`START`] (512 KiB), or up to [`CAP`] (16 MiB) once grown.
//! The growth of all channels together is at most [`TOTAL_GROWTH`] (64 MiB),
//! taken from [`GROWTH`] and given back when the channel ends: a channel
//! that finds none left keeps the window that it has. So a connection holds
//! at most the start of each of its channels (64 sessions and 256 forwards,
//! 160 MiB, and the channels of its `-R`) and the growth that they took;
//! the process, the start of each channel and 64 MiB.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The window that each channel opens with: russh advertises it
/// (`server::config`).
pub const START: u32 = crate::run::WINDOW;

/// The most window of one channel: the cap of podssh's own client on a road
/// with nothing between the ends (T-662), for a path of 100 ms at about
/// 1 Gbit/s.
pub const CAP: u32 = crate::pace::road::DIRECT_CAP;

/// The growth past [`START`] of every channel of the process together: four
/// channels at [`CAP`], or more channels at less.
pub const TOTAL_GROWTH: u64 = 64 << 20;

/// The rate is counted over this long at least, and over a round trip where
/// that is longer, so that a window's burst is not read as the path's rate.
pub const INTERVAL: Duration = Duration::from_millis(100);

/// A sample longer than this timed a pause of the client, not its path.
pub const RTT_MAX: Duration = Duration::from_secs(2);

/// The window is the bytes of this many round trips at the rate, as the
/// window of podssh's own client is (`pace::road`): room for the rate to
/// grow while a grant is on its way.
const ROUND_TRIPS: f64 = 2.0;

/// The growth that every channel of the process shares.
pub static GROWTH: Budget = Budget::new(TOTAL_GROWTH);

/// The window that a path of `rate` bytes a second and a round trip of
/// `rtt` asks for: twice its bytes of a round trip, at least [`START`] and at
/// most `cap` (never under [`START`]).
pub fn target(rate: u64, rtt: Duration, cap: u32) -> u32 {
    let cap = cap.max(START);
    let bytes = rate as f64 * rtt.as_secs_f64() * ROUND_TRIPS;
    if bytes.is_nan() || bytes <= f64::from(START) {
        START
    } else if bytes >= f64::from(cap) {
        cap
    } else {
        bytes as u32
    }
}

/// A store of bytes of growth that channels take and give back.
#[derive(Debug)]
pub struct Budget {
    used: AtomicU64,
    total: u64,
}

impl Budget {
    pub const fn new(total: u64) -> Budget {
        Budget { used: AtomicU64::new(0), total }
    }

    /// Up to `want` bytes, as many as are left.
    pub fn take(&self, want: u64) -> u64 {
        let mut used = self.used.load(Ordering::Acquire);
        loop {
            let n = want.min(self.total.saturating_sub(used));
            if n == 0 {
                return 0;
            }
            match self.used.compare_exchange_weak(used, used + n, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return n,
                Err(now) => used = now,
            }
        }
    }

    /// Give `n` bytes back.
    pub fn give(&self, n: u64) {
        let _ = self.used.try_update(Ordering::AcqRel, Ordering::Acquire, |used| Some(used.saturating_sub(n)));
    }

    /// The bytes taken now.
    pub fn used(&self) -> u64 {
        self.used.load(Ordering::Acquire)
    }
}

/// What one channel measured, and its window.
#[derive(Debug)]
pub struct Meter {
    budget: &'static Budget,
    cap: u32,
    /// The window now: the start, and what it grew.
    window: u32,
    /// The growth taken from the budget, given back at the drop.
    grown: u64,
    /// The client's limit: the start window and each grant since.
    granted: u64,
    /// The bytes that came.
    arrived: u64,
    /// The time of a grant, and the limit before it, until the first byte
    /// past that limit comes.
    pending: Option<(Instant, u64)>,
    /// The least round trip sampled.
    rtt: Option<Duration>,
    /// The start of the rate's interval, and the bytes taken in it so far.
    span: Option<(Instant, u64)>,
    /// The rate at which the reader took the bytes, over the last whole
    /// interval, bytes a second.
    rate: Option<u64>,
    /// An interval ended since the window last grew: the rate saw that
    /// window.
    fresh: bool,
}

impl Meter {
    /// A channel that opened with `start`, whose window may grow to `cap`
    /// with what `budget` has left.
    pub fn new(start: u32, cap: u32, budget: &'static Budget) -> Meter {
        Meter {
            budget,
            cap: cap.max(start),
            window: start,
            grown: 0,
            granted: u64::from(start),
            arrived: 0,
            pending: None,
            rtt: None,
            span: None,
            rate: None,
            fresh: false,
        }
    }

    /// The window now.
    pub fn window(&self) -> u32 {
        self.window
    }

    /// The least round trip sampled.
    pub fn rtt(&self) -> Option<Duration> {
        self.rtt
    }

    /// The rate at which the reader took the bytes, over the last whole
    /// interval.
    pub fn rate(&self) -> Option<u64> {
        self.rate
    }

    /// `bytes` of the client's data came at `now`.
    pub fn arrived(&mut self, bytes: usize, now: Instant) {
        let bytes = bytes as u64;
        self.arrived = self.arrived.saturating_add(bytes);
        if let Some((at, limit)) = self.pending {
            if self.arrived > limit {
                self.pending = None;
                let took = now.saturating_duration_since(at);
                if took <= RTT_MAX {
                    let took = took.max(Duration::from_millis(1));
                    self.rtt = Some(self.rtt.map_or(took, |least| least.min(took)));
                }
            }
        }
    }

    /// The reader took `bytes` at `now`: the bytes to grant, with the
    /// growth that the path asks for.
    pub fn granting(&mut self, bytes: u64, now: Instant) -> u64 {
        self.count_taken(bytes, now);
        let total = bytes.saturating_add(self.grow());
        if total > 0 && self.pending.is_none() {
            self.pending = Some((now, self.granted));
        }
        self.granted = self.granted.saturating_add(total);
        total
    }

    /// Count `bytes` that the reader took at `now` into the rate.
    fn count_taken(&mut self, bytes: u64, now: Instant) {
        let least = self.rtt.map_or(INTERVAL, |rtt| rtt.max(INTERVAL));
        self.span = match self.span {
            // The first bytes start the clock: they were taken over a time
            // that nobody saw.
            None => Some((now, 0)),
            Some((began, sum)) => {
                let sum = sum.saturating_add(bytes);
                let took = now.saturating_duration_since(began);
                if took >= least {
                    self.rate = Some((sum as f64 / took.as_secs_f64()) as u64);
                    self.fresh = true;
                    Some((now, 0))
                } else {
                    Some((began, sum))
                }
            }
        };
    }

    /// The growth now: toward [`target`], at most double the window, and at
    /// most once for each interval of the rate, so that one sample cannot
    /// take the window to the cap.
    fn grow(&mut self) -> u64 {
        let (Some(rate), Some(rtt)) = (self.rate, self.rtt) else { return 0 };
        if !self.fresh {
            return 0;
        }
        let want = target(rate, rtt, self.cap).min(self.window.saturating_mul(2));
        if want <= self.window {
            return 0;
        }
        let extra = self.budget.take(u64::from(want - self.window));
        // `extra` is at most `want - window`, a u32.
        self.window += extra as u32;
        self.grown += extra;
        self.fresh = false;
        extra
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.budget.give(self.grown);
    }
}

#[cfg(test)]
#[path = "window_tests.rs"]
mod tests;
