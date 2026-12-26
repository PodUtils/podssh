//! Flow control that keeps a key's echo near the idle echo while bulk data
//! flows (T-661), from the client's side of plain SSH, so that it holds
//! against any sshd, on every road, with nothing at the far end.
//!
//! The window that podssh grants each channel is the server's bound of
//! what it has in flight to podssh, and so of what waits in front of a key's
//! echo in each queue between (a relay holds what a window lets through:
//! T-062). While a key was typed in the last [`keys::TYPING`], a channel's
//! window is held to the path's rate times its least round trip plus
//! [`target::TYPING_MARGIN`]; idle, plus [`target::IDLE_MARGIN`]; a third
//! more, as it is topped up once a quarter is used (T-670); at most the
//! road's cap ([`road`], T-662), which the channels that carry bulk share.
//! The rate and the round trip are the connection's own,
//! end to end: the bytes that came, and the time from a window adjust to
//! the first byte that needed it. `TCP_INFO` would see one leg only, the
//! proxy's, and russh consumes the replies of its keepalives, which it
//! sends only when nothing comes, so neither serves here.
//!
//! A queue that never empties hides the path's own round trip: each sample
//! then holds the queue too, and the window would grow with it. So the
//! windows drain for a moment when the user starts to type, and each
//! [`DRAIN_EVERY`] of bulk ([`Drain`]), as BBR probes its least round trip.
//!
//! russh asks the handler for each channel's target at each data message
//! (`window_target`, vendor/patches/russh/); a window already granted is
//! never taken back, so a smaller target withholds the next adjusts. It asks
//! too for the room left under which it tops a window up ([`target::low`],
//! `window_low`, T-670), and each channel takes messages of [`PACKET`] at
//! most. podssh's own senders hold their writes while a key waits for its
//! echo ([`keys::turn`]), and the direct road's socket keeps 16 KiB unsent at
//! most where the kernel takes it ([`lowat`]).

use std::collections::HashMap;
use std::time::{Duration, Instant};

mod even;
pub mod keys;
/// `TCP_NOTSENT_LOWAT`, in podssh-ws, which sets it on each socket that it
/// dials (T-661).
pub use podssh_ws::lowat;
pub mod packet;
mod path;
pub mod road;
pub mod target;

pub use keys::{echo, key, keys, turn, Keys, Turn};
pub use packet::Load;
pub use road::Road;

use path::{Chan, Path};

/// The bytes a second of a rate sample are counted over this long at least,
/// and over a round trip where that is longer, so that a window's burst is
/// not read as the path's rate.
pub const INTERVAL: Duration = Duration::from_millis(100);

/// A drain each this long while bulk flows: the least round trip is the
/// least of the last 10 to 20 s.
pub const DRAIN_EVERY: Duration = Duration::from_secs(10);

/// A drain lasts this long at most, whatever was in flight. It ends at its
/// first clean round trip: a path whose drain is long (its queue holds
/// seconds) is a slow one, which [`target::FLOOR`] keeps full, so a drain
/// costs a fast path little and a slow one nothing.
pub const DRAIN_MAX: Duration = Duration::from_secs(10);

/// The largest data message that a server sends on a channel of podssh's,
/// asked at each channel's open (T-670; OpenSSH's client asks for 32 KiB).
/// podssh counts a message once the whole of it came, and a server sends a
/// grant smaller than a message as one, so a window of a message or two
/// moves one message at a time, each a round trip and its own time on the
/// path: while a key waits, a slow path's window, its round trip and one
/// message, is 22 KB at 1 Mbit/s and 100 ms, under one message of 32 KiB.
/// 4 KiB, not 8: that message, and the third more of the top-up, wait in
/// front of a key, so at 8 KiB a key on that path waited 2.2 idle echoes
/// (T-670, 2026-12-03). A message costs about 40 bytes of its own, 1% of 4 KiB.
pub const PACKET: u32 = 4 * 1024;

/// The window flow of one connection, in its handler: what it measured of
/// its path, and each channel's part, by the channel's number.
#[derive(Debug)]
pub struct Pace {
    /// A hop's channel carries the next connection, whose own windows bound
    /// what is in flight in it: its window is the road's cap.
    carrier: bool,
    /// The most that a channel's window may be on this road.
    cap: u32,
    keys: &'static Keys,
    path: Path,
    chans: HashMap<u32, Chan>,
    drain: Drain,
    /// The channels that carried bulk in the last interval of the rate.
    pressing: usize,
    /// A key was typed lately, at the last target asked.
    was_typing: bool,
    /// Others share the connection, so bulk never queues ([`even`]).
    even: Option<even::Even>,
    /// The message size of the channels that open next.
    size: packet::Size,
}

