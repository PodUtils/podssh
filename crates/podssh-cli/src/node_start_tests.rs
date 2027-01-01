//! The start of a node's roads on tokio's paused clock: no road is dialed.

use super::*;
use crate::node_health::DERP;
use tokio::time::Instant;

const SECOND: Duration = Duration::from_secs(1);
/// pod-relay's line of a relay that refuses the node's socket for load.
const BUSY: &str = "the node could not connect to the relay (the relay refused the session: HTTP 429: busy)";

pub(super) type Lines = Arc<Mutex<Vec<String>>>;

pub(super) fn start(roads: &[&'static str]) -> (Start, Lines) {
    let lines = Lines::default();
    let sink = lines.clone();
    let asked: Vec<_> = roads.iter().map(|road| (*road, true)).collect();
    (Start::new(Arc::new(move |line| sink.lock().unwrap().push(line)), &asked), lines)
}

pub(super) fn said(lines: &Lines) -> Vec<String> {
    std::mem::take(&mut *lines.lock().unwrap())
}

fn miss() -> (Refusal, Duration) {
    (Refusal { code: 69, message: "no answer".into() }, Duration::ZERO)
}

/// The end of a node whose roads all failed; none while it stays, as a
/// day of the paused clock shows.
pub(super) async fn end(start: &Start) -> Option<(i32, String)> {
    let end = tokio::time::timeout(SECOND * 86_400, start.refusal()).await;
    end.ok().map(|refusal| (refusal.code, refusal.message))
}

#[tokio::test(start_paused = true)]
async fn a_road_that_answers_after_a_minute_stands_beside_the_first() {
    let (start, lines) = start(&[PAIR, DERP]);
    start.change(PAIR, true, "online: the relay");
    assert_eq!(said(&lines), ["ready: derp connecting (first attempt in progress), pair online", "online: the relay"]);
    let (at, mut dials) = (Instant::now(), 0);
    let dial = || {
        dials += 1;
        std::future::ready((at.elapsed() >= SECOND * 60).then_some(()).ok_or_else(miss))
    };
    start.acquire(DERP, dial).await;
    assert!((60..125).contains(&at.elapsed().as_secs()) && (6..=7).contains(&dials));
    start.change(DERP, true, "online at derp");
    assert_eq!(said(&lines), ["derp does not stand yet: no answer", "online at derp"]);
    assert_eq!(end(&start).await, None);
}

#[tokio::test(start_paused = true)]
async fn a_road_that_flaps_ten_times_gives_two_lines_and_its_own_dials_each_time() {
    let (start, lines) = start(&[DERP]);
    start.change(DERP, true, "online at derp");
    said(&lines);
    let mut dials = 0;
    for _ in 0..10 {
        start.change(DERP, false, "it closed");
        let mut tries = 0;
        let dial = || {
            (tries, dials) = (tries + 1, dials + 1);
            std::future::ready((tries == 3).then_some(()).ok_or_else(miss))
        };
        start.acquire(DERP, dial).await;
        start.change(DERP, true, "online at derp");
        start.change(DERP, true, "online at derp");
        assert_eq!(said(&lines), ["derp lost: it closed", "online at derp"]);
    }
    assert_eq!(dials, 30);
}

#[tokio::test(start_paused = true)]
async fn a_road_that_is_away_for_a_day_costs_bounded_dials_and_one_line() {
    let (start, lines) = start(&[PAIR, DERP]);
    start.change(PAIR, true, "online");
    said(&lines);
    let mut dials = 0;
    let dial = || {
        dials += 1;
        std::future::ready(Err::<(), _>(miss()))
    };
    assert!(tokio::time::timeout(SECOND * 86_400, start.acquire(DERP, dial)).await.is_err());
    assert!((288..=585).contains(&dials), "{dials}");
    assert_eq!(said(&lines), ["derp does not stand yet: no answer"]);
}

#[tokio::test(start_paused = true)]
async fn with_no_road_the_node_ends_once_the_last_first_attempt_failed() {
    let (start, lines) = start(&[PAIR, DERP, TUNNEL]);
    start.failed(TUNNEL, 75, "not now");
    start.failed(DERP, 69, "no server");
    start.change(PAIR, false, "refused; connecting again in 1.0 s");
    let at = Instant::now();
    let ended = end(&start).await;
    let why = "no road came online: derp: no server; pair: refused; connecting again in 1.0 s; tunnel: not now";
    assert_eq!(ended, Some((69, why.to_string())));
    assert_eq!(at.elapsed(), crate::pairs::REQUEST_LIMIT, "the pair has its socket's whole limit");
    assert_eq!(said(&lines).len(), 3, "each road's first failure once");
    let (alone, _) = self::start(&[TUNNEL]);
    alone.tunnel_limit();
    assert_eq!(end(&alone).await.unwrap().0, 69);
    let (serving, _) = self::start(&[TUNNEL]);
    serving.change(TUNNEL, true, "registered at the edge");
    serving.tunnel_limit();
    assert!(serving.roads().each[TUNNEL].up);
}

/// A supervisor stays down at 77 and 78: only a node whose every road ended
/// so gives them, whatever the order in which they ended.
#[tokio::test(start_paused = true)]
async fn a_refused_pair_beside_a_silent_road_leaves_a_code_that_is_started_again() {
    for pair_first in [true, false] {
        let (start, lines) = start(&[PAIR, DERP]);
        if pair_first {
            start.pair_ended("lab", Exit::Forbidden(String::new()));
            assert!(said(&lines)[0].ends_with("the other roads go on"));
        }
        start.failed(DERP, 69, "no server");
        if !pair_first {
            start.pair_ended("lab", Exit::Forbidden(String::new()));
        }
        let (code, why) = end(&start).await.unwrap();
        assert_eq!(code, 69, "{why}");
        assert!(why.contains("derp: no server; pair: the relay refused the pair (403)"), "{why}");
    }
    let (start, _) = start(&[PAIR]);
    start.pair_ended("lab", Exit::Forbidden(String::new()));
    assert_eq!(end(&start).await.unwrap().0, 77);
}

#[tokio::test(start_paused = true)]
async fn a_revoked_pair_is_said_once_and_the_node_stays() {
    for stood in [true, false] {
        let (start, lines) = start(&[PAIR, DERP]);
        start.change(DERP, true, "online at derp");
        if stood {
            start.change(PAIR, true, "online");
        }
        said(&lines);
        assert!(!start.pair_waits("lab", &Exit::PairStopped));
        start.pair_ended("lab", Exit::PairStopped);
        // Nothing that comes after it makes it a road that is tried again.
        start.failed(PAIR, 69, "late");
        let lines = said(&lines);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("the pair's road ended: the pair was stopped on the relay"), "{lines:?}");
        assert_eq!(end(&start).await, None);
    }
}

