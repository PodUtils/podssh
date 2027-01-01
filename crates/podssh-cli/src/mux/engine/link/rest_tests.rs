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