/// When the windows drain: each channel held to [`target::FLOOR`] until
/// what was in flight came and one round trip more, so that a window
/// adjust's next byte crosses an empty queue and times the path alone. An
/// adjust while a window is held is one with less than a held window left,
/// so its round trip is the first clean one, and ends the drain, once the
/// other channels that carry bulk have no more in flight either.
#[derive(Debug, Default, Clone, Copy)]
struct Drain {
    began: Option<Instant>,
    until: Option<Instant>,
    next: Option<Instant>,
}

impl Default for Pace {
    fn default() -> Self {
        Pace::new(false, crate::run::WINDOW)
    }
}

impl Pace {
    /// The pace of a connection to the destination, or of a `-J` hop's
    /// (`carrier`), whose channels' windows are at most `cap`.
    pub fn new(carrier: bool, cap: u32) -> Self {
        Pace {
            carrier,
            cap,
            keys: keys(),
            path: Path::default(),
            chans: HashMap::new(),
            drain: Drain::default(),
            pressing: 0,
            was_typing: false,
            even: None,
            size: packet::Size::new(Load::Keys),
        }
    }

    /// The same for a connection that carries `load`, whose channels open with
    /// `size`. Where others share it, the answer of a command waits behind no
    /// queue of a copy.
    pub fn carrying(mut self, load: Load, size: packet::Size) -> Self {
        self.even = (load == Load::Shared && !self.carrier).then(even::Even::default);
        self.size = size;
        self
    }

    /// The same, with the keys of `keys` in place of the process's: a test's.
    pub fn with_keys(self, keys: &'static Keys) -> Self {
        Pace { keys, ..self }
    }

    /// The target of channel `channel`'s window now: russh asks at each of
    /// its data messages, before it decides whether to adjust the window.
    pub fn target(&mut self, channel: u32, now: Instant) -> u32 {
        let typing = !self.carrier && self.keys.typing(now);
        // The first key after a pause, while bulk flows: the queue in front
        // of it drains, and the round trip is timed afresh.
        if typing && !self.was_typing && self.pressing > 0 {
            self.start_drain(now);
        }
        self.was_typing = typing;
        if let Some(target) = self.even_target(channel, typing, now) {
            self.chan(channel).target = target;
            return target;
        }
        let inputs = target::Inputs {
            typing,
            draining: self.drain.until.is_some_and(|until| now < until),
            carrier: self.carrier,
            rate: self.path.rate(now),
            rtt: self.path.rtt(),
            clean: self.path.clean(now),
            sharing: self.path.sharing(),
            cap: self.cap,
        };
        let target = target::of(&inputs);
        self.chan(channel).target = target;
        target
    }

    /// The target on a shared connection, once its path was measured: this
    /// channel's part of what the path holds, and no more than the others
    /// leave of it. A drain holds half of it: that empties the queue, and the
    /// path still carries. While a key waits, the rule for keys.
    fn even_target(&mut self, channel: u32, typing: bool, now: Instant) -> Option<u32> {
        let own = self.path.own_trip(now)?;
        self.even.as_mut().filter(|_| !typing)?.begin(now, own);
        // The least while the windows drain: a drain is there to see a shorter one.
        let draining = self.draining(now);
        let base = if draining { self.path.rtt()? } else { own };
        let whole = self.even.as_ref()?.window(now, base, draining)?.min(f64::from(self.cap));
        let others: u64 =
            self.chans.iter().filter(|(id, c)| **id != channel && c.carries()).map(|(_, c)| c.outstanding()).sum();
        let part = (whole / f64::from(self.path.sharing())).min(whole - others as f64);
        Some((part as u32).max(target::FLOOR))
    }

    /// The room left under which russh tops a window up to `target`, asked
    /// after [`Self::target`] at each data message (T-670).
    pub fn low(&self, target: u32, now: Instant) -> u32 {
        if self.even.is_some() && !self.was_typing {
            return even::low(target);
        }
        let measured = self.path.rate(now).is_some() && self.path.rtt().is_some();
        target::low(target, measured)
    }

    /// An adjust of `channel`'s window went out now, to the last target.
    pub fn granted(&mut self, channel: u32, more: u32, now: Instant) {
        self.chan(channel).grants(u64::from(more), now);
    }