/// A `409` passes: the pair is tried again, and at a start it counts as an
/// attempt that failed.
#[tokio::test(start_paused = true)]
async fn a_pair_that_another_node_holds_waits_for_it() {
    let (start, _) = start(&[PAIR, DERP]);
    assert!(start.pair_waits("lab", &Exit::NameInUse));
    start.failed(DERP, 69, "no server");
    assert_eq!(end(&start).await.unwrap().0, 69);
}

/// The lines of the pair's road: its loss once, a reload's second `online`
/// with no loss between, and the once-a-minute age of a held name.
#[test]
fn the_pair_s_tries_are_silent_and_its_cycle_is_said() {
    let (start, lines) = start(&[PAIR, DERP]);
    let say = start.pair_lines("lab", false);
    for line in ["online: a", "online: b", "cut; again", "refused; again", "online again: b"] {
        say(line.to_string());
    }
    let all = said(&lines);
    assert_eq!(all[1..], ["online: a", "online: b", "pair lost: cut; again", "online again: b"]);
    let back = "the pair's road: the new pair ended at once; the road goes back to the pair before";
    for line in ["cut; again", back, "refused; again"] {
        say(line.to_string());
    }
    assert_eq!(said(&lines), ["pair lost: cut; again", back]);
}

#[cfg(feature = "iroh")]
#[tokio::test(start_paused = true)]
async fn a_bad_setting_ends_a_start_and_never_a_node_that_serves() {
    use crate::node_health::IROH;
    let bad = || Refusal::config("a bad proxy");
    let (fresh, _) = start(&[PAIR, IROH]);
    fresh.invalid(IROH, bad());
    assert_eq!(end(&fresh).await, Some((78, "a bad proxy".into())));
    let (serves, _) = start(&[PAIR, IROH]);
    serves.change(PAIR, true, "online");
    serves.invalid(IROH, bad());
    assert_eq!(end(&serves).await, None);
}

