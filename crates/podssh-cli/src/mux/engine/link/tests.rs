//! The rules of a link on one way, each on paused time: losses, refusals,
//! a sleep of the PC, a change and the hand-over; those of a silence are in
//! `silence_tests.rs`.

use super::script::{millis, places, secs, End, Machine, Plan, Rig};
use super::*;

const UP: Plan = Plan::Up(millis(100));
const LOST: Plan = Plan::Fails(Duration::ZERO, Kind::Retry, "dial_failed");
const REFUSED: Plan = Plan::Fails(Duration::ZERO, Kind::Refused, "dial_refused");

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
    tokio::time::sleep(secs(1200)).await;
    let dials: Vec<Duration> = rig.machine.lock().dials[1..].iter().map(|d| d.0 - lost).collect();
    assert_eq!(dials[0], Duration::ZERO, "the first try waits for nothing");
    let pauses = pauses(&rig.machine, 1);
    for (pause, wanted) in pauses.iter().zip([500, 1000, 1500, 2000, 2000]) {
        assert!(near(*pause, millis(wanted)), "{pause:?}, not {wanted} ms: {pauses:?}");
    }
    for (at, pause) in dials.iter().zip(&pauses) {
        if *at < secs(6) {
            continue;
        }
        let wanted = (*at / 10).clamp(secs(2), secs(50));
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

/// A connection that carried work was a good login, however soon it is
/// killed: the next dial waits for nothing.
#[tokio::test(start_paused = true)]
async fn a_connection_with_work_that_is_killed_is_dialed_again_at_once() {
    let rig = Rig::new(Machine::new(vec![Plan::Up(Duration::ZERO)]));
    for n in 1..=30 {
        rig.until("up again", |s| s.generation == n).await;
        let wire = rig.current().await;
        wire.begin();
        wire.cut();
    }
    assert!(pauses(&rig.machine, 0).iter().all(Duration::is_zero));
}

#[tokio::test(start_paused = true)]
async fn a_kick_tries_now_and_a_refusal_waits_a_minute() {
    let rig = Rig::new(Machine::new(vec![REFUSED]));
    let refused = rig.within(secs(100)).await.err().unwrap();
    assert_eq!((refused.code, refused.kind), ("dial_refused", Kind::Refused));
    assert!(refused.text.contains("dial_refused over way 0"), "{}", refused.text);
    let state = rig.state();
    assert_eq!((state.phase, state.dial_exit_code), (Phase::Refused, Some(77)));
    tokio::time::sleep(secs(1000)).await;
    let pauses = pauses(&rig.machine, 0);
    assert!(pauses.len() >= 2 && pauses.iter().all(|p| near(*p, secs(50))), "{pauses:?}");
    rig.machine.lock().usual = vec![UP];
    rig.link.kick();
    assert_eq!(rig.until("up", State::connected).await, millis(100));
}

/// A login that the SSH server refuses is tried after 1, 2, 4, 8 and then
/// each 15 minutes, however many commands come: each hears the refusal at
/// once. `start`, a kick and another key file ask again at once.
#[tokio::test(start_paused = true)]
async fn a_refused_login_is_no_reason_for_a_ban() {
    let login = Plan::Fails(Duration::ZERO, Kind::Refused, "login_refused");
    let rig = Rig::new(Machine::new(vec![login]));
    rig.until("refused", |s| s.phase == Phase::Refused).await;
    let begun = Instant::now();
    while begun.elapsed() < secs(3600) {
        tokio::time::sleep(secs(7)).await;
        let asked = Instant::now();
        let refused = rig.within(secs(5)).await.err().expect("no login");
        // One that comes with a try waits for that alone.
        assert!(refused.code == "login_refused" && asked.elapsed() < millis(100), "{refused:?}");
    }
    let minutes: Vec<f64> = pauses(&rig.machine, 0).iter().map(|p| p.as_secs_f64() / 60.0).collect();
    let want = [1.0, 2.0, 4.0, 8.0, 15.0, 15.0];
    let near = minutes.iter().zip(want).all(|(got, want)| (want..=want * 1.21).contains(got));
    assert!(near && (5..=6).contains(&minutes.len()), "{minutes:?}");

    let dials = rig.machine.dials();
    assert!(rig.link.fresh(Some(Instant::now() + secs(20)), rig.say()).await.is_err());
    assert_eq!(rig.machine.dials(), dials + 1, "start asks");
    rig.machine.keys.store(1, std::sync::atomic::Ordering::SeqCst);
    tokio::time::sleep(secs(60)).await;
    assert_eq!(rig.machine.dials(), dials + 2, "another key file is one try");
    tokio::time::sleep(secs(300)).await;
    assert_eq!(rig.machine.dials(), dials + 2, "and one only");
    rig.machine.keys.store(2, std::sync::atomic::Ordering::SeqCst);
    rig.machine.lock().usual = vec![UP];
    assert!(rig.within(secs(5)).await.is_ok(), "a command sees the new key at once");
}

/// A connection whose answers are late again and again, on a machine that
/// takes no second login: the pauses between the logins hold.
#[tokio::test(start_paused = true)]
async fn late_answers_bring_no_row_of_refused_logins() {
    let rig = Rig::new(Machine::new(vec![Plan::Fails(Duration::ZERO, Kind::Refused, "login_refused")]));
    rig.machine.then([UP]);
    let old = rig.current().await;
    old.begin();
    tokio::time::sleep(secs(60)).await;
    let begun = Instant::now();
    while begun.elapsed() < secs(600) {
        old.answer(false);
        tokio::time::sleep(millis(5100)).await;
        old.answer(true);
        tokio::time::sleep(secs(5)).await;
    }
    // At once, then after 1, 2 and 4 minutes, each a little longer.
    let dials = rig.machine.dials() - 1;
    assert!((3..=4).contains(&dials), "{dials} logins in ten minutes");
    assert_eq!(old.ended(), None);
}

/// Somebody signed in again: a command that comes over 5 s after the last
/// dial starts one and gets its result, one that comes sooner hears the
/// refusal at once, and `start` waits for the 5 s and never hears the old one.
#[tokio::test(start_paused = true)]
async fn who_comes_after_a_refusal_has_a_dial_of_its_own() {
    // How long after the refusal, whether as `start`, whether the machine
    // takes it by then, how long it waits, and what it gets.
    for (after, sure, open, waits, up) in [
        (2, false, true, 0, false),
        (6, false, true, 100, true),
        (6, false, false, 0, false),
        (2, true, true, 3100, true),
        (6, true, true, 100, true),
        (2, true, false, 3000, false),
    ] {
        let rig = Rig::new(Machine::new(vec![REFUSED]));
        rig.until("refused", |s| s.phase == Phase::Refused).await;
        tokio::time::sleep(secs(after)).await;
        if open {
            rig.machine.lock().usual = vec![UP];
        }
        let started = Instant::now();
        let deadline = Some(started + secs(20));
        let got = match sure {
            true => rig.link.fresh(deadline, rig.say()).await,
            false => rig.link.current(deadline, rig.say()).await,
        };
        let row = format!("{after} s, sure {sure}, open {open}");
        assert_eq!((got.is_ok(), started.elapsed()), (up, millis(waits)), "{row}");
        assert_eq!(got.err().map(|r| r.kind), (!up).then_some(Kind::Refused), "{row}");
        assert_eq!(rig.machine.dials(), if waits > 0 || after == 6 { 2 } else { 1 }, "{row}");
    }
}

/// A machine that is away for an hour is dialed each minute, and at once for
/// a command that comes, but for many commands only once in 5 s.
#[tokio::test(start_paused = true)]
async fn a_command_shortens_a_long_pause_and_many_make_no_storm() {
    let rig = Rig::new(Machine::new(vec![LOST]));
    tokio::time::sleep(secs(3600)).await;
    let before = rig.machine.dials();
    for _ in 0..200 {
        assert!(rig.within(millis(100)).await.is_err());
    }
    let dials = rig.machine.dials() - before;
    assert!((4..=5).contains(&dials), "{dials} dials in 20 s");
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
    assert_eq!(begins, [1, 6, 11].map(|s| format!("waiting for the first connection of box1, {s} s")));
    assert!(said.iter().all(|s| s.contains("dial_refused over way 0")), "{said:?}");
}

#[tokio::test(start_paused = true)]
async fn a_wait_for_a_place_is_said_and_the_place_is_held_for_the_whole_dial() {
    let slots = places(1);
    let other = slots.take(Toward::default(), Hurry::default()).await;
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
    // One that nobody uses, one that somebody used just now (each 1.5 s for a
    // minute, then each 3 s), one with work.
    for (used, work, questions) in [(false, 0, 10..=12), (true, 0, 55..=60), (false, 1, 30..=40)] {
        let rig = Rig::new(Machine::new(vec![UP]));
        rig.until("up", State::connected).await;
        let wire = if used { rig.current().await } else { rig.machine.wire(0) };
        (0..work).for_each(|_| wire.begin());
        for _ in 0..24 {
            tokio::time::sleep(secs(5)).await;
            wire.hear();
        }
        let probes = wire.probes.load(std::sync::atomic::Ordering::SeqCst) as u64;
        assert!(questions.contains(&probes), "{probes} questions in 120 s");
        let state = rig.state();
        assert_eq!((state.round_trip_ms, state.phase, rig.machine.dials()), (Some(40), Phase::Up, 1));
    }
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
    // After the second one the replacement stays, and no third is needed.
    let pauses = pauses(&rig.machine, 1);
    assert!(pauses.len() == 1 && pauses[0] >= secs(10), "{pauses:?}");
    assert_eq!(old.ended(), None);
}

/// After a sleep of the PC, or another network, each connection is asked at
/// once, new work waits for the answer, and the sleep itself is no silence of
/// the machine.
#[tokio::test(start_paused = true)]
async fn after_a_sleep_of_the_pc_the_connection_is_asked_at_once() {
    for answers in [true, false] {
        let rig = Rig::new(Machine::new(vec![UP]));
        let wire = rig.current().await;
        tokio::time::sleep(secs(12)).await;
        let probes = wire.probes.load(std::sync::atomic::Ordering::SeqCst);
        wire.answer(answers);
        rig.link.woke();
        tokio::task::yield_now().await;
        let started = Instant::now();
        let now = rig.current().await;
        assert_eq!(wire.probes.load(std::sync::atomic::Ordering::SeqCst), probes + 1);
        assert_eq!(Arc::ptr_eq(&now, &wire), answers);
        let most = if answers { millis(40) } else { millis(2100) };
        assert!(started.elapsed() <= most, "{:?}", started.elapsed());
    }
    // Asleep for longer than the limit, in the middle of a silence.
    let rig = Rig::with(Machine::new(vec![UP]), places(4), |s| s.gone_after = Duration::ZERO);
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

/// At rest only the questions wake the link: its state is written, and its
/// connection looked at, once in ten seconds.
#[tokio::test(start_paused = true)]
async fn at_rest_only_the_questions_wake_the_link() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let wire = rig.current().await;
    tokio::time::sleep(secs(20)).await;
    let looks = || wire.looks.load(std::sync::atomic::Ordering::SeqCst);
    let before = looks();
    tokio::time::sleep(secs(1000)).await;
    let looked = looks() - before;
    // A step reads the last byte twice; a question makes two or three steps.
    assert!(looked <= 100 * 8, "{looked} looks in 1000 s");
}