    /// `n` bytes came on `channel` now, after russh's adjust of them.
    pub fn received(&mut self, channel: u32, n: usize, now: Instant) {
        if let Some(even) = self.even.as_mut() {
            even.message(n);
        }
        if let Some(sample) = self.chan(channel).received(n as u64, now) {
            // The message is whole once its last byte came: the bytes behind
            // the timed one took their time at the path's rate.
            // They came after the message before at the latest: a rate that the
            // window held below the path's makes them no slower (T-681).
            let since = self.path.last().map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
            let sending = self.path.rate(now).map_or(Duration::ZERO, |rate| {
                Duration::try_from_secs_f64(sample.behind as f64 / rate.max(1) as f64).unwrap_or(Duration::ZERO)
            });
            let sending = sending.min(since);
            // A correction of half the sample or more reads a rate below the
            // path's (a window held it, or the terminal's pace): the whole
            // sample then, too long by a message at most, never a round trip
            // of nothing that would stand as the least for 20 s (T-681).
            // On a shared connection the whole sample: while the window still
            // grows the rate is far under the path's, and a round trip read too
            // short holds the window, and so the rate, there.
            let whole = self.even.is_some() || sending * 2 > sample.took;
            let took = if whole { sample.took } else { sample.took - sending };
            let before = self.path.rtt();
            self.path.round_trip(now, took.max(Duration::from_millis(1)));
            if let Some(even) = self.even.as_mut() {
                even.trip(took);
            }
            // Clean: its adjust went out after the message that began the drain,
            // which may have brought one of the old window, once the drain held its channel's
            // window, and no other channel that carries bulk still had more
            // than a held window in flight, whose bytes queue in front of it.
            let held = self.drain.began.is_some_and(|began| sample.sent > began);
            // Half of what a queue was counted into may still hold one: on a
            // shared connection the drain goes on until it learns no less.
            let less = self.even.is_some() && before.is_some_and(|before| took * 4 < before * 3);
            if self.draining(now) && less {
                self.path.forget_clean();
            }
            if self.draining(now) && held && !less && self.others_drained(channel) {
                self.drain.until = Some(now);
                self.path.clean_trip(now, took.max(Duration::from_millis(1)));
                if let Some(even) = self.even.as_mut() {
                    even.drained(now);
                }
            }
        }
        if !self.path.count(now, n as u64) {
            return;
        }
        // An interval ended: who shares the path, and whether to drain.
        self.pressing = self.chans.values_mut().map(Chan::close_interval).filter(|busy| *busy).count();
        self.path.set_sharing(self.pressing);
        if let Some(rate) = self.path.latest().and(self.path.rate(now)) {
            self.size.measured(rate);
        }
        if let (Some(even), Some(rate)) = (self.even.as_mut(), self.path.latest()) {
            if even.round(now, rate, self.path.rate(now).unwrap_or(rate), self.path.own_trip(now)) {
                self.start_drain(now);
            }
        }
        if self.carrier || self.pressing == 0 {
            // No bulk: the next one starts the clock of the drains again.
            self.drain.next = None;
            return;
        }
        match self.drain.next {
            None => self.drain.next = Some(now + DRAIN_EVERY),
            Some(at) if now >= at => self.start_drain(now),
            Some(_) => {}
        }
    }

    /// `channel` closed: its part is gone.
    pub fn closed(&mut self, channel: u32) {
        self.chans.remove(&channel);
    }

    /// Whether the windows drain at `now`.
    pub fn draining(&self, now: Instant) -> bool {
        self.drain.until.is_some_and(|until| now < until)
    }

    /// Drain from `now` until the first clean round trip, [`DRAIN_MAX`] at
    /// most. Not until a guess of when what was in flight comes (T-670): the
    /// rate is the best of the last seconds, which a burst after a loss's
    /// stall raises, and an unmeasured round trip guessed none of the queue,
    /// so on a slow link that loses a packet in a hundred a drain ended a
    /// second before its queue had come, with no clean round trip, and the
    /// windows came back from a round trip that held that queue.
    fn start_drain(&mut self, now: Instant) {
        if self.draining(now) {
            return;
        }
        self.drain = Drain { began: Some(now), until: Some(now + DRAIN_MAX), next: Some(now + DRAIN_EVERY) };
    }

    /// No channel but `channel` that carries bulk has more than a held
    /// window in flight. A channel that carries none has nothing in flight
    /// to wait for: its window is room, not bytes.
    fn others_drained(&self, channel: u32) -> bool {
        let floor = u64::from(target::FLOOR);
        // On a shared connection a drain holds each to its half.
        let held = |c: &Chan| if self.even.is_some() { floor.max(u64::from(c.target)) } else { floor };
        self.chans.iter().all(|(id, c)| *id == channel || !c.busy || c.outstanding() <= held(c))
    }

    fn chan(&mut self, channel: u32) -> &mut Chan {
        // Each channel starts with the window that russh advertised for it.
        self.chans.entry(channel).or_insert_with(|| Chan::new(crate::run::WINDOW))
    }
}

#[cfg(test)]
mod drain_tests;

#[cfg(test)]
mod sim_tests;

#[cfg(test)]
mod wire_tests;
