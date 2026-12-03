//! The target of a channel's window (T-661), from its inputs.

use std::time::Duration;

use super::*;

const KIB: u32 = 1024;
const MIB: u32 = 1024 * KIB;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// 10 Mbit/s with 60 ms of least round trip, one channel, the road's cap of
/// today.
fn path(typing: bool) -> Inputs {
    Inputs {
        typing,
        draining: false,
        carrier: false,
        rate: Some(1_250_000),
        rtt: Some(ms(60)),
        clean: None,
        sharing: 1,
        cap: crate::run::WINDOW,
    }
}

#[test]
fn while_a_key_waits_a_window_is_a_round_trip_and_10_ms_of_the_rate() {
    // 1.25 MB/s for 70 ms, and four thirds: 116666 bytes.
    let held = of(&path(true));
    assert_eq!(held, 116_666);
    // What waits in front of a key, with three quarters of it in flight,
    // beyond the path's own: 10 ms of the rate, not 512 KiB's 420 ms.
    let queued = f64::from(held) * 0.75 / 1_250_000.0 - 0.060;
    assert!((queued - 0.010).abs() < 0.001, "{queued}");
}

/// On a slow path the margin is one message at its rate: 4 KiB at 125 kB/s
/// is 32.8 ms, so the window never runs dry between messages (T-681, T-670).
#[test]
fn on_a_slow_path_the_margin_is_a_message() {
    let slow = Inputs { rate: Some(125_000), rtt: Some(ms(100)), ..path(true) };
    let want = 125_000.0 * (0.100 + f64::from(crate::pace::PACKET) / 125_000.0) * 4.0 / 3.0;
    assert!((f64::from(of(&slow)) - want).abs() < 2.0, "{} {want}", of(&slow));
}

#[test]
fn idle_a_window_is_a_round_trip_and_200_ms_of_the_rate() {
    // 1.25 MB/s for 260 ms, three quarters in flight: 433333 bytes.
    assert_eq!(of(&path(false)), 433_333);
    assert!(of(&path(false)) > of(&path(true)));
}

#[test]
fn a_window_is_never_under_16_kib_nor_over_the_cap() {
    let slow = Inputs { rate: Some(1_000), ..path(true) };
    assert_eq!(of(&slow), FLOOR);
    let fast = Inputs { rate: Some(1_000_000_000), ..path(false) };
    assert_eq!(of(&fast), crate::run::WINDOW);
    let small_cap = Inputs { cap: 64 * KIB, ..fast };
    assert_eq!(of(&small_cap), 64 * KIB);
    // A cap under the floor is no cap: a channel always moves.
    let tiny_cap = Inputs { cap: KIB, ..fast };
    assert_eq!(of(&tiny_cap), FLOOR);
}

#[test]
fn unmeasured_a_window_starts_as_before_and_is_the_floor_while_a_key_waits() {
    let unmeasured = Inputs { rate: None, rtt: None, ..path(false) };
    assert_eq!(of(&unmeasured), START);
    assert_eq!(START, 512 * KIB, "the window that podssh gave each channel before T-661");
    assert_eq!(of(&Inputs { typing: true, ..unmeasured }), FLOOR);
    // A rate with no round trip, or the reverse, is no measure.
    assert_eq!(of(&Inputs { rtt: None, ..path(false) }), START);
    assert_eq!(of(&Inputs { rate: None, ..path(true) }), FLOOR);
    // Under a smaller cap, the start is the cap.
    assert_eq!(of(&Inputs { cap: 128 * KIB, ..unmeasured }), 128 * KIB);
}

#[test]
fn channels_that_share_the_path_share_its_window() {
    let one = of(&path(true));
    let two = of(&Inputs { sharing: 2, ..path(true) });
    assert_eq!(two, one / 2);
    // 0 channels reads as one.
    assert_eq!(of(&Inputs { sharing: 0, ..path(true) }), one);
}

