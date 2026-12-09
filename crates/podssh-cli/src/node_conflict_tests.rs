//! The tests of `node_conflict`: the budget of each kind of run, and the
//! words of the age.

use std::time::Duration;

use super::*;

fn words(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

/// One table: how a run is told apart, and what budget each kind gets.
#[test]
fn a_service_waits_for_its_pair_and_a_terminal_keeps_the_crate_s_30_s() {
    let kinds = [
        (&["node", "lab", "127.0.0.1:22"][..], false, false, RunKind::Terminal),
        (&["node", "lab", "127.0.0.1:22", "--env-file", "/c/lab.env"], false, false, RunKind::Service),
        (&["node", "lab", "x:22", "--detach", "--restart"], false, false, RunKind::Service),
        (&["node", "lab", "x:22", "--detach"], false, false, RunKind::Terminal),
        (&["node", "lab", "x:22"], true, false, RunKind::Service),
        // A shell of a desktop's terminal inherits `INVOCATION_ID`: a person watches it.
        (&["node", "lab", "x:22"], true, true, RunKind::Terminal),
        (&["node", "lab", "x:22", "--env-file", "/c/lab.env"], false, true, RunKind::Terminal),
    ];
    for (list, unit, terminal, kind) in kinds {
        assert_eq!(RunKind::of(&words(list), unit, terminal), kind, "{list:?} {unit} {terminal}");
    }
    let base = podssh_relay::reverse::settings();
    let terminal = RunKind::Terminal.settings(base.clone());
    assert_eq!(terminal.first_conflict, base.first_conflict);
    assert_eq!(terminal.first_conflict, Duration::from_secs(30));
    let service = RunKind::Service.settings(base.clone());
    assert_eq!(service.first_conflict, SERVICE_WAIT.max(base.rejoin));
    assert_eq!(service.lost_hold, base.rejoin);
    assert_eq!(service.chunk, base.chunk);
    // A rejoin longer than the wait still bounds the first `409`.
    let long = Settings { rejoin: Duration::from_secs(7200), ..base };
    assert_eq!(RunKind::Service.settings(long).first_conflict, Duration::from_secs(7200));
}

#[test]
fn the_age_is_said_in_words_and_once_a_minute() {
    assert_eq!(span(Duration::from_secs(45)), "45 s");
    assert_eq!(span(Duration::from_secs(185)), "3 min 5 s");
    let t0 = Instant::now();
    let crate_line = "the relay still holds another node's socket (409); connecting again, for 30 s more";
    let mut c = Conflict::default();
    // The first 409 says nothing of its own; it starts the clock.
    assert_eq!(c.note(crate_line, t0, 1000), (Some(1000), None));
    assert_eq!(c.note(crate_line, t0 + Duration::from_secs(59), 60_000), (Some(1000), None));
    let (since, line) = c.note(crate_line, t0 + Duration::from_secs(61), 62_000);
    assert_eq!(since, Some(1000));
    assert!(line.as_deref().is_some_and(|l| l.contains("held this name for 1 min 1 s")), "{line:?}");
    // Not again within the minute.
    assert_eq!(c.note(crate_line, t0 + Duration::from_secs(90), 91_000).1, None);
    // A refused connect keeps the age; an online ends it.
    assert_eq!(c.note("connection refused; connecting again in 1 s", t0, 0).0, Some(1000));
    assert_eq!(c.note("online: the relay takes this pair's sessions", t0, 0), (None, None));
}
