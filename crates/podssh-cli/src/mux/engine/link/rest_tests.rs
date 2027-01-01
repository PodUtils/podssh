//! A link that holds nothing on purpose, on paused time: the end of its
//! machine's time, also after a sleep, and a connection that nobody uses.

use super::script::{millis, places, secs, Machine, Plan, Rig};
use super::*;

const UP: Plan = Plan::Up(millis(100));

fn rig(machine: Arc<Machine>, set: impl FnOnce(&mut Settings)) -> Rig {
    Rig::with(machine, places(4), set)
}

fn idle(after: u64) -> Rig {
    rig(Machine::new(vec![UP]), |s| s.idle_limit = secs(after))
}

/// The settings of `rig` with other limits, its clock kept.
fn settings(rig: &Rig, idle_limit: u64, valid_until: Option<i64>) -> Settings {
    let wall = rig.link.wall.clone();
    Settings { seed: 1, wall, idle_limit: secs(idle_limit), valid_until, ..Settings::new("box1") }
}

/// The time ends under a command: that goes to its end, its connection then
/// closes, and nothing is dialed until there is more time.
#[tokio::test(start_paused = true)]
async fn after_the_end_of_the_time_work_ends_and_nothing_is_dialed() {
    for sleeps in [false, true] {
        let rig = rig(Machine::new(vec![UP]), |s| s.valid_until = Some(100));
        let wire = rig.current().await;
        wire.begin();
        if sleeps {
            // No timer ran on while the PC slept.
            *rig.slept.lock().unwrap() = secs(5000);
            rig.link.woke();
        }
        let took = rig.until("expired", |s| s.phase == Phase::Expired).await;
        assert!(took <= secs(100), "{took:?}");
        tokio::time::sleep(secs(300)).await;
        assert!(wire.ended().is_none(), "the command runs");
        let refused = rig.within(secs(5)).await.err().unwrap();
        assert_eq!((refused.code, refused.kind), ("expired", Kind::Refused));
        wire.finish();
        assert!(rig.until("closed", |s| s.connections == 0).await <= secs(3));
        rig.link.want();
        tokio::time::sleep(secs(3000)).await;
        assert_eq!(rig.machine.dials(), 1);
        rig.link.set(settings(&rig, 0, None));
        rig.until("up with more time", State::connected).await;
        assert_eq!(rig.machine.dials(), 2);
    }
}

/// A dial that runs as the time ends gives no connection.
#[tokio::test(start_paused = true)]
async fn a_dial_ends_with_the_time() {
    let rig = rig(Machine::new(vec![Plan::Hangs]), |s| s.valid_until = Some(7));
    rig.until("expired", |s| s.phase == Phase::Expired).await;
    assert_eq!((rig.machine.dialing.load(Ordering::SeqCst), rig.state().retry_at), (0, None));
}

/// A machine is often gone with its time: the limit of its silence holds for
/// what still ran there.
#[tokio::test(start_paused = true)]
async fn a_machine_that_is_gone_after_its_time_keeps_no_command_for_ever() {
    let rig = rig(Machine::new(vec![UP]), |s| (s.valid_until, s.silent_limit) = (Some(50), secs(60)));
    let wire = rig.current().await;
    wire.begin();
    wire.answer(false);
    rig.until("the connection is given up", |s| s.phase == Phase::Expired && s.connections == 0).await;
    assert!(wire.ended().is_some());
}

/// The clock of the PC is set ahead with no sleep: the end is seen soon.
#[tokio::test(start_paused = true)]
async fn a_clock_that_jumps_is_seen() {
    let rig = rig(Machine::new(vec![UP]), |s| s.valid_until = Some(1_000_000));
    rig.current().await;
    *rig.slept.lock().unwrap() = secs(1_000_000);
    assert!(rig.until("expired", |s| s.phase == Phase::Expired).await <= secs(31));
}

#[tokio::test(start_paused = true)]
async fn a_connection_that_nobody_uses_goes_and_the_next_command_has_one() {
    let rig = idle(60);
    let wire = rig.current().await;
    let took = rig.until("idle", |s| s.phase == Phase::Idle).await;
    assert!(took >= secs(60) && took <= secs(75), "{took:?}");
    rig.until("closed", |s| s.connections == 0).await;
    assert!(wire.ended().is_some());
    tokio::time::sleep(secs(5000)).await;
    assert_eq!((rig.machine.dials(), rig.state().retry_at), (1, None), "nobody asked for one");
    // More time, and the same limit: no use.
    rig.link.set(settings(&rig, 60, Some(1_000_000)));
    tokio::time::sleep(secs(100)).await;
    assert_eq!(rig.machine.dials(), 1, "a setting wakes nobody");
    let asked = Instant::now();
    rig.current().await;
    assert_eq!((asked.elapsed(), rig.machine.dials()), (millis(100), 2));
}

/// Work, a client that waits or speaks SSH, a far listener and a standing
/// tunnel are use; the limit counts from their end.
#[tokio::test(start_paused = true)]
async fn what_uses_it_keeps_it() {
    let rig = idle(60);
    let wire = rig.current().await;
    let stays = async |what: &str| {
        tokio::time::sleep(secs(1000)).await;
        assert!(wire.ended().is_none() && rig.state().phase == Phase::Up, "{what}");
    };
    wire.begin();
    stays("a command").await;
    let using = rig.link.using();
    wire.finish();
    stays("a client that speaks SSH").await;
    wire.listens.store(true, Ordering::SeqCst);
    drop(using);
    stays("a far listener").await;
    rig.link.stands(true);
    wire.listens.store(false, Ordering::SeqCst);
    stays("a standing tunnel").await;
    rig.link.stands(false);
    tokio::time::sleep(secs(59)).await;
    assert!(wire.ended().is_none(), "its last use ended 59 s ago");
    rig.until("idle", |s| s.phase == Phase::Idle).await;
    rig.link.stands(true);
    rig.until("a tunnel wants it", State::connected).await;
    // Short commands between the looks.
    rig.link.stands(false);
    for _ in 0..100 {
        tokio::time::sleep(secs(50)).await;
        rig.current().await;
    }
    assert_eq!(rig.machine.dials(), 2);
}

/// A machine that is away is not dialed for ever for nobody.
#[tokio::test(start_paused = true)]
async fn a_machine_that_fails_is_left_alone_when_nobody_wants_it() {
    let lost = Plan::Fails(Duration::ZERO, Kind::Retry, "dial_failed");
    let rig = rig(Machine::new(vec![lost]), |s| s.idle_limit = secs(60));
    let waits = rig.within(secs(200));
    assert!(waits.await.is_err() && rig.machine.dials() > 10, "a client that waits is use");
    rig.until("idle", |s| s.phase == Phase::Idle).await;
    let dials = rig.machine.dials();
    assert_eq!(rig.state().reason_code, Some("dial_failed"), "the last trouble stays to be read");
    tokio::time::sleep(secs(5000)).await;
    assert_eq!(rig.machine.dials(), dials);
}

/// The limits cost a link at rest a look now and then, not one each second.
#[tokio::test(start_paused = true)]
async fn the_limits_wake_a_link_seldom() {
    let rig = rig(Machine::new(vec![UP]), |s| (s.idle_limit, s.valid_until) = (secs(100_000), Some(1_000_000)));
    let wire = rig.current().await;
    tokio::time::sleep(secs(400)).await;
    wire.looks.store(0, Ordering::SeqCst);
    tokio::time::sleep(secs(1000)).await;
    let looked = wire.looks.load(Ordering::SeqCst);
    assert!(looked <= 140 * 8, "{looked} looks in 1000 s");
}
