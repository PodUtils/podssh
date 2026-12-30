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
    assert!(matches!(end(Exit::Forbidden("why".into())), Exit::Forbidden(why) if why == "why"));
    assert!(matches!(end(Exit::PairExpired), Exit::PairExpired));
    EXPIRED.store(false, Ordering::SeqCst);
}

/// One table: each end of a pair's road that nobody asked for gives one
/// line and its code; a host with no reverse road ends the node with 69,
/// not a loop (T-1179).
#[test]
fn each_end_of_the_pair_s_road_has_its_line_and_code() {
    let no_road = podssh_relay::reverse::node::no_road_line();
    let cases = [
        (Exit::NoReverseRoad(no_road.clone()), 69, "no reverse road"),
        (Exit::PairExpired, 77, "the pair expired"),
        (Exit::PairStopped, 69, "the pair was stopped"),
        (Exit::Forbidden(String::new()), 77, "refused the pair (403)"),
        (Exit::NameInUse, 69, "another node serves this pair"),
        (Exit::Unusable("a bad pair".into()), 78, "a bad pair"),
    ];
    for (exit, code, words) in cases {
        let (fault, why) = crate::node::ended("lab", exit).expect("an end that nobody asked for");
        assert_eq!(fault.code(), code, "{why}");
        assert!(why.contains(words), "{why}");
    }
    assert!(crate::node::ended("lab", Exit::Stopped).is_none());
}

/// A node at a host with no reverse road ends with 69 and says one line, the
/// words of `relay pair` with the host named; the crate's own line, said as
/// the node returns, is not said (T-1276).
#[test]
fn a_host_with_no_reverse_road_is_said_once_in_podssh_s_words() {
    let no_road = podssh_relay::reverse::node::no_road_line();
    assert!(crate::relay_reverse_host::is_crate_line(&no_road));
    assert!(!crate::relay_reverse_host::is_crate_line("online"));
    let mut err = Vec::new();
    let code = crate::node::finish("lab", "relay.test", Exit::NoReverseRoad(no_road.clone()), None, &mut err);
    let said = String::from_utf8_lossy(&err).into_owned();
    assert_eq!(code, 69, "{said}");
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(said.contains(&crate::relay_reverse_host::line("relay.test")), "{said}");
    assert!(!said.contains(&no_road), "{said}");
}
