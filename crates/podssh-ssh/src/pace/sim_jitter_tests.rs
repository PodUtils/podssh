//! T-1118 on a fake path that holds each frame a random time: interop's
//! `faults.jitter`, where scripts/fake-relay.py holds each frame 0 to 1.5 s
//! and never lets one pass the one before it. The path has no bottleneck: the
//! stand-in reads up to 64 KiB of the server's messages at a time and sends
//! them down as one frame, and each data frame at podssh sends one up (the
//! adjust, beside what `cat` echoes), held the same way. The relay's
//! keepalive comes each 2 s, and podssh's question of liveness waits for its
//! answer. The round trip is then 0 to 3 s, its least far under the typical:
//! a window that limits the rate must still grow to the road's cap.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::{Keys, Loss, Pace, BULK};
use crate::pace::Road;
use crate::run::WINDOW;

/// What fake-relay.py's `jitter:0:1500:SEED` holds a frame at most, in ms.
const JITTER: u64 = 1_500;
/// The most of the server's messages that the stand-in reads at once.
const READ: u64 = 64 * 1024;
/// The relay's keepalive (interop-faults.sh's `--keepalive 2`), in ms.
const KEEPALIVE: u64 = 2_000;

enum Frame {
    /// The server's messages, each of its size.
    Data(Vec<u64>),
    /// The relay's keepalive.
    Keepalive,
    /// The answer to podssh's question of liveness.
    Pong,
}

/// One way of the stand-in: each frame late by 0 to [`JITTER`] ms, never
/// before the frame before it.
struct Way<T> {
    rng: Loss,
    last: u64,
    frames: VecDeque<(u64, T)>,
}

impl<T> Way<T> {
    fn new(seed: u64) -> Self {
        Way { rng: Loss::new(0.0, seed), last: 0, frames: VecDeque::new() }
    }

    fn put(&mut self, now: u64, frame: T) {
        let at = (now + (self.rng.next() * JITTER as f64) as u64).max(self.last);
        self.last = at;
        self.frames.push_back((at, frame));
    }

    /// The frames that came by `now`; one put while they are read comes
    /// at the next step at the earliest.
    fn take(&mut self, now: u64) -> Vec<T> {
        let mut came = Vec::new();
        while self.frames.front().is_some_and(|(at, _)| *at <= now) {
            came.extend(self.frames.pop_front().map(|(_, frame)| frame));
        }
        came
    }
}

/// The bytes that came to podssh in `end` ms with seed `seed`: paced on the
/// relay's road, or with a fixed window of the road's cap.
fn run(paced: bool, end: u64, seed: u64, keys: &'static Keys) -> u64 {
    let cap = Road::Relay.cap();
    let t0 = Instant::now();
    let mut pace = paced.then(|| Pace::new(false, cap).with_keys(keys));
    let mut down: Way<Frame> = Way::new(seed * 2 + 1);
    let mut up: Way<u64> = Way::new(seed * 2 + 2);
    let first = u64::from(if paced { WINDOW } else { cap });
    let (mut credit, mut remaining) = (first, first);
    let mut socket: VecDeque<u64> = VecDeque::new();
    let mut delivered = 0;
    // One question of the session at a time, asked after data came back.
    let mut asked = false;
    for now in 0..end {
        let at = t0 + Duration::from_millis(now);
        // The server has more than any window: it sends all that it may.
        while credit > 0 {
            let n = credit.min(u64::from(crate::pace::PACKET));
            socket.push_back(n);
            credit -= n;
        }
        if !socket.is_empty() {
            let (mut chunk, mut size) = (Vec::new(), 0);
            while let Some(&n) = socket.front().filter(|&&n| size + n <= READ) {
                size += n;
                chunk.push(n);
                socket.pop_front();
            }
            down.put(now, Frame::Data(chunk));
        }
        if now > 0 && now.is_multiple_of(KEEPALIVE) {
            down.put(now, Frame::Keepalive);
        }
        for frame in down.take(now) {
            let chunk = match frame {
                Frame::Data(chunk) => chunk,
                Frame::Keepalive => continue,
                Frame::Pong => {
                    asked = false;
                    continue;
                }
            };
            let mut adjust = 0;
            for n in chunk {
                // In the order of the patched russh: the bytes to the
                // handler, then, as they are read, the target, the room and
                // the adjust.
                if let Some(pace) = pace.as_mut() {
                    pace.received(BULK, n as usize, at);
                }
                let (target, low) = match pace.as_mut() {
                    Some(pace) => {
                        let target = pace.target(BULK, at);
                        (u64::from(target), u64::from(pace.low(target, at)))
                    }
                    None => (u64::from(cap), u64::from(cap) / 2),
                };
                if n <= remaining {
                    remaining -= n;
                }
                if remaining < low.min(target) {
                    let opened = target - remaining;
                    adjust += opened;
                    remaining = target;
                    if let Some(pace) = pace.as_mut() {
                        pace.granted(BULK, opened as u32, at);
                    }
                }
                delivered += n;
            }
            up.put(now, adjust);
            if !asked {
                asked = true;
                down.put(now, Frame::Pong);
            }
        }
        for adjust in up.take(now) {
            credit += adjust;
        }
    }
    delivered
}

/// Paced, each seed moves 60% of what a fixed window of the road's cap moves
/// in 60 s at least. With the least round trip alone the window fell round
/// by round where the rate that it held fell (a model in Python of this run
/// gave 34 to 76%); with the longest clean round trip it holds (70 to 94%).
#[test]
fn where_each_frame_is_held_0_to_1_5_s_a_window_keeps_up_with_the_roads_cap() {
    static PACED: Keys = Keys::new();
    static FIXED: Keys = Keys::new();
    for seed in 1..=8 {
        let paced = run(true, 60_000, seed, &PACED);
        let fixed = run(false, 60_000, seed, &FIXED);
        eprintln!("seed {seed}: paced {paced}, a fixed window of the cap {fixed}");
        assert!(paced * 100 >= fixed * 60, "seed {seed}: {paced} against {fixed}");
    }
}
