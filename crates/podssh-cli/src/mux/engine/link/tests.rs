//! The rules of a link on one way, each on paused time: losses, refusals,
//! silence, a sleep of the PC, a change and the hand-over.

use super::script::{millis, places, secs, End, Machine, Plan, Rig, WALL};
use super::*;

const UP: Plan = Plan::Up(millis(100));
const LOST: Plan = Plan::Fails(Duration::ZERO, Kind::Retry, "dial_failed");
const REFUSED: Plan = Plan::Fails(Duration::ZERO, Kind::Refused, "login_refused");

fn near(took: Duration, wanted: Duration) -> bool {
    took >= wanted && took <= wanted.mul_f64(1.2) + millis(1)
}

/// The pauses between the dials of `machine` from dial `from` on.
fn pauses(machine: &Machine, from: usize) -> Vec<Duration> {
    let facts = machine.lock();
    facts.dials[from..].windows(2).map(|two| two[1].0 - two[0].0).collect()
}

#[tokio::test(start_paused = true)]
async fn after_a_loss_it_dials_at_once_then_with_growing_pauses() {
    let rig = Rig::new(Machine::new(vec![LOST]));
    rig.machine.then([UP]);
    let wire = rig.current().await;
    tokio::time::sleep(secs(60)).await;
    let lost = Instant::now();
    wire.cut();
    tokio::time::sleep(secs(400)).await;
    let dials: Vec<Duration> = rig.machine.lock().dials[1..].iter().map(|d| d.0 - lost).collect();
    assert_eq!(dials[0], Duration::ZERO, "the first try waits for nothing");
    let pauses = pauses(&rig.machine, 1);
    for (pause, wanted) in pauses.iter().zip([500, 1000, 1500, 2000, 2000]) {
        assert!(near(*pause, millis(wanted)), "{pause:?}, not {wanted} ms: {pauses:?}");
    }
    for (at, pause) in dials.iter().zip(&pauses) {
        let wanted = match at.as_secs() {
            0..=5 => continue,
            6..=59 => secs(2),
            61..=299 => secs(5),
            301.. => secs(15),
            _ => continue,
        };
        assert!(near(*pause, wanted), "{pause:?} after {at:?}, not {wanted:?}");
    }
    let state = rig.state();
    assert_eq!((state.phase, state.drops, state.connections), (Phase::Down, 1, 0));
    assert_eq!((state.reason_code, state.dial_exit_code), (Some("dial_failed"), Some(75)));
    assert_eq!(state.failed_tries as usize, rig.machine.dials() - 1);
    assert!(state.retry_at.is_some() && state.since.is_none() && state.generation == 0);
}

#[tokio::test(start_paused = true)]
async fn a_server_that_ends_each_connection_is_not_dialed_without_a_pause() {
    let rig = Rig::new(Machine::new(vec![Plan::Up(Duration::ZERO)]));
    for n in 1..=30 {
        rig.until("up again", |s| s.generation == n).await;
        rig.current().await.cut();
    }
    let pauses = pauses(&rig.machine, 0);
    assert_eq!(pauses[0], Duration::ZERO, "the first loss waits for nothing");
    assert!(near(pauses[1], millis(500)) && near(pauses[10], secs(2)), "{pauses:?}");
}

#[tokio::test(start_paused = true)]
async fn a_kick_tries_now_and_a_refusal_waits_five_minutes() {
    let rig = Rig::new(Machine::new(vec![REFUSED]));
    let refused = rig.within(secs(100)).await.err().unwrap();
    assert_eq!((refused.code, refused.kind), ("login_refused", Kind::Refused));
    assert!(refused.text.contains("login_refused over way 0"), "{}", refused.text);
    let state = rig.state();
    assert_eq!((state.phase, state.dial_exit_code), (Phase::Refused, Some(77)));
    tokio::time::sleep(secs(1000)).await;
    let pauses = pauses(&rig.machine, 0);
    assert!(pauses.len() >= 2 && pauses.iter().all(|p| near(*p, secs(300))), "{pauses:?}");
    // A command that comes in between ends at once too.
    let started = Instant::now();
    assert!(rig.within(secs(100)).await.is_err());
    assert_eq!(started.elapsed(), Duration::ZERO);
    rig.machine.lock().usual = vec![UP];
    rig.link.kick();
    assert_eq!(rig.until("up", State::connected).await, millis(100));
}