/// join! can poll another ready socket after the last failure before the
/// outer select! reads the verdict. Never announce readiness and then exit.
#[tokio::test(start_paused = true)]
async fn a_connection_in_the_last_poll_cancels_the_refusal() {
    let (start, lines) = start(&[PAIR, DERP]);
    start.failed(DERP, 69, "no server");
    start.pair_ended("lab", Exit::Forbidden(String::new()));
    start.change(DERP, true, "online at derp");
    assert!(said(&lines).iter().any(|l| l.starts_with("ready: derp online, pair ended")));
    assert_eq!(end(&start).await, None);
}

#[tokio::test(start_paused = true)]
async fn a_fallback_session_after_both_primary_attempts_readies_the_node() {
    for (first, second) in [(PAIR, DERP), (DERP, PAIR)] {
        let (start, _) = start(&[PAIR, DERP, "croc"]);
        start.failed(first, 69, "no answer");
        assert!(tokio::time::timeout(SECOND, start.after_primary()).await.is_err());
        start.failed(second, 69, "no answer");
        tokio::time::timeout(SECOND, start.after_primary()).await.unwrap();
        assert!(start.end.borrow().is_none());
        start.fallback_session("croc");
        start.fallback_limit();
        assert!(start.roads().each["croc"].up);
        assert_eq!(end(&start).await, None);
    }
}

#[tokio::test(start_paused = true)]
async fn a_final_edge_refusal_ends_the_tunnel_even_after_registration() {
    for roads in [&[TUNNEL][..], &[PAIR, TUNNEL]] {
        let (start, lines) = start(roads);
        start.change(TUNNEL, true, "registered");
        start.tunnel_ended("credentials refused");
        start.change(TUNNEL, true, "stale registration");
        assert!(start.roads().each[TUNNEL].ended);
        assert!(!start.roads().each[TUNNEL].up);
        assert!(!said(&lines).iter().any(|l| l == "stale registration"));
        assert!(start.end.borrow().is_none());
    }
}

#[tokio::test(start_paused = true)]
async fn a_server_wait_longer_than_the_round_survives() {
    let began = Instant::now();
    Pause::default().wait_at_least(SECOND * 3600).await;
    assert_eq!(began.elapsed(), SECOND * 3600);
}

/// Twenty independent nodes in a shared egress. Record the time of every
/// attempted login, including time zero, and check every sliding window.
#[tokio::test(start_paused = true)]
async fn twenty_nodes_retry_within_the_server_budgets() {
    let login = crate::node_derp::least_wait(None);
    for (name, floor, window, limit) in [(DERP, login, 300, 40), (PAIR, LOAD, 60, 59)] {
        for old in [true, false] {
            let began = Instant::now();
            let day = SECOND * 86400;
            let mut tasks = Vec::new();
            for _ in 0..20 {
                tasks.push(tokio::spawn(async move {
                    let mut dials = Vec::new();
                    let (start, _) = start(&[PAIR, DERP]);
                    start.change(if name == DERP { PAIR } else { DERP }, true, "online");
                    if name == PAIR {
                        let say = start.pair_lines("test", false);
                        let inner = async {
                            let mut retry = 0;
                            while began.elapsed() < day {
                                dials.push(began.elapsed());
                                say(format!("{BUSY}; connecting again in 1.0 s"));
                                retry += 1;
                                tokio::time::sleep(pod_core::backoff::backoff(retry)).await;
                            }
                        };
                        if old {
                            inner.await;
                        } else {
                            start.pace_pair(inner, std::future::pending()).await;
                        }
                    } else if old {
                        let mut wait = SECOND * 2;
                        while began.elapsed() < day {
                            dials.push(began.elapsed());
                            tokio::time::sleep(wait).await;
                            wait = (wait * 2).min(SECOND * 300);
                        }
                    } else {
                        let dial = || {
                            let elapsed = began.elapsed();
                            if elapsed < day {
                                dials.push(elapsed);
                            }
                            std::future::ready((elapsed >= day).then_some(()).ok_or_else(|| (miss().0, floor)))
                        };
                        start.acquire(DERP, dial).await;
                    }
                    dials
                }));
            }
            let mut times = Vec::new();
            for task in tasks {
                times.extend(task.await.unwrap());
            }
            times.sort_unstable();
            let minute = times.partition_point(|t| *t < SECOND * 60);
            let peak = times
                .iter()
                .enumerate()
                .map(|(i, t)| times.partition_point(|s| *s < *t + SECOND * window) - i)
                .max()
                .unwrap();
            eprintln!("{name} old={old} minute={minute} day={} peak={peak}", times.len());
            if old {
                if name == DERP {
                    assert_eq!((minute, times.len()), (100, 5900));
                }
                assert!(peak > limit);
            } else {
                assert!(peak <= limit, "{peak} in {window} seconds");
                assert!(times[20] < times[39], "the first retries were synchronized");
            }
        }
    }
}

