//! What a connection measures of its path (T-661): its rate, the most bytes
//! a second of the last few seconds, and its least round trip, from its
//! window adjusts; and what each channel took, to time those adjusts.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::INTERVAL;

/// A rate is the best of the samples of the last 5 to 10 s; older, none:
/// the path may have changed, and the window starts again from the start.
const RATE_SPAN: Duration = Duration::from_secs(5);

/// The least round trip is the least of the last 10 to 20 s; with none
/// since, the last one stands, as the path's delay does not drift fast.
const RTT_SPAN: Duration = Duration::from_secs(10);

/// The longest clean round trip is the longest of the last 20 to 40 s: two
/// to four drains, each of which ends at one ([`super::DRAIN_EVERY`]).
const CLEAN_SPAN: Duration = Duration::from_secs(20);

/// Before any rate, two messages this close came in one burst.
const BURST_GAP: Duration = Duration::from_millis(1);

/// A rate that stands spans this many bytes at least (T-670). An interval of a
/// round trip carried a message and a half of 8 KiB on a slow path, so one
/// message placed wrong after a loss's hold (it was on its way during the
/// stall, and came a little over half a message's time after the burst) read
/// 151 kB/s on a path of 125, and the best of 5 s kept it. Over 64 KiB a
/// message is an eighth at most. A fast path's interval holds more, and its
/// samples are the intervals' own, as before.
pub(super) const RATE_BYTES: u64 = 64 * 1024;

/// The best sample of the last one or two spans, kept in two numbers: a
/// windowed filter that needs no list of samples.
#[derive(Debug, Clone, Copy)]
pub(super) struct Best<T> {
    span: Duration,
    /// Keep the largest (a rate) or the least (a round trip).
    largest: bool,
    /// The span that began then, and its best so far.
    current: Option<(Instant, T)>,
    /// The best of the span before it.
    previous: Option<T>,
}

impl<T: Copy + PartialOrd> Best<T> {
    pub(super) fn new(span: Duration, largest: bool) -> Self {
        Best { span, largest, current: None, previous: None }
    }

    fn better(&self, a: T, b: T) -> bool {
        if self.largest {
            a > b
        } else {
            a < b
        }
    }

    pub(super) fn add(&mut self, now: Instant, sample: T) {
        match self.current {
            Some((began, best)) if now.saturating_duration_since(began) < self.span => {
                if self.better(sample, best) {
                    self.current = Some((began, sample));
                }
            }
            Some((_, best)) => {
                self.previous = Some(best);
                self.current = Some((now, sample));
            }
            None => self.current = Some((now, sample)),
        }
    }

    /// The best of both spans, whatever their age.
    pub(super) fn best(&self) -> Option<T> {
        match (self.current.map(|(_, b)| b), self.previous) {
            (Some(a), Some(b)) => Some(if self.better(b, a) { b } else { a }),
            (a, b) => a.or(b),
        }
    }

    /// The best, when a sample came within the last two spans.
    pub(super) fn fresh(&self, now: Instant) -> Option<T> {
        let (began, _) = self.current?;
        (now.saturating_duration_since(began) < self.span * 2).then(|| self.best()).flatten()
    }
}

/// The connection's measures of its path.
#[derive(Debug)]
pub(super) struct Path {
    /// The start of the interval being counted, and its bytes.
    since: Option<Instant>,
    bytes: u64,
    /// When the last message came, and the first of the burst it came in.
    last: Option<Instant>,
    burst: Option<Instant>,
    /// The interval opened with a burst that may still come: its messages
    /// came at the start too.
    opening: bool,
    /// Bytes a second: of each interval, and of [`RATE_BYTES`] at least.
    rate: Best<u64>,
    long: Best<u64>,
    /// The rate of the last interval, where it carried bulk.
    latest: Option<u64>,
    /// The bulk intervals since the last sample of `long`: bytes and time.
    pending: (u64, Duration),
    rtt: Best<Duration>,
    /// The longest of the round trips that ended a drain (T-1118).
    clean: Best<Duration>,
    /// The channels that carried bulk in the last interval, 1 at least.
    sharing: u32,
}

impl Default for Path {
    fn default() -> Self {
        Path {
            since: None,
            bytes: 0,
            last: None,
            burst: None,
            opening: false,
            rate: Best::new(RATE_SPAN, true),
            long: Best::new(RATE_SPAN, true),
            latest: None,
            pending: (0, Duration::ZERO),
            rtt: Best::new(RTT_SPAN, false),
            clean: Best::new(CLEAN_SPAN, true),
            sharing: 1,
        }
    }
}

impl Path {
    /// The path's rate, when one was measured lately: over [`RATE_BYTES`]
    /// once that many came, else of the intervals alone, as at a
    /// download's start.
    pub(super) fn rate(&self, now: Instant) -> Option<u64> {
        self.long.fresh(now).or_else(|| self.rate.fresh(now))
    }

    /// The rate of the last interval; none where it carried no bulk.
    pub(super) fn latest(&self) -> Option<u64> {
        self.latest
    }

