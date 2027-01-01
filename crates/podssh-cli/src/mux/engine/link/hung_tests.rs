//! Dials that hang, as four of a home did on 1 January 2027 and held 29 other
//! machines up for 235 s each time.

use crate::mux::home::slots::Dials;

use super::script::*;
use super::*;

/// Thirty machines behind one helper that answers after 2.5 s. Eight of them
/// are silent, and come first. The others are connected as soon as with no
/// silent one, but for the time that eight more starts take: two seconds.
#[tokio::test(start_paused = true)]
async fn eight_silent_machines_do_not_hold_up_the_others() {
    let dir = std::env::temp_dir().join(format!("podssh-dials-silent-{:016x}", rand::random::<u64>()));
    podssh_relay::cache::private_dir(&dir).unwrap();
    podssh_relay::cache::private_dir(&dir.join("run")).unwrap();
    let round = |silent: usize, good: usize| {
        let dials = Dials::of(&dir, None);
        async move {
            let began = tokio::time::Instant::now();
            let rig = |plan| {
                let slots = Arc::new(Through(dials.clone()));
                Rig::with(Machine::new(vec![plan]), slots, |s| s.answer_limit = secs(30))
            };
            let hang: Vec<_> = (0..silent).map(|_| rig(Plan::Hangs)).collect();
            tokio::task::yield_now().await;
            let well: Vec<_> = (0..good).map(|_| rig(Plan::Up(millis(2500)))).collect();
            for rig in &well {
                rig.until("up", State::connected).await;
            }
            let took = began.elapsed();
            tokio::time::sleep(secs(3600)).await;
            let most = hang.iter().map(|rig| rig.machine.dials()).max().unwrap_or(0);
            assert!(most <= 25, "{most} programs in an hour for a machine that never answers");
            assert!(hang.iter().all(|rig| rig.state().waiting_reason.unwrap().contains("no SSH server answered")));
            took
        }
    };
    let (alone, beside) = (round(0, 22).await, round(8, 22).await);
    assert!(alone <= secs(6), "{alone:?}");
    assert!(beside <= alone + secs(2), "{beside:?} with eight silent ones, {alone:?} without");
    let _ = std::fs::remove_dir_all(&dir);
}

fn program() -> Toward {
    Toward { server: None, through: Some("program".into()) }
}

/// The dials of a rig through one helper.
struct Through(Arc<Dials>);

impl Slots for Through {
    fn take(&self, _: Toward, hurry: Hurry) -> BoxFuture<'_, Ticket> {
        Box::pin(async { Box::new(self.0.take(program(), hurry).await) as Ticket })
    }
}

/// A dial that nobody answers ends at its own limit, long before that of the
/// whole dial, and the next one gets twice the time, as the way may only be
/// slow. A limit that somebody gave stays.
#[tokio::test(start_paused = true)]
async fn a_dial_with_no_answer_ends_soon_and_the_next_one_gets_more_time() {
    let lasts = |given: bool, whole: u64| async move {
        let rig = Rig::with(Machine::new(vec![Plan::Hangs]), places(4), |s| {
            (s.answer_limit, s.answer_given, s.dial_limit) = (secs(30), given, secs(whole));
        });
        let mut lasts = Vec::new();
        for n in 1..=5 {
            rig.until("another one failed", |s| s.failed_tries == n).await;
            let began = rig.machine.lock().dials[n as usize - 1].0;
            lasts.push(began.elapsed().as_secs());
            let why = rig.state().waiting_reason.unwrap();
            assert_eq!(why, format!("no SSH server answered within {} s", lasts.last().unwrap()));
        }
        lasts
    };
    assert_eq!(lasts(false, 240).await, [30, 60, 120, 235, 235]);
    assert_eq!(lasts(true, 240).await, [30; 5]);
    assert_eq!(lasts(false, 50).await, [30, 49, 49, 49, 49]);
}

/// One that nobody answers turns to the next way at once: three such tries of
/// each way would take minutes.
#[tokio::test(start_paused = true)]
async fn a_way_with_no_answer_gives_the_next_way_its_turn() {
    let rig = Rig::with(Machine::new(vec![Plan::Hangs, Plan::Up(secs(1))]), places(4), |s| s.answer_limit = secs(30));
    let took = rig.until("up", State::connected).await;
    assert!(took <= secs(32), "{took:?}");
    assert_eq!(rig.machine.ways(), [0, 1]);
}

/// Who waits hears that it is the first connection, for how long the dial has
/// had no answer, and why the last one failed; the state says it too.
#[tokio::test(start_paused = true)]
async fn who_waits_hears_of_a_dial_that_hangs_and_of_the_last_failure() {
    let rig = Rig::with(Machine::new(vec![Plan::Hangs]), places(4), |s| s.answer_limit = secs(30));
    assert!(rig.within(secs(45)).await.is_err());
    let said = rig.said.lock().unwrap().clone();
    let begins = "waiting for the first connection of box1, ";
    assert!(said.len() >= 8 && said.iter().all(|line| line.starts_with(begins)), "{said:#?}");
    assert!(said.iter().any(|line| line.ends_with(", 16 s: connecting, no answer for 16 s")), "{said:#?}");
    let last = said.last().unwrap();
    assert!(
        last.contains("no answer for") && last.ends_with("last problem: no SSH server answered within 30 s"),
        "{last}"
    );
    let state = rig.state();
    assert!(state.hangs_since.is_some() && state.waiting_reason.is_some(), "{state:?}");

    let rig = Rig::new(Machine::new(vec![UP]));
    let wire = rig.current().await;
    rig.machine.lock().usual = vec![Plan::Hangs];
    wire.cut();
    rig.until("the link knows", |state| !state.connected()).await;
    assert!(rig.within(secs(5)).await.is_err());
    let said = rig.said.lock().unwrap().clone();
    assert!(!said.is_empty() && said.iter().all(|line| line.starts_with("waiting for box1, ")), "{said:#?}");
}

const UP: Plan = Plan::Up(Duration::ZERO);