#[test]
fn a_carrier_of_a_hop_gets_the_cap_whatever_is_typed() {
    for typing in [true, false] {
        let carrier = Inputs { carrier: true, ..path(typing) };
        assert_eq!(of(&carrier), crate::run::WINDOW);
        assert_eq!(of(&Inputs { rate: None, ..carrier }), crate::run::WINDOW);
    }
    assert_eq!(of(&Inputs { carrier: true, cap: 16 * MIB, ..path(true) }), 16 * MIB);
}

/// A window that limits the rate grows from round to round, idle and while
/// a key waits, on a long path too: topped up once a quarter is used, three
/// quarters of it come each round trip, and the rate that it measures gives
/// a larger target than the window that limited it, by the margin.
#[test]
fn a_window_that_limits_the_rate_grows_from_round_to_round() {
    for (typing, rtt) in [(true, 300), (false, 300), (true, 20), (false, 20)] {
        let mut window = FLOOR;
        for _ in 0..8 {
            // In flight: three quarters of the window, each round trip.
            let rate = (f64::from(window) * 0.75 / ms(rtt).as_secs_f64()) as u64;
            let next = of(&Inputs { rate: Some(rate), rtt: Some(ms(rtt)), ..path(typing) });
            assert!(next > window || next == crate::run::WINDOW, "typing {typing}, {rtt} ms: {window} to {next}");
            window = next;
        }
    }
}

#[test]
fn while_the_windows_drain_each_is_the_floor_but_a_carriers() {
    for typing in [true, false] {
        assert_eq!(of(&Inputs { draining: true, ..path(typing) }), FLOOR);
        assert_eq!(of(&Inputs { draining: true, rate: None, ..path(typing) }), FLOOR);
        assert_eq!(of(&Inputs { draining: true, carrier: true, ..path(typing) }), crate::run::WINDOW);
    }
}

/// On a long path the room under which a window is topped up holds the
/// path's bytes of its round trip and the margin, so the path never runs dry
/// between adjusts (T-670; under russh's half, that took twice the bytes of
/// a round trip).
#[test]
fn on_a_long_path_the_room_of_an_adjust_still_fills_the_path() {
    let long = Inputs { rtt: Some(ms(200)), ..path(true) };
    // 1.25 MB/s for 200 + 10 ms, and four thirds.
    assert_eq!(of(&long), 350_000);
    let room = low(of(&long), true);
    assert_eq!(room, 262_500);
    assert!(f64::from(room) >= 1_250_000.0 * 0.210, "a round trip's bytes and the margin's");
}

/// Measured, russh tops a window up once a quarter of its target is used;
/// unmeasured, at its own half, as with the window of before. The room is
/// never over the target.
#[test]
fn a_window_is_topped_up_once_a_quarter_is_used_and_at_half_unmeasured() {
    assert_eq!(low(166_666, true), 125_000);
    assert_eq!(low(FLOOR, true), 12 * KIB);
    assert_eq!(low(START, false), START / 2);
    assert_eq!(low(FLOOR, false), FLOOR / 2);
    for target in [0, 1, 3, FLOOR, START, 16 * MIB, u32::MAX] {
        for measured in [true, false] {
            assert!(low(target, measured) <= target, "{target} {measured}");
        }
    }
}

/// Why a quarter: under russh's half, a window that limits the rate lets
/// about half of itself through each round trip, and on a path of more than
/// 80 ms the target from the rate that it measures is no larger than the
/// window, so the window never grows (the far link's 0.8 MiB/s while
/// typing, T-670).
#[test]
fn under_russhs_half_a_window_that_limits_the_rate_would_not_grow() {
    for rtt in [120, 300] {
        let window = 512 * KIB;
        let rate = (f64::from(window) * 0.5 / ms(rtt).as_secs_f64()) as u64;
        let next = of(&Inputs { rate: Some(rate), rtt: Some(ms(rtt)), cap: 16 * MIB, ..path(true) });
        assert!(next <= window, "{rtt} ms: {window} to {next}");
    }
}