    /// The path's own round trip: the least, and where round trips with no
    /// queue differ much, the longest of those ([`Self::clean`]).
    pub(super) fn own_trip(&self, now: Instant) -> Option<Duration> {
        let least = self.rtt()?;
        Some(self.clean(now).filter(|clean| *clean > least + least / 2).unwrap_or(least))
    }

    /// When the message before came.
    pub(super) fn last(&self) -> Option<Instant> {
        self.last
    }

    /// The path's least round trip.
    pub(super) fn rtt(&self) -> Option<Duration> {
        self.rtt.best()
    }

    pub(super) fn round_trip(&mut self, now: Instant, rtt: Duration) {
        self.rtt.add(now, rtt);
    }

    /// The longest round trip that ended a drain lately (T-1118): a drain
    /// empties each queue in front of the timed byte, so this is the path's
    /// own round trip, with its own variation and none of a queue. On a path
    /// whose round trip varies (a jitter of seconds), the least is far under
    /// the round trip that a window sees. None when no drain ended in the
    /// last 40 s: the path may have changed.
    pub(super) fn clean(&self, now: Instant) -> Option<Duration> {
        self.clean.fresh(now)
    }

    /// A shorter round trip shows that those that ended a drain held a queue.
    pub(super) fn forget_clean(&mut self) {
        self.clean = Best::new(CLEAN_SPAN, true);
    }

    /// A round trip that ended a drain came now.
    pub(super) fn clean_trip(&mut self, now: Instant, rtt: Duration) {
        self.clean.add(now, rtt);
    }

    /// The length of an interval of the rate: a round trip, and
    /// [`INTERVAL`] at least.
    pub(super) fn interval(&self) -> Duration {
        self.rtt().map_or(INTERVAL, |rtt| rtt.max(INTERVAL))
    }

    pub(super) fn sharing(&self) -> u32 {
        self.sharing
    }

    pub(super) fn set_sharing(&mut self, channels: usize) {
        self.sharing = u32::try_from(channels).unwrap_or(u32::MAX).max(1);
    }

    /// `n` bytes came now; true when they closed an interval, whose rate is
    /// then a sample. The bytes of the message that opens an interval came
    /// at its start, so they are not counted in it.
    ///
    /// An interval ends at the end of a burst (T-673): a loss holds the bytes
    /// behind it a round trip, and they then come at once. An interval that
    /// ended at the burst's first message read the stall alone, and the next
    /// one the burst alone, over the path's rate. A burst longer than an
    /// interval ends it anyway, as on a fast path each message comes with the
    /// one before.
    pub(super) fn count(&mut self, now: Instant, n: u64) -> bool {
        let (Some(since), Some(last)) = (self.since, self.last) else {
            self.since = Some(now);
            self.last = Some(now);
            self.burst = Some(now);
            self.bytes = 0;
            self.opening = true;
            return false;
        };
        let together = now.saturating_duration_since(last) <= self.burst_gap(now, n);
        let burst = if together { self.burst.unwrap_or(last) } else { now };
        self.last = Some(now);
        self.burst = Some(burst);
        let interval = self.interval();
        if self.opening && together && now.saturating_duration_since(burst) <= self.burst_gap(now, n) {
            // A loss held the ones behind the opening message, and they came
            // with it, at the interval's start: not in its rate. A burst
            // that lasts longer is a fast path's flow, which counts.
            self.since = Some(now);
            return false;
        }
        self.opening = false;
        if !together && last.saturating_duration_since(since) >= interval {
            // The burst of the last message ended with it: so does the
            // interval, and the last message opens the next one. This one
            // came in that opening, by the rate just measured, when it came
            // sooner than the path carries a message: it was on its way
            // during the stall.
            self.sample(now, last.saturating_duration_since(since), self.bytes);
            if now.saturating_duration_since(last) <= self.burst_gap(now, n) {
                (self.since, self.bytes, self.opening) = (Some(now), 0, true);
            } else {
                (self.since, self.bytes) = (Some(last), n);
            }
            return true;
        }
        self.bytes += n;
        if now.saturating_duration_since(since) < interval || now.saturating_duration_since(burst) < interval {
            return false;
        }
        self.sample(now, now.saturating_duration_since(since), self.bytes);
        self.since = Some(now);
        self.bytes = 0;
        true
    }

    /// The longest gap between two messages of one burst: half a message's
    /// time at the best rate, where a flow's messages come a whole one
    /// apart; [`BURST_GAP`] before any rate.
    fn burst_gap(&self, now: Instant, n: u64) -> Duration {
        self.rate(now).map_or(BURST_GAP, |rate| {
            Duration::try_from_secs_f64(n as f64 / rate.max(1) as f64 / 2.0).unwrap_or(BURST_GAP)
        })
    }

