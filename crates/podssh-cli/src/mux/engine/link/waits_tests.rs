//! The rules of a connection whose road is away and which comes back by
//! itself, as a session of the resumable layer does: who answers beside it is
//! no reason to end it.

use super::script::{millis, places, secs, End, Machine, Plan, Rig, FOUND};
use super::*;
use crate::mux::engine::told::Teller;

const UP: Plan = Plan::Up(millis(100));
/// How long the far side keeps a session.
const KEEPS: Duration = secs(600);

/// What a log says of `rig` from now on.
struct Said {
    lines: Arc<std::sync::Mutex<Vec<String>>>,
    _tell: tokio::task::JoinHandle<()>,
}

impl Said {
    fn by(rig: &Rig) -> Said {
        let lines = Arc::<std::sync::Mutex<Vec<String>>>::default();
        let (mut state, out) = (rig.link.watch(), lines.clone());
        let tell = tokio::spawn(async move {
            let mut teller = Teller::new(true);
            loop {
                let new = teller.lines(&state.borrow_and_update());
                out.lock().unwrap().extend(new);
                if state.changed().await.is_err() {
                    return;
                }
            }
        });
        Said { lines, _tell: tell }
    }

    fn all(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }

    fn has(&self, words: &str) -> bool {
        self.all().iter().any(|line| line.contains(words))
    }
}

/// The road of a session goes for five minutes, and another connection takes
/// the new work at once and answers all the time: the old one is there with
/// its command when its road is back, and leaves once that ended.
#[tokio::test(start_paused = true)]
async fn one_that_waits_for_its_road_stays_beside_one_that_answers() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let said = Said::by(&rig);
    let old = rig.current().await;
    old.begin();
    old.leave(KEEPS);
    assert!(rig.until("replaced", |s| s.generation == 2).await < secs(7));
    let new = rig.current().await;
    new.begin();
    tokio::time::sleep(FOUND).await;
    let state = rig.state();
    let [waits] = &state.waits[..] else { panic!("{state:?}") };
    assert_eq!((waits.connection, waits.work, state.phase), (1, 1, Phase::Up));
    let until = waits.until.unwrap().duration_since(waits.since).unwrap();
    assert!(until <= KEEPS && until > KEEPS - secs(2), "{until:?}");
    tokio::time::sleep(secs(300) - FOUND).await;
    assert_eq!((old.ended(), new.ended(), rig.machine.dials()), (None, None, 2));

    old.comes_back().await;
    tokio::time::sleep(secs(100)).await;
    assert_eq!((old.ended(), rig.state().waits.len(), rig.state().connections), (None, 0, 2));
    old.finish();
    tokio::time::sleep(secs(5)).await;
    assert!(matches!(old.ended(), Some(End::Link { work: 0, .. })), "{:?}", old.ended());
    assert_eq!((rig.state().drops, rig.machine.dials()), (0, 2));
    let lines = said.all();
    let at =
        |words: &str| lines.iter().position(|l| l.contains(words)).unwrap_or_else(|| panic!("{words}: {lines:#?}"));
    let begins = at("connection 1 waits for its road since 1970-01-01T00:0");
    assert!(lines[begins].ends_with("at most, with 1 command or stream on it"), "{lines:#?}");
    assert!(begins < at("connection 1 has its road again, with 1 command or stream on it"), "{lines:#?}");
}

/// Its own deadline ends it, with the reason of its road in the log, and so
/// does a far side that does not know the session.
#[tokio::test(start_paused = true)]
async fn its_road_ends_it_and_the_log_says_why() {
    for (forgotten, why) in [(false, "no new link in time"), (true, "the far end does not know the session")] {
        let rig = Rig::new(Machine::new(vec![UP]));
        let said = Said::by(&rig);
        let old = rig.current().await;
        (0..3).for_each(|_| old.begin());
        old.leave(KEEPS);
        rig.until("replaced", |s| s.generation == 2).await;
        if forgotten {
            tokio::time::sleep(secs(200)).await;
            old.forgotten();
        } else {
            tokio::time::sleep(KEEPS + secs(20)).await;
            assert_eq!(old.ended(), None);
            tokio::time::sleep(secs(11)).await;
        }
        tokio::time::sleep(secs(1)).await;
        assert_eq!(old.ended(), Some(End::GaveUp(why)));
        assert_eq!((rig.state().drops, rig.state().connections, rig.machine.dials()), (1, 1, 2));
        assert!(
            said.has(&format!("connection 1 ended, with 3 commands and streams on it: {why}")),
            "{:#?}",
            said.all()
        );
    }
}

