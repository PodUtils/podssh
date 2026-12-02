//! The growth of serve's window (T-1083), on simulated paths: a client that
//! the window holds back doubles it each interval up to the cap; a slow
//! reader keeps the start window, and the bytes that wait for it stay under
//! the window; the budget of all channels bounds them and is given back; a
//! pause of the client is no round trip.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::time::{Duration, Instant};

use super::*;

/// The client's messages: OpenSSH's and russh's 32 KiB.
const MESSAGE: u64 = 32 * 1024;

/// Events by time: 0 is an arrival of its bytes, 1 the reader's turn.
type Events = BinaryHeap<Reverse<(Duration, u8, u64)>>;

/// The client sends `bytes` at once: they come at `at`, a message at a time.
fn send(events: &mut Events, at: Duration, mut bytes: u64) {
    while bytes > 0 {
        let n = bytes.min(MESSAGE);
        events.push(Reverse((at, 0, n)));
        bytes -= n;
    }
}

/// A client that always has data, on a path of `rtt` with no limit of its
/// own, and a reader that takes each message as it comes: only the window
/// holds the client back. Runs for `run`; the window after each message.
fn window_limited(meter: &mut Meter, rtt: Duration, run: Duration) -> Vec<(Duration, u32)> {
    let base = Instant::now();
    let mut events = Events::new();
    let mut seen = Vec::new();
    send(&mut events, rtt / 2, u64::from(START));
    while let Some(Reverse((at, _, n))) = events.pop() {
        if at > run {
            break;
        }
        meter.arrived(n as usize, base + at);
        let granted = meter.granting(n, base + at);
        send(&mut events, at + rtt, granted);
        seen.push((at, meter.window()));
    }
    seen
}

/// The same client, and a reader that takes `rate` bytes a second, a
/// message at a time. The most bytes that waited for the reader, with the
/// window then.
fn slow_reader(meter: &mut Meter, rtt: Duration, rate: u64, run: Duration) -> (u64, u32) {
    let base = Instant::now();
    let tick = Duration::from_secs_f64(MESSAGE as f64 / rate as f64);
    let mut events = Events::new();
    send(&mut events, rtt / 2, u64::from(START));
    events.push(Reverse((tick, 1, 0)));
    let (mut backlog, mut most) = (0u64, (0u64, START));
    while let Some(Reverse((at, kind, n))) = events.pop() {
        if at > run {
            break;
        }
        if kind == 0 {
            meter.arrived(n as usize, base + at);
            backlog += n;
            if backlog > most.0 {
                most = (backlog, meter.window());
            }
            continue;
        }
        let took = backlog.min(MESSAGE);
        backlog -= took;
        if took > 0 {
            let granted = meter.granting(took, base + at);
            send(&mut events, at + rtt, granted);
        }
        events.push(Reverse((at + tick, 1, 0)));
    }
    most
}

#[test]
fn a_client_that_the_window_holds_doubles_it_up_to_the_cap() {
    static BUDGET: Budget = Budget::new(TOTAL_GROWTH);
    let rtt = Duration::from_millis(100);
    let mut meter = Meter::new(START, CAP, &BUDGET);
    let seen = window_limited(&mut meter, rtt, Duration::from_secs(3));
    let early = seen.iter().filter(|(at, _)| *at <= Duration::from_millis(250)).map(|(_, w)| *w).max().unwrap();
    assert!(early > START, "the first interval grows it: {early}");
    assert!(early <= 2 * START, "one interval doubles at most: {early}");
    assert!(seen.windows(2).all(|pair| pair[1].1 <= pair[0].1.saturating_mul(2)), "a step doubles at most");
    assert_eq!(meter.window(), CAP);
    let least = meter.rtt().expect("a round trip");
    assert!((rtt..rtt + Duration::from_millis(2)).contains(&least), "{least:?}");
    assert_eq!(BUDGET.used(), u64::from(CAP - START));
    drop(meter);
    assert_eq!(BUDGET.used(), 0, "the growth is given back");
}

#[test]
fn a_short_path_keeps_the_start_window() {
    static BUDGET: Budget = Budget::new(TOTAL_GROWTH);
    // A reader of 50 MiB/s on a path of 1 ms asks for 100 KiB.
    let mut meter = Meter::new(START, CAP, &BUDGET);
    let (most, window) = slow_reader(&mut meter, Duration::from_millis(1), 50 << 20, Duration::from_secs(2));
    assert_eq!(meter.window(), START, "50 MiB/s for 1 ms is 100 KiB");
    assert!(most <= u64::from(window), "{most} waited, past a window of {window}");
}

#[test]
fn a_slow_reader_keeps_the_start_window_and_what_waits_stays_under_it() {
    static BUDGET: Budget = Budget::new(TOTAL_GROWTH);
    let mut meter = Meter::new(START, CAP, &BUDGET);
    let (most, window) = slow_reader(&mut meter, Duration::from_millis(100), 1 << 20, Duration::from_secs(5));
    assert_eq!(meter.window(), START, "a reader of 1 MiB/s for 100 ms asks for 200 KiB");
    assert!(most <= u64::from(window), "{most} waited, past a window of {window}");
    assert!(most > u64::from(START) / 2, "the client filled the window: {most}");
    assert_eq!(BUDGET.used(), 0);
}

#[test]
fn the_growth_of_all_channels_is_bounded_and_given_back() {
    static BUDGET: Budget = Budget::new(1 << 20);
    let rtt = Duration::from_millis(100);
    let mut one = Meter::new(START, CAP, &BUDGET);
    let mut two = Meter::new(START, CAP, &BUDGET);
    window_limited(&mut one, rtt, Duration::from_secs(2));
    window_limited(&mut two, rtt, Duration::from_secs(2));
    let grown = u64::from(one.window() - START) + u64::from(two.window() - START);
    assert_eq!(grown, 1 << 20, "{} and {}", one.window(), two.window());
    assert_eq!(BUDGET.used(), 1 << 20);
    drop(one);
    assert_eq!(BUDGET.used(), u64::from(two.window() - START));
    drop(two);
    assert_eq!(BUDGET.used(), 0);
}

#[test]
fn a_pause_of_the_client_is_no_round_trip() {
    static BUDGET: Budget = Budget::new(TOTAL_GROWTH);
    let mut meter = Meter::new(START, CAP, &BUDGET);
    let t = Instant::now();
    meter.arrived(START as usize, t);
    meter.granting(MESSAGE, t);
    meter.arrived(MESSAGE as usize, t + RTT_MAX + Duration::from_secs(1));
    assert_eq!(meter.rtt(), None);
    // A byte within the old limit times nothing either.
    let mut meter = Meter::new(START, CAP, &BUDGET);
    meter.granting(MESSAGE, t);
    meter.arrived(MESSAGE as usize, t + Duration::from_millis(5));
    assert_eq!(meter.rtt(), None, "the start window covered it");
}

#[test]
fn a_budget_gives_what_it_has_and_never_goes_under_zero() {
    let budget = Budget::new(100);
    assert_eq!(budget.take(60), 60);
    assert_eq!(budget.take(60), 40);
    assert_eq!(budget.take(1), 0);
    budget.give(150);
    assert_eq!(budget.used(), 0);
}
