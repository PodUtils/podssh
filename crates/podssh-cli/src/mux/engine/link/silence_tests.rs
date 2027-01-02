//! The rules of a connection that gives no answer: when it is silent, what
//! goes on beside it, and what ends it.

use super::script::{millis, places, secs, End, Machine, Plan, Rig, WALL};
use super::*;

const UP: Plan = Plan::Up(millis(100));

/// A connection is asked after 10 s, one with work or with a far listener
/// after 3 s, one that somebody just used after 1.5 s, and the machine is
/// silent 2 s later, counted from the question. A
/// listener is no work: the silent connection with nothing else ends once
/// another one serves.
#[tokio::test(start_paused = true)]
async fn silence_begins_with_the_first_late_answer() {
    for (used, work, listens, asked) in
        [(false, 0, false, 10_000), (true, 0, false, 1500), (false, 1, false, 3000), (false, 0, true, 3000)]
    {
        let rig = Rig::new(Machine::new(vec![Plan::Hangs]));
        rig.machine.then([UP]);
        let started = Instant::now();
        rig.until("up", State::connected).await;
        let wire = if used { rig.current().await } else { rig.machine.wire(0) };
        (0..work).for_each(|_| wire.begin());
        wire.listens.store(listens, std::sync::atomic::Ordering::SeqCst);
        wire.answer(false);
        let up = millis(100);
        // A tick after the work came can be what sees it.
        let took = rig.until("silent", |s| s.phase == Phase::Silent).await;
        assert!((millis(asked + 2000)..=millis(asked + 3000)).contains(&took), "{work}: {took:?}");
        let state = rig.state();
        let since = state.silent_since.unwrap().duration_since(WALL).unwrap();
        assert_eq!(since + secs(2), started.elapsed());
        assert_eq!((state.since, state.reason_code), (Some(WALL + up), Some("machine_silent")));
        assert!(state.connected() && wire.ended().is_none());
        tokio::time::sleep(millis(1)).await;
        assert_eq!(rig.machine.dials(), 2, "one replacement is dialed at once");
    }
}

/// The way stands still at a hundred moments after a command, and the next
/// command comes 2 to 15 s later: each waits for the connection that works. In
/// the same time nobody waits where the machine answers.
#[tokio::test(start_paused = true)]
async fn a_command_shortly_after_the_way_stood_still_is_not_sent_into_it() {
    let mut lost = 0;
    for moment in 0..100 {
        let rig = Rig::new(Machine::new(vec![UP]));
        let old = rig.current().await;
        for _ in 0..moment {
            tokio::time::sleep(millis(103)).await;
            let asked = Instant::now();
            assert!(Arc::ptr_eq(&rig.current().await, &old) && asked.elapsed().is_zero(), "a wait for nothing");
        }
        old.answer(false);
        tokio::time::sleep(millis(2000 + 131 * moment)).await;
        lost += usize::from(Arc::ptr_eq(&rig.current().await, &old));
    }
    assert_eq!(lost, 0, "went into the dead connection");
}

/// On a connection that nobody used for long a command waits for one answer,
/// for no more, and is not sent where none comes.
#[tokio::test(start_paused = true)]
async fn a_command_after_a_long_quiet_waits_for_one_answer() {
    for (idle, answers) in [(70, true), (3600, true), (70, false), (3600, false)] {
        for moment in 0..30 {
            let rig = Rig::new(Machine::new(vec![UP]));
            let old = rig.current().await;
            tokio::time::sleep(secs(idle) + millis(337 * moment)).await;
            let quiet = Instant::now() - old.last_heard();
            old.answer(answers);
            // With the way gone since the last byte, or a little longer.
            let more = if answers { Duration::ZERO } else { secs(2).saturating_sub(quiet) };
            tokio::time::sleep(more).await;
            let came = Instant::now();
            let now = rig.current().await;
            assert_eq!(Arc::ptr_eq(&now, &old), answers, "{idle} {moment}");
            // The question takes 40 ms, and a look comes each 20 ms.
            let most = if answers { millis(80) } else { millis(2500) };
            assert!(came.elapsed() <= most, "{idle} {moment}: {:?}", came.elapsed());
        }
    }
}