    /// The rate of `bytes` over `took` is a sample, when they are bulk: an
    /// interval of a few keys' echo is the terminal's pace, not the path's,
    /// and such a rate made the bytes behind a timed one seconds long, so a
    /// round trip of 1 ms stood for the least (T-681).
    ///
    /// The bulk intervals in a row add up to a sample of `long` once they
    /// hold [`RATE_BYTES`]; an interval that is not bulk starts them again,
    /// as the time of a pause is no time of the path's.
    fn sample(&mut self, now: Instant, took: Duration, bytes: u64) {
        self.latest = (bytes >= BUSY).then(|| per_second(bytes, took));
        if bytes < BUSY {
            self.pending = (0, Duration::ZERO);
            return;
        }
        self.rate.add(now, per_second(bytes, took));
        let (sum, time) = (self.pending.0.saturating_add(bytes), self.pending.1.saturating_add(took));
        if sum < RATE_BYTES {
            self.pending = (sum, time);
            return;
        }
        self.pending = (0, Duration::ZERO);
        self.long.add(now, per_second(sum, time));
    }
}

/// `bytes` over `took`, a second's worth; `took` of 1 µs at least.
fn per_second(bytes: u64, took: Duration) -> u64 {
    u64::try_from(u128::from(bytes) * 1_000_000 / took.as_micros().max(1)).unwrap_or(u64::MAX)
}

/// The adjusts whose round trips are timed at once, at most: each adjust's
/// byte comes after the one before, so a few cover a round trip's adjusts.
const PROBES: usize = 16;

/// A round trip timed from an adjust.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Sample {
    /// When the adjust went out.
    pub(super) sent: Instant,
    /// From then to the message that carried the first byte that only it
    /// allowed.
    pub(super) took: Duration,
    /// The bytes of that message from that byte to its end: they came
    /// behind it, at the path's rate.
    pub(super) behind: u64,
}

/// A channel that took this much in an interval of the rate (100 ms at
/// least, so 80 kB/s) carries bulk: a terminal's echo and its usual output
/// take far less.
pub(super) const BUSY: u64 = 8 * 1024;

/// One channel's part: the bytes that came, the bytes that its windows
/// allowed, and the adjusts whose round trips are being timed.
#[derive(Debug)]
pub(super) struct Chan {
    received: u64,
    /// The bytes that the windows granted so far allow, counted from the
    /// channel's first: the server sends none past it.
    granted: u64,
    /// The target that russh was last given for this channel.
    pub(super) target: u32,
    /// Each adjust's time, and the first byte that only it allowed, in the
    /// order of the bytes: that byte comes a round trip after it, or later
    /// when the server had window left or a queue held it.
    probes: VecDeque<(Instant, u64)>,
    /// The bytes since the last interval of the rate ended.
    fresh: u64,
    /// The last interval brought it [`BUSY`] bytes at least.
    pub(super) busy: bool,
}

impl Chan {
    /// A channel whose window starts at `initial`.
    pub(super) fn new(initial: u32) -> Self {
        Chan {
            received: 0,
            granted: u64::from(initial),
            target: initial,
            probes: VecDeque::new(),
            fresh: 0,
            busy: false,
        }
    }

    /// The bytes that the windows allow and that have not come: in flight,
    /// or not yet sent.
    pub(super) fn outstanding(&self) -> u64 {
        self.granted.saturating_sub(self.received)
    }

    /// It carries bulk, or began to in this interval.
    pub(super) fn carries(&self) -> bool {
        self.busy || self.fresh >= BUSY
    }

    /// An interval of the rate ended: whether this channel carried bulk in
    /// it, and a new count.
    pub(super) fn close_interval(&mut self) -> bool {
        self.busy = self.fresh >= BUSY;
        self.fresh = 0;
        self.busy
    }

    /// An adjust went out now that allows `more` bytes past those that the
    /// windows so far allow: the first byte that only it allows is the next.
    /// It is told after the bytes that made room for it.
    pub(super) fn grants(&mut self, more: u64, now: Instant) {
        let allowed = self.granted;
        self.granted = allowed.max(self.received) + more;
        // A server that sent more than it may times nothing.
        if allowed < self.received {
            return;
        }
        // Small steps ([`super::even`]) are not each timed: the ones that
        // are must stay until their byte comes.
        let near =
            self.probes.back().is_some_and(|(_, last)| allowed.saturating_sub(*last) < u64::from(self.target) / 12);
        if near {
            return;
        }
        if self.probes.len() == PROBES {
            self.probes.pop_front();
        }
        self.probes.push_back((now, allowed));
    }

    /// `n` bytes came now: a round trip, when they carry the first byte
    /// that an adjust alone allowed (byte numbers from 0).
    pub(super) fn received(&mut self, n: u64, now: Instant) -> Option<Sample> {
        self.received += n;
        self.fresh += n;
        let mut rtt = None;
        while let Some(&(sent, first)) = self.probes.front() {
            if first >= self.received {
                break;
            }
            self.probes.pop_front();
            rtt = Some(Sample { sent, took: now.saturating_duration_since(sent), behind: self.received - first });
        }
        rtt
    }
}

#[cfg(test)]
#[path = "path_tests.rs"]
mod tests;
