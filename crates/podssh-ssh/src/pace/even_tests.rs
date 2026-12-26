//! A shared connection on a fake path: a bottleneck that queues all it is
//! given, copies that send as fast as their windows let them, and a command
//! each quarter of a second whose answer queues behind what they sent. Time
//! is the simulation's own, a millisecond a step.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::super::packet::{Size, LARGE};
use super::super::{Keys, Load, Pace, Road, PACKET};
use super::{Even, ENOUGH};
use crate::run::WINDOW;

#[derive(Clone, Copy)]
enum Item {
    Copy(usize, u64),
    /// The answer of a command, with the time that it went out.
    Answer(u64),
}

/// A window given back to a copy (which, how much), or none for a command.
type Credit = Option<(usize, u64)>;

/// A path and what is wanted of it: its rate, one way in ms, a loss in so many,
/// the wait of a command (p50 and p95) and the part of the path that is used.
type Row = (&'static str, fn(u64) -> u64, u64, u64, u64, u64, u64);

struct Sim {
    /// Bytes a millisecond, by time.
    rate: fn(u64) -> u64,
    /// One way, in milliseconds.
    way: u64,
    /// One message in so many is lost: it and all behind it come a round trip later.
    lose: u64,
    /// This side reads nothing for so many ms at a time, at times of its own.
    stall: u64,
    /// The server's largest message.
    packet: u64,
    pace: Pace,
    t0: Instant,
    /// When each copy begins and ends.
    copies: Vec<(u64, u64)>,
    credit: Vec<u64>,
    remaining: Vec<u64>,
    came: Vec<u64>,
    queue: VecDeque<(Item, u64)>,
    down: VecDeque<(u64, Item)>,
    up: VecDeque<(u64, Credit, u64)>,
    /// The time that each command went out, and how long its answer took.
    answers: Vec<(u64, u64)>,
}

impl Sim {
    fn new(rate: fn(u64) -> u64, way: u64, copies: &[(u64, u64)], shared: bool, keys: &'static Keys) -> Sim {
        let n = copies.len();
        let load = if shared { Load::Shared } else { Load::Bulk };
        Sim {
            rate,
            way,
            lose: 0,
            stall: 0,
            packet: u64::from(PACKET),
            pace: Pace::new(false, Road::Direct.cap()).with_keys(keys).carrying(load, Size::new(load)),
            t0: Instant::now(),
            copies: copies.to_vec(),
            credit: vec![u64::from(WINDOW); n],
            remaining: vec![u64::from(WINDOW); n],
            came: vec![0; n],
            queue: VecDeque::new(),
            down: VecDeque::new(),
            up: VecDeque::new(),
            answers: Vec::new(),
        }
    }

    fn run(mut self, end: u64) -> Sim {
        let (mut budget, mut last, mut sent) = (0, 0, 0u64);
        let (mut busy, mut seed) = (0, 88_172_645_463_325_252_u64);
        for now in 0..end {
            if now % 250 == 0 {
                self.up.push_back((now + self.way, None, now));
            }
            while self.up.front().is_some_and(|(at, ..)| *at <= now) {
                match self.up.pop_front() {
                    Some((_, Some((copy, bytes)), _)) => self.credit[copy] += bytes,
                    Some((_, None, asked)) => self.queue.push_back((Item::Answer(asked), 100)),
                    None => {}
                }
            }
            // The copies take turns, as sshd's channels do.
            loop {
                let mut any = false;
                for copy in 0..self.copies.len() {
                    let (from, to) = self.copies[copy];
                    let n = self.credit[copy].min(self.packet);
                    if now >= from && now < to && n > 0 {
                        self.credit[copy] -= n;
                        self.queue.push_back((Item::Copy(copy, n), n));
                        any = true;
                    }
                }
                if !any {
                    break;
                }
            }
            budget += (self.rate)(now);
            while let Some((item, size)) = self.queue.front().copied() {
                if size > budget {
                    break;
                }
                budget -= size;
                self.queue.pop_front();
                sent += 1;
                let late = if self.lose > 0 && sent.is_multiple_of(self.lose) { 2 * self.way } else { 0 };
                last = last.max(now + self.way + late);
                self.down.push_back((last, item));
            }
            if self.queue.is_empty() {
                budget = 0;
            }
            if self.stall > 0 && now >= busy + self.stall {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                busy = now + seed % (self.stall * 3);
            }
            while (now < busy || self.stall == 0 || now >= busy + self.stall)
                && self.down.front().is_some_and(|(at, _)| *at <= now)
            {
                match self.down.pop_front() {
                    Some((_, Item::Answer(asked))) => self.answers.push((asked, now - asked)),
                    Some((_, Item::Copy(copy, n))) => self.data(copy, n, now),
                    None => {}
                }
            }
        }
        self
    }

    /// The order of the patched russh: the bytes, then, as they are read, the
    /// target, the room and the adjust.
    fn data(&mut self, copy: usize, n: u64, now: u64) {
        let (at, channel) = (self.t0 + Duration::from_millis(now), copy as u32);
        self.pace.received(channel, n as usize, at);
        let target = self.pace.target(channel, at);
        let low = u64::from(self.pace.low(target, at));
        self.remaining[copy] -= n;
        if self.remaining[copy] < low {
            let more = u64::from(target) - self.remaining[copy];
            self.up.push_back((now + self.way, Some((copy, more)), 0));
            self.remaining[copy] = u64::from(target);
            self.pace.granted(channel, more as u32, at);
        }
        self.came[copy] += n;
    }

    /// The answers to what went out in `from..to`: the one in the middle and
    /// the one that a twentieth is slower than, less the round trip.
    fn wait(&self, from: u64, to: u64) -> (u64, u64) {
        let mut took: Vec<u64> = self
            .answers
            .iter()
            .filter(|(asked, _)| (from..to).contains(asked))
            .map(|(_, took)| took - 2 * self.way)
            .collect();
        took.sort_unstable();
        assert!(took.len() > 10, "{} answers", took.len());
        (took[took.len() / 2], took[took.len() * 95 / 100])
    }

    fn all(&self) -> u64 {
        self.came.iter().sum()
    }
}

/// One row for each path: a copy with commands beside it. From the third
/// second on a command waits little, and the copy moves nearly what the path
/// carries in all of its time, its start included.
#[test]
fn a_command_waits_for_little_beside_a_copy_that_fills_the_path() {
    static KEYS: Keys = Keys::new();
    // rate in bytes a ms, one way, a loss in so many, wait p50 and p95 in ms, per cent of the path
    let rows: [Row; 6] = [
        ("100 Mbit/s, 290 ms", |_| 12_500, 145, 0, 12, 43, 86),
        ("100 Mbit/s, 90 ms", |_| 12_500, 45, 0, 10, 25, 92),
        ("100 Mbit/s, 2 ms", |_| 12_500, 1, 0, 25, 30, 95),
        ("20 Mbit/s, 290 ms", |_| 2_500, 145, 0, 12, 40, 88),
        ("20 Mbit/s, 90 ms", |_| 2_500, 45, 0, 12, 30, 92),
        ("20 Mbit/s, 90 ms, lossy", |_| 2_500, 45, 1500, 60, 150, 80),
    ];
    let mut wrong = Vec::new();
    for ((name, rate, way, lose, p50, p95, part), packet) in rows.iter().flat_map(|row| [(*row, PACKET), (*row, LARGE)])
    {
        let mut sim = Sim::new(rate, way, &[(0, u64::MAX)], true, &KEYS);
        (sim.lose, sim.packet) = (lose, u64::from(packet));
        let sim = sim.run(20_000);
        let before = Sim::new(rate, way, &[(0, u64::MAX)], false, &KEYS).run(20_000);
        let (middle, slow) = sim.wait(3_000, 19_000);
        let full = sim.all() * 100 / (rate(0) * 20_000);
        let line = format!(
            "{name}, messages of {packet}: waits {middle} / {slow} ms, {full}% of the path; not shared {:?} ms, {}%",
            before.wait(3_000, 19_000),
            before.all() * 100 / (rate(0) * 20_000)
        );
        eprintln!("{line}");
        // One message more may be on the way.
        let one = u64::from(packet) / rate(0);
        if middle > p50 + one || slow > p95 + one || full < part {
            wrong.push(line);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Two copies share what the path holds, also while the second one begins.
#[test]
fn two_copies_share_one_window() {
    static KEYS: Keys = Keys::new();
    let sim = Sim::new(|_| 12_500, 145, &[(0, u64::MAX), (6_000, u64::MAX)], true, &KEYS).run(25_000);
    let (middle, slow) = sim.wait(9_000, 24_000);
    eprintln!("two copies: waits {middle} / {slow} ms, {:?}", sim.came);
    assert!(middle <= 20 && slow <= 60, "{middle} / {slow} ms");
    assert!(sim.all() * 100 / (12_500 * 25_000) >= 88);
    // The second one gets its part: a third of what is moved after it began, at least.
    assert!(sim.came[1] * 3 >= 12_500 * 18_000 * 85 / 100, "{:?}", sim.came);
}

/// A second copy on a warm connection begins with what the first one learned:
/// it moves more in its first three seconds than the first one did (half of what
/// the path carries), and a command beside it waits for no long queue.
#[test]
fn a_second_copy_has_no_slow_start() {
    static KEYS: Keys = Keys::new();
    for pause in [3_000, 60_000] {
        let begins = 6_000 + pause;
        let sim = Sim::new(|_| 12_500, 145, &[(0, 6_000), (begins, u64::MAX)], true, &KEYS).run(begins + 3_000);
        let (middle, slow) = sim.wait(begins, begins + 2_600);
        let part = sim.came[1] * 100 / (12_500 * 3_000);
        eprintln!("after {pause} ms: waits {middle} / {slow} ms, {part}% of 3 s");
        assert!(slow <= 150 && middle <= 40, "after {pause} ms: {middle} / {slow} ms");
        assert!(part >= 60, "after {pause} ms: {part}%");
    }
}

/// A path that becomes slower builds no queue for long, and one that becomes
/// faster is used.
#[test]
fn a_path_that_changes_is_followed() {
    static KEYS: Keys = Keys::new();
    let slower =
        Sim::new(|now| if now < 8_000 { 12_500 } else { 5_000 }, 45, &[(0, u64::MAX)], true, &KEYS).run(20_000);
    let (middle, slow) = slower.wait(11_000, 19_000);
    eprintln!("slower: waits {middle} / {slow} ms");
    assert!(middle <= 15 && slow <= 40, "{middle} / {slow} ms");

    let faster = Sim::new(|now| if now < 8_000 { 2_500 } else { 12_500 }, 45, &[(0, u64::MAX)], true, &KEYS);
    let early = Sim::new(|now| if now < 8_000 { 2_500 } else { 12_500 }, 45, &[(0, u64::MAX)], true, &KEYS).run(8_000);
    let late = faster.run(20_000);
    let part = (late.all() - early.all()) * 100 / (12_500 * 12_000);
    eprintln!("faster: {part}% of the new rate");
    assert!(part >= 80, "{part}% of the new rate");
}

/// A key makes the rule for keys hold, on a shared connection too.
#[test]
fn a_key_has_its_own_rule() {
    static KEYS: Keys = Keys::new();
    let mut sim = Sim::new(|_| 12_500, 45, &[(0, u64::MAX)], true, &KEYS).run(5_000);
    let at = sim.t0 + Duration::from_millis(5_000);
    let quiet = sim.pace.target(0, at);
    KEYS.key(at);
    let typing = sim.pace.target(0, at);
    assert_eq!(typing, super::super::target::FLOOR, "the first key drains");
    assert!(quiet > 1_000_000, "{quiet}");
}

/// A machine that is busy reads in lumps. Far away on a fast path the window
/// must grow all the same, and as far as the path takes.
#[test]
fn a_busy_machine_does_not_end_the_growth() {
    static KEYS: Keys = Keys::new();
    for (way, stall) in [(200, 0), (200, 40), (200, 120), (145, 120), (145, 250), (45, 120)] {
        let mut sim = Sim::new(|_| 125_000, way, &[(0, u64::MAX)], true, &KEYS);
        (sim.packet, sim.stall) = (u64::from(LARGE), stall);
        let sim = sim.run(12_000);
        let part = sim.all() * 100 / (8_000_000 * 12_000 / way / 2);
        eprintln!(
            "after stalls of {stall} ms at {way}: {} MB, {part}% of a window of 8 MB each round trip",
            sim.all() / 1_000_000
        );
        assert!(part >= 60, "{way} ms, stalls of {stall} ms: {part}%");
    }
}

/// Rounds in which a busy machine brought little do not end the growth;
/// three at the full rate with no more do, and one with a queue does.
#[test]
fn only_a_round_at_the_full_rate_says_that_the_path_is_full() {
    let base = Some(Duration::from_millis(400));
    // the rates of the rounds after 1000, the round trip in each, whether it still grows
    let rows: [(&[u64], u64, bool); 4] = [
        (&[300, 200, 500, 100, 700], 400, true),
        (&[1000, 900, 1000], 400, false),
        (&[1000], 700, false),
        (&[1000, 300, 2000], 400, true),
    ];
    for (rates, trip, grows) in rows {
        let (mut even, mut now) = (Even::default(), Instant::now());
        for rate in [1000].iter().chain(rates) {
            now += Duration::from_millis(400);
            (0..ENOUGH).for_each(|_| even.trip(Duration::from_millis(trip)));
            let _ = even.round(now, *rate, *rate, base);
        }
        assert_eq!(even.growing, grows, "{rates:?} at {trip} ms");
    }
}