/// An answer that is only late lets the held command go on the connection
/// that it came on, and no new one is dialed.
#[tokio::test(start_paused = true)]
async fn a_late_answer_lets_the_held_command_go() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let wire = rig.current().await;
    // The second question goes out 1.5 s after the answer to the first.
    let probes = || wire.probes.load(std::sync::atomic::Ordering::SeqCst);
    let first = probes();
    while probes() < first + 2 {
        tokio::time::sleep(millis(10)).await;
    }
    wire.answer(false);
    tokio::time::sleep(millis(1200)).await;
    let came = Instant::now();
    let (again, ()) = tokio::join!(rig.current(), async {
        tokio::time::sleep(millis(500)).await;
        wire.answer(true);
    });
    let waited = came.elapsed();
    assert!(Arc::ptr_eq(&again, &wire) && (millis(500)..millis(560)).contains(&waited), "{waited:?}");
    assert_eq!((rig.machine.dials(), rig.state().phase), (1, Phase::Up));
}
#[tokio::test(start_paused = true)]
async fn a_silent_connection_with_only_a_far_listener_ends_once_another_serves() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let wire = rig.current().await;
    wire.listens.store(true, std::sync::atomic::Ordering::SeqCst);
    wire.answer(false);
    rig.until("the old one ended", |s| s.generation == 2 && s.connections == 1).await;
    assert!(wire.ended().is_some());
}

#[tokio::test(start_paused = true)]
async fn output_that_comes_is_an_answer_and_a_slow_reply_is_none_of_silence() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let wire = rig.current().await;
    wire.begin();
    wire.answer(false);
    for _ in 0..100 {
        wire.hear();
        tokio::time::sleep(millis(1500)).await;
        assert_eq!(rig.state().phase, Phase::Up);
    }
    assert_eq!(rig.machine.dials(), 1);
}

/// The old connection keeps its work through a silence, and the replacement
/// takes the new work; who stays when both answer depends on the work.
#[tokio::test(start_paused = true)]
async fn after_a_silence_no_work_moves_and_the_idle_connection_leaves() {
    for (new_work, answers_again) in [(false, true), (true, true), (true, false)] {
        let rig = Rig::new(Machine::new(vec![UP]));
        let old = rig.current().await;
        old.begin();
        old.answer(false);
        rig.until("replaced", |s| s.generation == 2).await;
        assert_eq!((rig.state().phase, rig.state().silent_since), (Phase::Up, None));
        assert_eq!(rig.state().connections, 2);
        let new = rig.current().await;
        assert!(!Arc::ptr_eq(&old, &new) && old.ended().is_none());
        if new_work {
            new.begin();
        }
        tokio::time::sleep(secs(8)).await;
        assert_eq!((old.ended(), new.ended(), rig.machine.dials()), (None, None, 2));
        old.answer(answers_again);
        tokio::time::sleep(secs(20)).await;
        let stays = if new_work { &new } else { &old };
        assert!(Arc::ptr_eq(&rig.current().await, stays));
        assert_eq!(rig.state().connections, if new_work { 2 } else { 1 });
        assert_eq!(new.ended().is_some(), !new_work);
        old.finish();
        tokio::time::sleep(secs(5)).await;
        assert_eq!(old.ended().is_some(), new_work, "the old one leaves when its work ended");
        assert_eq!((rig.machine.open(), rig.state().drops), (1, 0));
    }
}

#[tokio::test(start_paused = true)]
async fn a_silent_connection_ends_at_its_limit_and_never_with_none() {
    for (limit, ends) in [(600, true), (30, true), (0, false)] {
        let rig = Rig::with(Machine::new(vec![UP]), places(4), |s| {
            (s.silent_limit, s.gone_after) = (secs(limit), Duration::ZERO);
        });
        let old = rig.current().await;
        old.begin();
        old.answer(false);
        rig.until("replaced", |s| s.generation == 2).await;
        tokio::time::sleep(secs(limit.max(10) - 10)).await;
        assert_eq!(old.ended(), None, "{limit}");
        tokio::time::sleep(if ends { secs(15) } else { secs(100_000) }).await;
        match old.ended() {
            Some(End::Link { work: 1, quiet }) if ends => assert!(quiet >= secs(limit), "{quiet:?}"),
            None if !ends => {}
            other => panic!("{limit}: {other:?}"),
        }
        assert_eq!(rig.state().drops, u64::from(ends));
    }
}

