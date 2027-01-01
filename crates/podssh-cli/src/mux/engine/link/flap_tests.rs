//! A connection that stalls again and again while it has work, as the way of
//! one machine did for hours on 31 December 2026, and a way whose program
//! lives through a stall of minutes.

use super::script::*;
use super::*;

const UP: Plan = Plan::Up(millis(3700));

/// The generations that new work got, each where it changed.
struct Turns(Vec<u64>);

impl Turns {
    fn see(&mut self, rig: &Rig) {
        let now = rig.state();
        if now.phase == Phase::Up && self.0.last() != Some(&now.generation) {
            self.0.push(now.generation);
        }
    }
}

/// `wires` stall for 9 s in each half a minute, for ten minutes.
async fn stalls(rig: &Rig, wires: &[&Arc<Wire>]) -> Turns {
    let mut turns = Turns(Vec::new());
    for step in 0..1200u32 {
        let well = step % 60 >= 18;
        wires.iter().filter(|wire| wire.answering() != well).for_each(|wire| wire.answer(well));
        turns.see(rig);
        tokio::time::sleep(millis(500)).await;
    }
    turns
}

/// The first stall is forgiven: the work is there, and one connection is
/// enough. After the second one new work stays on the healthy connection, and
/// the sick one only finishes what it has: no login for each stall, and no
/// tunnel that moves each time.
#[tokio::test(start_paused = true)]
async fn a_connection_that_stalls_again_and_again_gets_no_new_work() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let sick = rig.current().await;
    sick.begin();
    let turns = stalls(&rig, &[&sick]).await;
    assert_eq!(turns.0, [1, 2, 1, 3], "the connections that new work got");
    assert_eq!(rig.machine.dials(), 3);
    assert_eq!(sick.ended(), None, "its work goes on");
    assert!(!Arc::ptr_eq(&rig.current().await, &sick));
    sick.answer(true);
    sick.finish();
    tokio::time::sleep(secs(5)).await;
    assert!(sick.ended().is_some() && rig.machine.open() == 1, "it leaves once it is idle");
}

/// One whose stalls are long ago counts as healthy again.
#[tokio::test(start_paused = true)]
async fn two_stalls_an_hour_apart_make_no_sick_connection() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let old = rig.current().await;
    old.begin();
    for _ in 0..5 {
        old.answer(false);
        tokio::time::sleep(secs(8)).await;
        old.answer(true);
        tokio::time::sleep(secs(3600)).await;
        assert!(Arc::ptr_eq(&rig.current().await, &old));
    }
    assert_eq!(rig.machine.open(), 1);
}

/// The whole line stalls, so both connections do: new work stays where it is,
/// and two connections do not take turns.
#[tokio::test(start_paused = true)]
async fn on_a_line_that_stalls_for_all_two_connections_take_no_turns() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let first = rig.current().await;
    first.begin();
    first.answer(false);
    rig.until("replaced", |s| s.generation == 2).await;
    let second = rig.machine.wire(1);
    second.begin();
    let turns = stalls(&rig, &[&first, &second]).await;
    assert!(turns.0.len() <= 4, "{:?}", turns.0);
    assert!(rig.machine.dials() <= 3, "{} dials", rig.machine.dials());
}

/// A program is the way, and it lives: nobody here knows whether its line
/// comes back, so what runs on it waits for minutes, whoever else answers, and
/// takes no place of the next connections. The limit of a silence holds.
#[tokio::test(start_paused = true)]
async fn a_way_whose_program_lives_keeps_its_work_through_minutes() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let mut old = Vec::new();
    for generation in 1..=3 {
        let wire = rig.current().await;
        wire.resumes.store(true, std::sync::atomic::Ordering::SeqCst);
        wire.begin();
        wire.answer(false);
        old.push(wire);
        rig.until("replaced", |s| s.generation == generation + 1).await;
        tokio::time::sleep(secs(20)).await;
    }
    tokio::time::sleep(secs(300)).await;
    assert!(old.iter().all(|wire| wire.ended().is_none()), "a stall of five minutes cost a pause only");
    old[1].answer(true);
    tokio::time::sleep(secs(300)).await;
    let ended: Vec<bool> = old.iter().map(|wire| wire.ended().is_some()).collect();
    assert_eq!(ended, [true, false, true], "ten minutes of silence end it");
}
