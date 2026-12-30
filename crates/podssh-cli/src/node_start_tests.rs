//! The start of a node's roads on tokio's paused clock: no road is dialed.

use super::*;
use crate::node_health::DERP;
use tokio::time::Instant;

const SECOND: Duration = Duration::from_secs(1);

type Lines = Arc<Mutex<Vec<String>>>;

fn start(roads: &[&'static str]) -> (Start, Lines) {
    let lines = Lines::default();
    let sink = lines.clone();
    let asked: Vec<_> = roads.iter().map(|road| (*road, true)).collect();
    (Start::new(Arc::new(move |line| sink.lock().unwrap().push(line)), &asked), lines)
}

fn said(lines: &Lines) -> Vec<String> {
    std::mem::take(&mut *lines.lock().unwrap())
}

fn miss() -> Refusal {
    Refusal { code: 69, message: "no answer".into() }
}

/// The end of a node whose roads all failed; none while it stays, as a
/// day of the paused clock shows.
async fn end(start: &Start) -> Option<(i32, String)> {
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
    assert_eq!((at.elapsed().as_secs(), dials), (62, 6));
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
async fn a_road_that_is_away_for_a_day_costs_a_dial_each_five_minutes_and_one_line() {
    let (start, lines) = start(&[PAIR, DERP]);
    start.change(PAIR, true, "online");
    said(&lines);
    let mut dials = 0;
    let dial = || {
        dials += 1;
        std::future::ready(Err::<(), _>(miss()))
    };
    assert!(tokio::time::timeout(SECOND * 86_400, start.acquire(DERP, dial)).await.is_err());
    assert!((288..=300).contains(&dials), "{dials}");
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