/// A replacement that answers while the old connection does not proves that
/// the old one is gone, after 30 s, or after as long as the silence was before
/// the replacement: TCP can need that long to find its way back.
#[tokio::test(start_paused = true)]
async fn a_replacement_that_answers_proves_that_the_silent_one_is_gone() {
    // How long the dials take, and how long after the replacement came up the
    // old connection ends or answers again.
    for (dial, ends) in [(1, 30), (20, 30), (45, 45), (100, 100), (200, 130)] {
        for answers_in_time in [false, true] {
            let rig = Rig::new(Machine::new(vec![Plan::Up(secs(dial))]));
            rig.machine.then([UP]);
            let old = rig.current().await;
            old.begin();
            old.answer(false);
            rig.until("replaced", |s| s.generation == 2).await;
            tokio::time::sleep(secs(ends - 2)).await;
            assert_eq!(old.ended(), None, "{dial}: too soon");
            old.answer(answers_in_time);
            tokio::time::sleep(secs(6)).await;
            let ended = matches!(old.ended(), Some(End::Link { work: 1, .. }));
            assert_eq!((ended, rig.state().drops), (!answers_in_time, u64::from(!answers_in_time)), "{dial}");
        }
    }
    // The replacement stands still as well, or for a moment: no proof.
    let rig = Rig::new(Machine::new(vec![UP]));
    let old = rig.current().await;
    old.begin();
    old.answer(false);
    rig.until("replaced", |s| s.generation == 2).await;
    let new = rig.current().await;
    new.begin();
    for _ in 0..20 {
        tokio::time::sleep(secs(15)).await;
        new.answer(false);
        tokio::time::sleep(secs(8)).await;
        new.answer(true);
    }
    assert_eq!((old.ended(), new.ended()), (None, None));
}

/// A way that ends by itself where it broke is waited for, and it takes no
/// place: where the one beside it stands still too, a third serves.
#[tokio::test(start_paused = true)]
async fn a_way_that_lives_is_waited_for_and_keeps_nobody_out() {
    for answers_in_time in [true, false] {
        let rig = Rig::new(Machine::new(vec![UP]));
        let mut old = Vec::new();
        for generation in 1..=2 {
            let wire = rig.current().await;
            wire.resumes.store(true, std::sync::atomic::Ordering::SeqCst);
            wire.begin();
            wire.answer(false);
            old.push(wire);
            rig.until("replaced", |s| s.generation == generation + 1 && s.phase == Phase::Up).await;
            tokio::time::sleep(secs(30)).await;
        }
        // Much longer than another connection must answer, and within the limit.
        tokio::time::sleep(secs(480)).await;
        assert_eq!((old[0].ended(), old[1].ended(), rig.machine.dials()), (None, None, 3));
        old.iter().for_each(|wire| wire.answer(answers_in_time));
        tokio::time::sleep(secs(130)).await;
        let ended = old.iter().filter(|wire| wire.ended().is_some()).count();
        assert_eq!(ended, if answers_in_time { 0 } else { 2 });
    }
}

/// The whole machine stands still: the replacement fails, or logs in and is
/// silent too. The pauses grow, and two connections are the most.
#[tokio::test(start_paused = true)]
async fn a_machine_that_stands_still_meets_no_storm_of_dials() {
    let rig = Rig::with(Machine::new(vec![Plan::Fails(Duration::ZERO, Kind::Retry, "dial_failed")]), places(4), |s| {
        s.silent_limit = Duration::ZERO;
    });
    rig.machine.then([UP]);
    let old = rig.current().await;
    old.begin();
    old.answer(false);
    rig.until("silent", |s| s.phase == Phase::Silent).await;
    tokio::time::sleep(secs(600)).await;
    // 0, 0.5, 1, 1.5, then 2 s for 20 s, then a tenth of the time.
    let dials = rig.machine.dials() - 1;
    assert!((35..=60).contains(&dials), "{dials} dials in ten minutes");
    let state = rig.state();
    assert_eq!((state.phase, state.connections), (Phase::Silent, 1));
    assert!(state.waiting_reason.unwrap().contains("a second connection failed: dial_failed"));

    let rig = Rig::with(Machine::new(vec![UP]), places(4), |s| s.silent_limit = Duration::ZERO);
    rig.current().await.begin();
    let started = Instant::now();
    while started.elapsed() < secs(600) {
        for wire in &rig.machine.lock().conns {
            wire.answer(false);
        }
        assert!(rig.machine.open() <= 2);
        tokio::time::sleep(millis(50)).await;
    }
    let dials = rig.machine.dials();
    assert!((5..=55).contains(&dials), "{dials} dials in ten minutes");
    assert_eq!(rig.machine.wire(0).ended(), None, "the one with work stays");
    // It goes on when the machine does.
    rig.machine.wire(0).answer(true);
    tokio::time::sleep(secs(5)).await;
    assert!(Arc::ptr_eq(&rig.current().await, &rig.machine.wire(0)));
}
