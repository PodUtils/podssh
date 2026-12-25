//! The rules of a link with fallbacks.

use super::script::{millis, places, secs, Machine, Plan, Rig};
use super::*;

const UP: Plan = Plan::Up(millis(100));
const LOST: Plan = Plan::Fails(Duration::ZERO, Kind::Retry, "dial_failed");
const REFUSED: Plan = Plan::Fails(Duration::ZERO, Kind::Refused, "login_refused");

#[tokio::test(start_paused = true)]
async fn every_third_failure_of_a_way_tries_the_next() {
    let rig = Rig::new(Machine::new(vec![LOST, LOST, LOST]));
    tokio::time::sleep(secs(30)).await;
    let ways = rig.machine.ways();
    assert_eq!(ways[..12], [0, 0, 0, 1, 1, 1, 2, 2, 2, 0, 0, 0]);
    rig.machine.lock().usual[1] = UP;
    let wire = rig.current().await;
    assert_eq!((wire.way, rig.state().way), (1, 1));
}

/// A way that refused is passed over for five minutes; the machine is
/// refused only when each way refused.
#[tokio::test(start_paused = true)]
async fn a_refusal_of_one_way_tries_the_next_and_of_each_way_ends_the_wait() {
    let rig = Rig::new(Machine::new(vec![REFUSED, LOST]));
    tokio::time::sleep(secs(200)).await;
    let ways = rig.machine.ways();
    assert_eq!((ways[0], ways[1..].iter().all(|w| *w == 1)), (0, true), "{ways:?}");
    assert_eq!(rig.state().phase, Phase::Down);

    let rig = Rig::new(Machine::new(vec![REFUSED, REFUSED]));
    let started = Instant::now();
    assert_eq!(rig.within(secs(100)).await.err().unwrap().kind, Kind::Refused);
    assert!(started.elapsed() < secs(1) && rig.machine.ways() == [0, 1]);
    tokio::time::sleep(secs(290)).await;
    assert_eq!(rig.machine.ways(), [0, 1]);
    tokio::time::sleep(secs(100)).await;
    assert_eq!(rig.machine.ways(), [0, 1, 0, 1]);
}

/// On a fallback the first way is tried after 2 minutes, then 4, 8, 16 and
/// 30; new work moves back to it, old work stays.
#[tokio::test(start_paused = true)]
async fn new_work_goes_back_to_the_first_way_and_old_work_stays() {
    let rig = Rig::with(Machine::new(vec![LOST, UP]), places(4), |_| {});
    let old = rig.current().await;
    assert_eq!(old.way, 1);
    old.begin();
    let up = Instant::now();
    tokio::time::sleep(secs(3 * 3600)).await;
    let tries: Vec<f64> = {
        let facts = rig.machine.lock();
        let back = facts.dials.iter().filter(|d| d.0 > up && d.1 == 0);
        let times: Vec<Instant> = std::iter::once(up).chain(back.map(|d| d.0)).collect();
        times.windows(2).map(|two| (two[1] - two[0]).as_secs_f64() / 60.0).collect()
    };
    for (took, wanted) in tries.iter().zip([2.0, 4.0, 8.0, 16.0, 30.0, 30.0]) {
        assert!((wanted..=wanted * 1.21).contains(took), "{tries:?}");
    }
    assert!(tries.len() >= 6);
    let state = rig.state();
    assert_eq!((state.phase, state.way, state.failed_tries, state.drops), (Phase::Up, 1, 0, 0));

    rig.machine.lock().usual[0] = UP;
    rig.link.kick();
    rig.until("back on the first way", |s| s.way == 0).await;
    let new = rig.current().await;
    assert_eq!((new.way, old.ended(), rig.state().connections), (0, None, 2));
    old.finish();
    rig.until("alone", |s| s.connections == 1).await;
    assert!(old.ended().is_some() && new.ended().is_none());
    tokio::time::sleep(secs(3600)).await;
    assert_eq!(rig.machine.open(), 1);
}
