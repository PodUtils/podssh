//! The fake path of `sim_tests.rs` in the lab's shapes (T-670): osewa's four
//! links, and the slow lossy one as a real link carries it, with each
//! segment's headers and other seeds of its loss.

use super::*;
use crate::pace::Road;

/// T-670: osewa's four lab shapes under `ping --under-load`, on the direct
/// road (`Road::Direct.cap()`, 16 MiB). On `far` (50 Mbit/s, 120 ms), the
/// BDP is 750 KB, so the road's cap lets the window grow to ~1 MiB and hold
/// over 90% of the link while typing (~5.7 MiB/s), where the 512 KiB default
/// cap held it to ~52% (~3.1 MiB/s); `cellular`, `wifi` and `slow` keep
/// their echo bounds and their rates.
#[test]
fn on_every_lab_shape_a_download_beside_typing_keeps_its_rate_and_its_echo() {
    struct Case {
        name: &'static str,
        shape: Shape,
        loss: f64,
        min_pct: u64,
        p50_x: u64,
        after_x: u64,
    }
    static KEYS: [Keys; 4] = [Keys::new(), Keys::new(), Keys::new(), Keys::new()];
    static CAPPED: Keys = Keys::new();
    let direct = Road::Direct.cap();
    let s = |rate, way| Shape { rate, down: way, up: way };
    let cases = [
        Case { name: "far", shape: s(6_250, 60), loss: 0.0, min_pct: 90, p50_x: 2, after_x: 2 },
        Case { name: "cellular", shape: s(1_250, 30), loss: 0.0, min_pct: 90, p50_x: 2, after_x: 2 },
        Case { name: "wifi", shape: s(2_500, 10), loss: 0.01, min_pct: 70, p50_x: 3, after_x: 3 },
        Case { name: "slow", shape: s(125, 50), loss: 0.01, min_pct: 90, p50_x: 8, after_x: 2 },
    ];
    for (keys, c) in KEYS.iter().zip(cases) {
        let mut run = Run::capped(c.shape, direct, keys);
        if c.loss > 0.0 {
            run = run.lossy(c.loss, 670);
        }
        run.under_load();
        assert_eq!(run.echoes.len(), 40, "{}: each key came back", c.name);
        let (idle, after, link) = (c.shape.idle_echo(), p50(&run.echoes[20..]), c.shape.rate * run.typing_ms);
        assert!(run.typing_bytes * 100 >= link * c.min_pct, "{}: {} of {link} bytes", c.name, run.typing_bytes);
        assert!(run.echo_p50() <= c.p50_x * idle, "{}: p50 {} ms, idle {idle} ms", c.name, run.echo_p50());
        assert!(after <= c.after_x * idle, "{}: last 20 p50 {after} ms, idle {idle} ms", c.name);
    }
    let far = Shape { rate: 6_250, down: 60, up: 60 };
    let mut capped = Run::capped(far, Road::Other.cap(), &CAPPED);
    capped.under_load();
    let link = far.rate * capped.typing_ms;
    assert!(capped.typing_bytes * 100 < link * 60, "512 KiB cap: {} of {link}", capped.typing_bytes);
}

/// T-660's run on the slow lossy link as feel-netem.yml measured it on
/// 2026-12-03, where `--direct`'s last 20 keys waited 225 ms, 2.2 idle
/// echoes: the link carries each segment's headers, so its 1 Mbit/s is
/// 119.6 kB/s of the stream, no round number; and eight seeds of its loss,
/// not one. With messages of 8 KiB and the rate of an interval alone, 13 of
/// these 16 runs waited over two idle echoes (in a port of the pace to
/// Python: 188 to 291 ms without the headers, 225 to 370 with them). A
/// rate's interval, a round trip, holds a message and a half there: after a
/// loss's stall it counted a message that was on its way as if the path
/// carried it in 31 to 37 ms, and read 151 to 232 kB/s, which the best of
/// 5 s kept; and the window's message beyond the round trip, and the third
/// more of its top-up, queued in front of each key.
#[test]
fn on_the_slow_lossy_link_as_netem_carries_it_each_seed_keeps_the_echo() {
    static KEYS: [Keys; 16] = [const { Keys::new() }; 16];
    let shape = Shape { rate: 125, down: 50, up: 50 };
    let idle = shape.idle_echo();
    let mut keys = KEYS.iter();
    for headers in [false, true] {
        for seed in [670, 1, 2, 3, 4, 5, 6, 7] {
            let mut run = Run::capped(shape, Road::Direct.cap(), keys.next().expect("a clock of keys each run"));
            if headers {
                run = run.with_headers();
            }
            let mut run = run.lossy(0.01, seed);
            run.under_load();
            let case = format!("headers {headers}, seed {seed}");
            assert_eq!(run.echoes.len(), 40, "{case}: each key came back");
            let after = p50(&run.echoes[20..]);
            // The link's bytes of the stream: 1448 of each 1514 with headers.
            let (part, whole) = if headers { (SEGMENT, SEGMENT + HEADERS) } else { (1, 1) };
            let link = shape.rate * run.typing_ms * part / whole;
            eprintln!("{case}: the last 20 keys' p50 {after} ms, idle {idle}; {} of {link} bytes", run.typing_bytes);
            assert!(after <= 2 * idle, "{case}: the last 20 keys' p50 {after} ms, idle {idle} ms");
            assert!(run.typing_bytes * 100 >= link * 90, "{case}: {} of {link} bytes", run.typing_bytes);
        }
    }
}