/// Without a road that says so the rule stays: it is gone 30 s after another
/// one answers. The log says that too, which it did not.
#[tokio::test(start_paused = true)]
async fn one_that_cannot_come_back_is_gone_as_before_and_the_log_says_so() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let said = Said::by(&rig);
    let old = rig.current().await;
    old.begin();
    old.answer(false);
    rig.until("replaced", |s| s.generation == 2).await;
    tokio::time::sleep(secs(28)).await;
    assert_eq!(old.ended(), None);
    tokio::time::sleep(secs(4)).await;
    assert!(matches!(old.ended(), Some(End::Link { work: 1, .. })), "{:?}", old.ended());
    assert!(rig.state().waits.is_empty());
    let line = "connection 1 ended, with 1 command or stream on it: the machine answers on another connection";
    assert!(said.has(line), "{:#?}", said.all());
}

/// A slow loss detector has not yet declared a loss. The login on a
/// different connection still says nothing about this session.
#[tokio::test(start_paused = true)]
async fn a_resumable_connection_survives_before_the_loss_is_reported() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let old = rig.current().await;
    old.begin();
    old.resumes.store(true, std::sync::atomic::Ordering::SeqCst);
    old.answer(false);
    rig.until("replaced", |s| s.generation == 2).await;
    tokio::time::sleep(secs(60)).await;
    assert!(rig.state().waits.is_empty());
    assert_eq!(old.ended(), None);
    old.answer(true);
}

/// One whose road is back, and whose server gives no answer all the same, is
/// subject to its own silence limit again, never to the other login.
#[tokio::test(start_paused = true)]
async fn once_its_road_is_back_the_silence_is_the_machine_s() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let old = rig.current().await;
    old.begin();
    old.leave(KEEPS);
    rig.until("replaced", |s| s.generation == 2).await;
    tokio::time::sleep(secs(300)).await;
    old.has_road();
    tokio::time::sleep(secs(590)).await;
    assert_eq!(old.ended(), None, "too soon after its road was back");
    tokio::time::sleep(secs(15)).await;
    assert!(matches!(old.ended(), Some(End::Link { work: 1, .. })), "{:?}", old.ended());
}

/// One waits, the next is cut as well, and the third serves: no new work waits
/// longer than a silence and a dial, and both come back with their commands.
#[tokio::test(start_paused = true)]
async fn three_generations_live_side_by_side() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let mut waiting = Vec::new();
    for n in 1..=2 {
        let wire = rig.current().await;
        assert_eq!(rig.state().generation, n);
        wire.begin();
        tokio::time::sleep(secs(40)).await;
        wire.leave(KEEPS);
        let took = rig.until("the next one serves", |s| s.generation == n + 1).await;
        // Its question comes after 3 s, its silence 2 s later.
        assert!(took <= secs(7), "{n}: {took:?}");
        waiting.push(wire);
        tokio::time::sleep(FOUND + secs(90)).await;
    }
    let third = rig.current().await;
    third.begin();
    let state = rig.state();
    assert_eq!((state.connections, state.waits.len(), state.drops, rig.machine.dials()), (3, 2, 0, 3));
    for wire in &waiting {
        wire.comes_back().await;
    }
    tokio::time::sleep(secs(200)).await;
    assert!(waiting.iter().all(|wire| wire.ended().is_none()) && third.ended().is_none());
    waiting.iter().for_each(|wire| wire.finish());
    tokio::time::sleep(secs(5)).await;
    assert_eq!((rig.machine.open(), rig.state().drops), (1, 0));
}