/// T-662: where nobody types, a window grows past today's 512 KiB to what
/// the path asks, up to its road's cap.
#[test]
fn where_nobody_types_a_window_grows_to_the_path_up_to_the_roads_cap() {
    use crate::pace::Road;
    // 10 MB/s for 500 + 200 ms, and four thirds: 9.33 MB, under 16 MiB.
    let far = Inputs { rate: Some(10_000_000), rtt: Some(ms(500)), ..path(false) };
    assert_eq!(of(&Inputs { cap: Road::Direct.cap(), ..far }), 9_333_333);
    // 100 MB/s and 200 ms: past each cap, so each road's.
    let fat = Inputs { rate: Some(100_000_000), rtt: Some(ms(200)), ..path(false) };
    for road in [Road::Direct, Road::Iroh, Road::Role, Road::Relay, Road::Pair, Road::Other] {
        assert_eq!(of(&Inputs { cap: road.cap(), ..fat }), road.cap(), "{road:?}");
    }
    // While a key waits, a short path's window is the same on each road.
    assert_eq!(of(&Inputs { cap: Road::Direct.cap(), ..path(true) }), of(&path(true)));
}

/// The channels that carry bulk share the cap, each with today's 512 KiB at
/// least; a carrier of a hop has the whole of it.
#[test]
fn the_channels_that_carry_bulk_share_the_roads_cap() {
    use crate::pace::Road;
    let fat = Inputs { rate: Some(1_000_000_000), rtt: Some(ms(200)), cap: Road::Direct.cap(), ..path(false) };
    assert_eq!(of(&Inputs { sharing: 4, ..fat }), 4 * MIB);
    assert_eq!(of(&Inputs { sharing: 64, ..fat }), 512 * KIB, "never under the window of before");
    assert_eq!(of(&Inputs { sharing: 2, cap: Road::Relay.cap(), ..fat }), 768 * KIB);
    assert_eq!(of(&Inputs { sharing: 4, carrier: true, ..fat }), 16 * MIB);
}

/// With a rate and no round trip timed yet, idle, the window holds half a
/// second of the rate, not START's seconds of a slow path (T-681).
#[test]
fn untimed_a_window_is_half_a_second_of_the_rate() {
    let slow = Inputs { rate: Some(125_000), rtt: None, ..path(false) };
    assert_eq!(of(&slow), 62_500);
    // A fast path keeps START, the window of before.
    let fast = Inputs { rate: Some(50_000_000), rtt: None, ..path(false) };
    assert_eq!(of(&fast), START);
    // While a key waits, the floor, as before.
    assert_eq!(of(&Inputs { typing: true, ..slow }), FLOOR);
}

/// T-1118: where the round trip varies by seconds (a relay that holds each
/// frame 0 to 1.5 s, interop's `faults.jitter`), a window that limits the
/// rate lets three quarters of itself through each typical round trip. A
/// target of the least round trip then makes the window smaller round by
/// round; the longest clean one makes it grow, by the margin.
#[test]
fn idle_a_window_that_limits_the_rate_grows_where_the_round_trip_varies() {
    use crate::pace::Road;
    let window = 256 * KIB;
    let least = ms(50);
    for typical in [ms(1_000), ms(2_000)] {
        let rate = (f64::from(window) * 0.75 / typical.as_secs_f64()) as u64;
        let at = Inputs { rate: Some(rate), rtt: Some(least), cap: Road::Relay.cap(), ..path(false) };
        let shrinks = of(&at);
        assert!(shrinks < window, "{typical:?}: the least alone gave {shrinks}");
        let grows = of(&Inputs { clean: Some(typical), ..at });
        assert!(grows > window, "{typical:?}: the clean round trip gave {grows}");
        // While a key waits, the least: no more queue in front of the key.
        let typing = Inputs { typing: true, ..at };
        assert_eq!(of(&Inputs { clean: Some(typical), ..typing }), of(&typing));
    }
    // A clean round trip under the least changes nothing.
    let short = Inputs { clean: Some(ms(20)), ..path(false) };
    assert_eq!(of(&short), of(&path(false)));
}