#[tokio::test(start_paused = true)]
async fn a_wait_says_why_after_1500_ms_then_every_5_s_and_ends_at_its_deadline() {
    let rig = Rig::new(Machine::new(vec![Plan::Fails(secs(1), Kind::Retry, "dial_refused")]));
    let started = Instant::now();
    let late = rig.within(secs(12)).await.err().unwrap();
    assert_eq!(started.elapsed(), secs(12));
    assert_eq!((late.code, late.kind), ("dial_refused", Kind::Retry));
    let said = rig.said.lock().unwrap().clone();
    let begins: Vec<&str> = said.iter().filter_map(|s| s.split(": ").next()).collect();
    assert_eq!(begins, ["waiting for box1, 1 s", "waiting for box1, 6 s", "waiting for box1, 11 s"]);
    assert!(said.iter().all(|s| s.contains("dial_refused over way 0")), "{said:?}");
}

#[tokio::test(start_paused = true)]
async fn a_wait_for_a_place_is_said_and_the_place_is_held_for_the_whole_dial() {
    let slots = places(1);
    let other = slots.take().await;
    let rig = Rig::with(Machine::new(vec![Plan::Up(secs(20))]), slots.clone(), |_| {});
    tokio::time::sleep(secs(30)).await;
    let state = rig.state();
    assert_eq!((state.phase, state.reason_code), (Phase::Connecting, Some("dial_queued")));
    assert_eq!(rig.machine.dials(), 0);
    drop(other);
    tokio::time::sleep(secs(10)).await;
    assert_eq!((rig.machine.dials(), slots.0.available_permits()), (1, 0));
    assert_ne!(rig.state().reason_code, Some("dial_queued"));
    rig.until("up", State::connected).await;
    tokio::task::yield_now().await;
    assert_eq!(slots.0.available_permits(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_dial_that_runs_is_kept_whatever_is_wished_and_ends_at_its_limit() {
    let rig = Rig::new(Machine::new(vec![Plan::Up(secs(100))]));
    for _ in 0..9 {
        tokio::time::sleep(secs(10)).await;
        rig.link.kick();
        rig.link.woke();
        assert!(rig.within(secs(1)).await.is_err());
    }
    assert_eq!(rig.until("up", State::connected).await, secs(1));
    assert_eq!(rig.machine.dials(), 1);
    assert_eq!(rig.state().dial_ms, Some(100_000));

    let rig = Rig::new(Machine::new(vec![Plan::Hangs]));
    let took = rig.until("late", |s| s.failed_tries == 1).await;
    assert_eq!((took, rig.state().reason_code), (secs(240), Some("dial_timeout")));
    let rig = Rig::with(Machine::new(vec![Plan::Hangs]), places(4), |s| s.dial_limit = Duration::ZERO);
    tokio::time::sleep(secs(100_000)).await;
    assert_eq!((rig.machine.dials(), rig.state().failed_tries), (1, 0));
}

/// A far side that sends a byte by itself, as an sshd with
/// ClientAliveInterval does, is asked all the same: the round trip stays
/// fresh.
#[tokio::test(start_paused = true)]
async fn bytes_that_come_unasked_put_no_question_off() {
    for (work, every) in [(0, 10), (1, 3)] {
        let rig = Rig::new(Machine::new(vec![UP]));
        let wire = rig.current().await;
        (0..work).for_each(|_| wire.begin());
        for _ in 0..24 {
            tokio::time::sleep(secs(5)).await;
            wire.hear();
        }
        let probes = wire.probes.load(std::sync::atomic::Ordering::SeqCst) as u64;
        assert!((120 / (every + 1)..=120 / every).contains(&probes), "{probes} questions in 120 s");
        let state = rig.state();
        assert_eq!((state.round_trip_ms, state.phase, rig.machine.dials()), (Some(40), Phase::Up, 1));
    }
}

/// A connection is asked after 10 s, one with work or a far listener after
/// 3 s, and the machine is silent 2 s later, counted from the question. A
/// listener is no work: the silent connection with nothing else ends once
/// another one serves.
#[tokio::test(start_paused = true)]
async fn silence_begins_with_the_first_late_answer() {
    for (work, listens, asked) in [(0, false, 10), (1, false, 3), (0, true, 3)] {
        let rig = Rig::new(Machine::new(vec![Plan::Hangs]));
        rig.machine.then([UP]);
        let started = Instant::now();
        let wire = rig.current().await;
        (0..work).for_each(|_| wire.begin());
        wire.listens.store(listens, std::sync::atomic::Ordering::SeqCst);
        wire.answer(false);
        let up = millis(100);
        // A tick after the work came can be what sees it.
        let took = rig.until("silent", |s| s.phase == Phase::Silent).await;
        assert!((secs(asked + 2)..=secs(asked + 3)).contains(&took), "{work}: {took:?}");
        let state = rig.state();
        let since = state.silent_since.unwrap().duration_since(WALL).unwrap();
        assert_eq!(since + secs(2), started.elapsed());
        assert_eq!((state.since, state.reason_code), (Some(WALL + up), Some("machine_silent")));
        assert!(state.connected() && wire.ended().is_none());
        tokio::time::sleep(millis(1)).await;
        assert_eq!(rig.machine.dials(), 2, "one replacement is dialed at once");
    }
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
        tokio::time::sleep(secs(60)).await;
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
        let rig = Rig::with(Machine::new(vec![UP]), places(4), |s| s.silent_limit = secs(limit));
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
    // 0, 0.5, 1, 1.5, then 2 s for a minute, 5 s to five, 15 s after.
    let dials = rig.machine.dials() - 1;
    assert!((70..=105).contains(&dials), "{dials} dials in ten minutes");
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

/// A connection that is slow again and again makes no login for each time.
#[tokio::test(start_paused = true)]
async fn two_replacements_for_a_silence_are_ten_seconds_apart() {
    let rig = Rig::new(Machine::new(vec![Plan::Up(Duration::ZERO)]));
    let old = rig.current().await;
    old.begin();
    // Late by a moment each time: a silence every 5 s.
    for _ in 0..60 {
        old.answer(false);
        tokio::time::sleep(millis(5100)).await;
        old.answer(true);
        tokio::time::sleep(millis(100)).await;
    }
    let pauses = pauses(&rig.machine, 1);
    assert!(pauses.len() > 5 && pauses.iter().all(|p| *p >= secs(10)), "{pauses:?}");
    assert_eq!(old.ended(), None);
}

/// After a sleep of the PC each connection is asked at once, new work waits
/// for the answer, and the sleep itself is no silence of the machine.
#[tokio::test(start_paused = true)]
async fn after_a_sleep_of_the_pc_the_connection_is_asked_at_once() {
    for (answers, by_clock) in [(true, true), (false, true), (true, false), (false, false)] {
        let rig = Rig::new(Machine::new(vec![UP]));
        let wire = rig.current().await;
        tokio::time::sleep(secs(12)).await;
        let probes = wire.probes.load(std::sync::atomic::Ordering::SeqCst);
        wire.answer(answers);
        if by_clock {
            *rig.slept.lock().unwrap() += secs(3600);
            tokio::time::sleep(secs(1)).await;
        } else {
            rig.link.woke();
            tokio::task::yield_now().await;
        }
        let started = Instant::now();
        let now = rig.current().await;
        assert_eq!(wire.probes.load(std::sync::atomic::Ordering::SeqCst), probes + 1);
        assert_eq!(Arc::ptr_eq(&now, &wire), answers);
        let most = if answers { millis(40) } else { millis(2100) };
        assert!(started.elapsed() <= most, "{:?}", started.elapsed());
    }
    // Asleep for longer than the limit, in the middle of a silence.
    let rig = Rig::new(Machine::new(vec![UP]));
    let old = rig.current().await;
    old.begin();
    old.answer(false);
    rig.until("replaced", |s| s.generation == 2).await;
    tokio::time::sleep(secs(300)).await;
    *rig.slept.lock().unwrap() += secs(3600);
    tokio::time::sleep(secs(500)).await;
    assert_eq!(old.ended(), None, "the limit counts again from the end of the sleep");
    tokio::time::sleep(secs(110)).await;
    assert!(old.ended().is_some());
}

#[tokio::test(start_paused = true)]
async fn a_change_ends_the_old_connection_at_once_or_when_its_work_ended() {
    for drop_now in [true, false] {
        let rig = Rig::new(Machine::new(vec![UP]));
        let old = rig.current().await;
        old.begin();
        rig.link.change(rig.machine.dialer("second"), drop_now);
        let new = rig.current().await;
        assert_eq!(new.tag, "second");
        assert_eq!(old.ended().is_some(), drop_now);
        if !drop_now {
            tokio::time::sleep(secs(5000)).await;
            assert_eq!((old.ended(), rig.state().connections), (None, 2));
            // It serves no new work, even when the new one is lost.
            new.cut();
            assert_eq!(rig.current().await.tag, "second");
            old.finish();
            tokio::time::sleep(secs(3)).await;
            assert!(old.ended().is_some());
        }
        assert_eq!(rig.machine.open(), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn a_dial_with_the_old_settings_never_wins_and_a_refused_machine_dials_at_once() {
    let rig = Rig::new(Machine::new(vec![Plan::Up(secs(10))]));
    tokio::time::sleep(secs(9)).await;
    rig.link.change(rig.machine.dialer("second"), false);
    let started = Instant::now();
    assert_eq!((rig.current().await.tag, started.elapsed()), ("second", secs(10)));
    assert_eq!(rig.machine.lock().conns.len(), 1, "the old dial was dropped");
    assert_eq!(rig.machine.dialing_most.load(std::sync::atomic::Ordering::SeqCst), 1);

    let rig = Rig::new(Machine::new(vec![UP]));
    rig.machine.then([REFUSED]);
    assert!(rig.within(secs(10)).await.is_err());
    rig.link.change(rig.machine.dialer("second"), true);
    let started = Instant::now();
    rig.until("up", State::connected).await;
    assert_eq!(started.elapsed(), millis(100));
}

/// The hand-over to another process: no dial any more, the work finishes.
#[tokio::test(start_paused = true)]
async fn a_retired_link_dials_no_more_and_keeps_its_work_to_the_end() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let wire = rig.current().await;
    wire.begin();
    rig.link.retire();
    tokio::time::sleep(secs(5000)).await;
    assert_eq!((wire.ended(), rig.state().retiring), (None, true));
    wire.finish();
    rig.until("empty", |s| s.connections == 0).await;
    assert_eq!(wire.ended().map(|e| matches!(e, End::Link { work: 0, .. })), Some(true));
    let no = rig.within(secs(10)).await.err().unwrap();
    assert_eq!((no.code, no.kind), ("busy_elsewhere", Kind::Retry));
    tokio::time::sleep(secs(5000)).await;
    assert_eq!(rig.machine.dials(), 1);

    let rig = Rig::new(Machine::new(vec![Plan::Up(secs(10))]));
    tokio::time::sleep(secs(5)).await;
    rig.link.retire();
    tokio::time::sleep(secs(100)).await;
    assert_eq!((rig.machine.open(), rig.machine.dials()), (0, 1));
}

/// A connection that was handed out stays long enough for its caller to
/// begin, also when it is the one that leaves.
#[tokio::test(start_paused = true)]
async fn a_connection_handed_out_a_moment_ago_is_not_ended_as_idle() {
    let rig = Rig::new(Machine::new(vec![UP]));
    tokio::time::sleep(secs(20)).await;
    let wire = rig.current().await;
    rig.link.retire();
    tokio::time::sleep(millis(1900)).await;
    assert_eq!(wire.ended(), None);
    wire.begin();
    tokio::time::sleep(secs(100)).await;
    assert_eq!(wire.ended(), None);
}

#[tokio::test(start_paused = true)]
async fn dropping_the_link_ends_its_connections_and_its_dial() {
    let rig = Rig::new(Machine::new(vec![Plan::Hangs]));
    rig.machine.then([UP]);
    let wire = rig.current().await;
    wire.answer(false);
    rig.until("silent", |s| s.phase == Phase::Silent).await;
    tokio::task::yield_now().await;
    let machine = rig.machine.clone();
    assert_eq!(machine.dialing.load(std::sync::atomic::Ordering::SeqCst), 1);
    drop(rig);
    tokio::time::sleep(secs(1)).await;
    assert_eq!((machine.open(), machine.dialing.load(std::sync::atomic::Ordering::SeqCst)), (0, 0));
    drop((wire, machine.lock().conns.drain(..)));
    assert_eq!(Arc::strong_count(&machine), 1, "nothing keeps the machine");
}

/// `--no-reconnect`: one connection, and no other after its loss or beside
/// its silence.
#[tokio::test(start_paused = true)]
async fn with_once_no_second_connection_is_made() {
    for cut in [true, false] {
        let rig = Rig::with(Machine::new(vec![UP]), places(4), |s| s.once = true);
        let wire = rig.current().await;
        if cut {
            wire.cut();
            rig.until("down", |s| s.phase == Phase::Down && s.retry_at.is_none()).await;
        } else {
            wire.answer(false);
        }
        tokio::time::sleep(secs(5000)).await;
        assert_eq!((rig.machine.dials(), rig.state().drops, rig.state().connections), (1, 1, 0));
    }
}

/// New work learns that its connection serves no more: silent, lost or
/// replaced.
#[tokio::test(start_paused = true)]
async fn what_waits_on_a_connection_hears_when_it_serves_no_more() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let conn = rig.within(secs(5)).await.unwrap();
    assert!(rig.link.serves(&conn));
    conn.0.begin();
    conn.0.answer(false);
    let started = Instant::now();
    rig.link.moved(&conn).await;
    assert!(started.elapsed() <= secs(6) && !rig.link.serves(&conn), "{:?}", started.elapsed());
    assert_eq!(conn.0.ended(), None);
    rig.link.end().await;
    assert_eq!(rig.machine.open(), 0);
}