/// A road that lets each login in and goes away under its command: eight are
/// held, no login more is made, and the next command waits with the reason. A
/// place that is free again is used.
#[tokio::test(start_paused = true)]
async fn eight_wait_at_most_and_no_storm_of_logins_comes() {
    let rig = Rig::with(Machine::new(vec![UP]), places(4), |s| s.silent_limit = Duration::ZERO);
    let mut waiting = Vec::new();
    for n in 1..=8 {
        rig.until("the next one serves", |s| (s.phase, s.generation) == (Phase::Up, n)).await;
        let wire = rig.current().await;
        wire.begin();
        wire.leave(secs(8 * 3600));
        waiting.push(wire);
    }
    tokio::time::sleep(secs(3600)).await;
    assert_eq!((rig.machine.open(), rig.machine.dials()), (8, 8));
    assert_eq!(rig.state().phase, Phase::Silent);
    let refused = rig.within(secs(10)).await.err().expect("no place");
    assert!(refused.text.contains("8 connections with work wait"), "{}", refused.text);
    // Two logins are 10 s apart at least, whatever goes away.
    let times: Vec<Instant> = rig.machine.lock().dials.iter().map(|dial| dial.0).collect();
    assert!(times[1..].windows(2).all(|two| two[1] - two[0] >= secs(10)), "{times:?}");
    waiting[3].finish();
    tokio::time::sleep(secs(60)).await;
    assert_eq!((rig.machine.dials(), rig.state().phase), (9, Phase::Up));
    assert!(waiting.iter().enumerate().all(|(n, wire)| wire.ended().is_some() == (n == 3)));
}

/// An idle one is not kept beside one that serves, and the limit that the user
/// gave ends one that waits; the limit that nobody gave does not.
#[tokio::test(start_paused = true)]
async fn an_idle_one_goes_and_the_limit_of_the_user_holds() {
    let rig = Rig::new(Machine::new(vec![UP]));
    let idle = rig.current().await;
    idle.leave(KEEPS);
    rig.until("replaced", |s| s.generation == 2 && s.connections == 1).await;
    assert!(matches!(idle.ended(), Some(End::Link { work: 0, .. })));

    for (given, limit) in [(true, 120), (false, 120)] {
        let rig = Rig::with(Machine::new(vec![Plan::Hangs]), places(4), |s| {
            (s.silent_limit, s.silent_given) = (secs(limit), given);
        });
        rig.machine.then([UP]);
        let said = Said::by(&rig);
        let wire = rig.current().await;
        wire.begin();
        wire.leave(KEEPS);
        tokio::time::sleep(secs(50)).await;
        let wait = &rig.state().waits[0];
        let span = wait.until.unwrap().duration_since(wait.since).unwrap();
        assert_eq!(span < secs(limit), given);
        tokio::time::sleep(secs(limit - 40)).await;
        assert_eq!(wire.ended().is_some(), given);
        assert_eq!(said.has("the connection was lost: no answer for 120 s"), given, "{:#?}", said.all());
        tokio::time::sleep(KEEPS).await;
        assert!(given || wire.ended() == Some(End::GaveUp("no new link in time")), "{:?}", wire.ended());
    }
}

/// An idle wait can end without a failure, and a change of machine can
/// explicitly drop work. Neither should vanish silently from the log.
#[tokio::test(start_paused = true)]
async fn a_wait_ended_here_has_a_reason_too() {
    for (change, why) in [(false, "no work remains"), (true, "the machine changed")] {
        let rig = Rig::new(Machine::new(vec![UP]));
        let said = Said::by(&rig);
        let old = rig.current().await;
        old.begin();
        old.leave(KEEPS);
        tokio::time::sleep(FOUND + secs(10)).await;
        assert!(said.has("connection 1 waits"));
        if change {
            rig.link.change(rig.machine.dialer("another"), true);
        } else {
            old.finish();
        }
        tokio::time::sleep(secs(6)).await;
        assert!(said.all().iter().any(|line| line.starts_with("connection 1 ended") && line.ends_with(why)));
        assert_eq!(rig.state().drops, 0);
    }
}

/// The hand-over to another process, and other settings: it is one with work.
#[tokio::test(start_paused = true)]
async fn a_retired_link_and_a_change_keep_one_that_waits() {
    for retires in [true, false] {
        let rig = Rig::new(Machine::new(vec![UP]));
        let old = rig.current().await;
        old.begin();
        old.leave(KEEPS);
        tokio::time::sleep(FOUND + secs(5)).await;
        match retires {
            true => rig.link.retire(),
            false => rig.link.change(rig.machine.dialer("second"), false),
        }
        tokio::time::sleep(secs(300)).await;
        assert_eq!(old.ended(), None);
        assert!(rig.state().waits.iter().any(|w| w.connection == 1 && w.work == 1), "{:?}", rig.state());
        old.comes_back().await;
        tokio::time::sleep(secs(60)).await;
        assert_eq!(old.ended(), None);
        old.finish();
        tokio::time::sleep(secs(5)).await;
        assert!(old.ended().is_some());
    }
}
