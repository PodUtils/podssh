//! The tests of `node_window`: the deadline as a table, and the end's words.

use super::*;

/// One table: when a window stands, and how much of it is left.
#[test]
fn the_window_stands_for_a_terminal_that_met_a_409_and_never_was_online() {
    let (t0, window) = (Instant::now(), Duration::from_secs(30));
    let met = Road { first_409: Some(t0), was_online: false };
    let secs = Duration::from_secs;
    let cases = [
        ("no 409 yet", RunKind::Terminal, Road::default(), 100, None),
        ("a 409, inside the window", RunKind::Terminal, met, 12, Some(secs(18))),
        ("a 409, at the end", RunKind::Terminal, met, 30, Some(secs(0))),
        ("a 409, past the window", RunKind::Terminal, met, 75, Some(secs(0))),
        ("a 409, then online", RunKind::Terminal, Road { first_409: None, was_online: true }, 75, None),
        (
            "online, then a lost socket's 409",
            RunKind::Terminal,
            Road { first_409: Some(t0), was_online: true },
            75,
            None,
        ),
        ("a service past the window", RunKind::Service, met, 75, None),
    ];
    for (what, kind, road, at, want) in cases {
        assert_eq!(left(kind, window, road, t0 + secs(at)), want, "{what}");
    }
    // A clock that reads before the first 409 leaves the whole window.
    assert_eq!(left(RunKind::Terminal, window, met, t0), Some(window));
}

/// Only the window's own stop is told as `NameInUse`; the others as they are.
#[test]
fn the_window_s_end_is_name_in_use_and_no_other_exit_changes() {
    assert!(matches!(end(Exit::Stopped), Exit::Stopped));
    EXPIRED.store(true, Ordering::SeqCst);
    assert!(matches!(end(Exit::Stopped), Exit::NameInUse));
    assert!(matches!(end(Exit::Forbidden), Exit::Forbidden));
    assert!(matches!(end(Exit::PairExpired), Exit::PairExpired));
    EXPIRED.store(false, Ordering::SeqCst);
}