/// The words that pod-ws writes for a refused upgrade, and those of a failure
/// that this address's dials did not cause.
#[test]
fn only_a_server_s_own_429_is_its_limit() {
    let refused = |rest: &str| format!("the relay refused the session: HTTP {rest}");
    for (words, busy) in [
        (BUSY.to_string(), true),
        (refused("503"), false),
        (refused("503: HTTP 429"), false),
        (refused("502"), false),
        (refused("401: HTTP 429"), false),
        (refused("4290"), false),
        ("the proxy answered CONNECT with HTTP 503".to_string(), false),
        ("connection refused".to_string(), false),
    ] {
        assert_eq!(over_its_limit(&words), busy, "{words}");
    }
}

/// The pair's road back after an outage: a host whose network came late, or a
/// relay that starts again, has it at the runner's own pace, never the minute
/// of a relay that refuses for load, and that one never more than two.
#[tokio::test(start_paused = true)]
async fn only_a_relay_that_refuses_for_load_holds_up_the_pair() {
    for (why, least, most) in [
        ("the node could not connect to the relay (network is unreachable)", 1, 1),
        ("the relay still holds the node's lost socket (409); connecting again, for 60 s more", 1, 1),
        (BUSY, 60, 120),
    ] {
        let (start, _) = start(&[PAIR, DERP]);
        let say = start.pair_lines("test", false);
        say("online: the relay takes this pair's sessions".into());
        let inner = async {
            // Long enough for a wait that would grow with each try.
            for _ in 0..20 {
                let at = Instant::now();
                say(why.into());
                tokio::time::sleep(SECOND).await;
                let waited = at.elapsed().as_secs();
                assert!((least..=most).contains(&waited), "{waited} s after {why}");
            }
        };
        start.pace_pair(inner, std::future::pending()).await;
    }
}

/// A relay that starts again answers `503` for some seconds: the pair is back
/// at its runner's pace. One that says so for a minute is left alone.
#[tokio::test(start_paused = true)]
async fn a_short_503_keeps_the_pair_s_own_pace_and_a_long_one_does_not() {
    let (start, _) = start(&[PAIR, DERP]);
    let say = start.pair_lines("test", false);
    let full = BUSY.replace("429", "503");
    let inner = async {
        for outage in 0..2 {
            let began = Instant::now();
            loop {
                let (at, lasted) = (Instant::now(), began.elapsed());
                say(format!("{full}; connecting again in 10.0 s"));
                tokio::time::sleep(SECOND * 10).await;
                let waited = at.elapsed();
                if lasted >= LOAD {
                    assert!((LOAD..=LOAD * 2).contains(&waited), "{waited:?} in the outage {outage}");
                    break;
                }
                assert_eq!(waited, SECOND * 10, "{lasted:?} in the outage {outage}");
            }
            say("online: the relay takes this pair's sessions".into());
        }
    };
    start.pace_pair(inner, std::future::pending()).await;
}

/// A road that waits its five minutes is tried within the pair's pace once no
/// road stands, and from the start where none does: after an upgrade in place
/// in an outage, nobody else brings the node back. A server's own wait holds.
#[tokio::test(start_paused = true)]
async fn a_road_that_waits_is_tried_soon_once_no_other_stands() {
    for (stands, minimum, least, most) in
        [(true, 0, 22, 50), (false, 0, 22, 45), (true, 30, 30, 50), (false, 30, 30, 45), (false, 150, 150, 300)]
    {
        let (start, _) = start(&[PAIR, DERP]);
        let mut pause = Pause::default();
        while pause.0 < SECOND * 300 {
            pause.next(Duration::ZERO);
        }
        let began = Instant::now();
        let gone = async {
            if stands {
                start.change(PAIR, true, "online");
                tokio::time::sleep(SECOND * 5).await;
                start.change(PAIR, false, "its relay went");
            }
        };
        tokio::join!(start.wait(&mut pause, SECOND * minimum), gone);
        let waited = began.elapsed();
        assert!((SECOND * least..=SECOND * most).contains(&waited), "{stands} {minimum}: {waited:?}");
    }
}

/// serve NAME's pair refused and its tunnel too, with no road that ever
/// stood: 69, so that a supervisor starts it again, and not the 0 of a stop.
#[test]
fn a_start_whose_two_roads_ended_for_good_is_refused() {
    for stood in [false, true] {
        let (start, _) = start(&[PAIR, TUNNEL]);
        if stood {
            start.change(PAIR, true, "online");
        }
        start.tunnel_ended("the token is unknown");
        start.pair_ended("lab", Exit::Forbidden(String::new()));
        assert_eq!(start.ended().err().map(|refusal| refusal.code), (!stood).then_some(69));
    }
}

/// A road that moves with no loss between says its new place, once.
#[test]
fn a_move_of_a_road_that_stands_is_said() {
    let (start, lines) = start(&[DERP]);
    for line in ["online at a", "online at b", "online at b", "online at a"] {
        start.change(DERP, true, line);
    }
    assert_eq!(said(&lines), ["ready: derp online", "online at a", "online at b", "online at a"]);
}

/// The start after an upgrade in place holds the sessions of a node that no
/// outage ended: it stays, and its roads are tried again.
#[tokio::test(start_paused = true)]
async fn a_start_that_holds_a_node_s_sessions_outlives_an_outage() {
    let (mut start, _) = start(&[PAIR, DERP]);
    start.goes_on = true;
    start.failed(DERP, 69, "no server");
    assert_eq!(end(&start).await, None);
    start.change(DERP, true, "online at derp");
    assert!(start.roads().ready);
}

/// The last fallbacks wait for a client: their silence is no road that is down.
#[test]
fn a_fallback_with_no_session_is_in_no_line_of_the_start() {
    let (start, lines) = start(&[PAIR, "transit", "croc"]);
    start.change(PAIR, true, "online");
    assert_eq!(said(&lines), ["ready: pair online", "online"]);
}

/// Only a server that was asked for a login, or that is overloaded, is left
/// alone; a network that is away is no server's load.
#[test]
fn a_sweep_waits_by_what_its_servers_answered() {
    for (missed, secs) in [
        (None, 150),
        (Some("a:443 answered /derp/probe with HTTP 503"), 60),
        (Some("a:443 answered /derp/probe with HTTP 429"), 60),
        (Some("a:443 answered /derp/probe with HTTP 404"), 0),
        (Some("could not connect: network is unreachable"), 0),
    ] {
        assert_eq!(crate::node_derp::least_wait(missed), SECOND * secs, "{missed:?}");
    }
}

/// A pair beside a tunnel, started before the network is there, waits for it; it ends with 69 only where both ended.
#[test]
fn a_node_that_waits_ends_only_with_its_last_road() {
    for waits in [false, true] {
        let start = Start::new(Arc::new(|_| {}), &[(PAIR, true), (TUNNEL, true)]).waiting(waits);
        start.failed(PAIR, 69, "no answer");
        start.tunnel_limit();
        assert_eq!(start.end.borrow().is_some(), !waits, "waits {waits}");
        // The caller asks once no road is left to try.
        assert_eq!(start.ended().unwrap_err().code, 69);
    }
    let start = Start::new(Arc::new(|_| {}), &[(PAIR, true), (TUNNEL, true)]).waiting(true);
    start.failed(PAIR, 69, "no answer");
    start.change(TUNNEL, true, "online");
    assert!(start.ended().is_ok(), "one that served gives no failure");
}
