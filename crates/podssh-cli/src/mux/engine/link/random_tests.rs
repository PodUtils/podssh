//! A long random run against the rules that must hold in each moment: what
//! the machine, the network, the user and the commands do is drawn from a
//! seed, which a failure names.

use std::sync::atomic::Ordering::SeqCst;

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use super::script::{millis, places, secs, End, Machine, Plan, Rig, Wire};
use super::*;

const LIMIT: Duration = Duration::from_secs(90);
const GONE: Duration = Duration::from_secs(30);
const STEPS: usize = 4000;

/// A command of the run: the connection that it was given, for ever.
struct Job {
    wire: Arc<Wire>,
    /// Whether a change dropped its connection.
    dropped: bool,
}

fn plan(rng: &mut StdRng) -> Plan {
    let after = millis(rng.random_range(0..20_000));
    match rng.random_range(0..10) {
        0..5 => Plan::Up(after),
        5..8 => Plan::Fails(after / 10, Kind::Retry, "dial_failed"),
        8 => Plan::Fails(after / 10, Kind::Refused, "login_refused"),
        _ => Plan::Hangs,
    }
}

/// What must hold now; the work on a connection is never ended by the link
/// but for the silence limit, a change that drops it, and a proof that it is
/// gone; and where its road is away, only by a change. `most` connections
/// live at once.
fn check(rig: &Rig, jobs: &[Job], most: usize, at: &str) {
    let machine = &rig.machine;
    assert!(machine.dialing_most.load(SeqCst) <= 1, "{at}: two dials at once");
    let open = machine.open();
    assert!(open <= most, "{at}: {open} connections");
    let state = rig.state();
    assert_eq!(state.silent_since.is_some(), state.phase == Phase::Silent, "{at}: {state:?}");
    assert_eq!(state.since.is_some(), state.connected(), "{at}: {state:?}");
    assert_eq!(state.generation > 0, state.connected(), "{at}: {state:?}");
    for job in jobs {
        match job.wire.ended() {
            Some(End::Link { quiet, .. }) if !job.dropped => {
                assert!(quiet >= GONE && !job.wire.answering(), "{at}: work was ended after {quiet:?} of silence");
                assert!(!job.wire.is_away(), "{at}: work was ended that waited for its road");
            }
            _ => {}
        }
    }
}

async fn run(seed: u64) {
    let rng = &mut StdRng::seed_from_u64(seed);
    let ways = rng.random_range(1..=3);
    // Whether a connection comes back by itself when its road went.
    let returns = seed % 2 == 1;
    let most = if returns { 8 } else { 2 };
    let machine = Machine::new(vec![Plan::Up(millis(500)); ways]);
    let rig = Rig::with(machine.clone(), places(1), |s| {
        s.silent_limit = LIMIT;
        s.dial_limit = secs(60);
        s.seed = seed;
    });
    let mut jobs: Vec<Job> = Vec::new();
    let mut given = 0;
    for step in 0..STEPS {
        let at = format!("seed {seed}, step {step}");
        let live: Vec<Arc<Wire>> = machine.lock().conns.iter().filter(|w| w.ended().is_none()).cloned().collect();
        let one = (!live.is_empty()).then(|| live[rng.random_range(0..live.len())].clone());
        match (rng.random_range(0..100), one) {
            (0..25, _) => {
                let wait = millis(rng.random_range(0..3000));
                if let Ok(conn) = rig.within(wait).await {
                    let wire = conn.0.clone();
                    assert_eq!(wire.ended(), None, "{at}: given a connection that ended");
                    wire.begin();
                    jobs.push(Job { wire, dropped: false });
                    given += 1;
                }
            }
            (25..50, _) if !jobs.is_empty() => {
                let job = jobs.swap_remove(rng.random_range(0..jobs.len()));
                job.wire.finish();
            }
            (50..58, Some(wire)) => wire.answer(false),
            (58..70, _) => live.iter().filter(|wire| !wire.is_away()).for_each(|wire| wire.answer(true)),
            (70..75, Some(wire)) => wire.cut(),
            (75..83, _) => machine.then([plan(rng)]),
            (83..86, Some(wire)) => wire.hear(),
            (86..88, _) => rig.link.kick(),
            (88..90, _) => *rig.slept.lock().unwrap() += secs(rng.random_range(0..5000)),
            (90, _) => rig.link.woke(),
            (91, _) => {
                let drop_now = rng.random();
                if drop_now {
                    jobs.iter_mut().for_each(|job| job.dropped = true);
                }
                rig.link.change(machine.dialer("another"), drop_now);
            }
            (92..95, Some(wire)) if returns => wire.leave(secs(rng.random_range(40..2000))),
            (95..97, _) if returns => live.iter().for_each(|wire| {
                wire.has_road();
                wire.answer(true);
            }),
            _ => {}
        }
        // Mostly moments, now and then a long quiet time.
        let longest = if rng.random_range(0..20) == 0 { 60_000 } else { 2500 };
        tokio::time::sleep(millis(rng.random_range(1..longest))).await;
        check(&rig, &jobs, most, &at);
    }
    assert!(given > STEPS / 20, "seed {seed}: only {given} commands ran");

    // The machine is well again: whatever happened before, it comes up.
    machine.lock().next.clear();
    machine.lock().conns.iter().for_each(|wire| {
        wire.has_road();
        wire.answer(true);
    });
    jobs.drain(..).for_each(|job| job.wire.finish());
    let took = rig.until("up again", |s| s.phase == Phase::Up && s.connections == 1).await;
    assert!(took < secs(430), "seed {seed}: {took:?}");
    tokio::time::sleep(secs(3600)).await;
    let state = rig.state();
    assert_eq!((state.phase, state.connections, machine.open()), (Phase::Up, 1, 1), "seed {seed}");
    drop(rig);
    tokio::time::sleep(secs(1)).await;
    assert_eq!((machine.open(), machine.dialing.load(SeqCst)), (0, 0), "seed {seed}");
    machine.lock().conns.clear();
    assert_eq!(Arc::strong_count(&machine), 1, "seed {seed}: something keeps the machine");
}

#[tokio::test(start_paused = true)]
async fn whatever_happens_the_rules_hold_and_it_comes_up_again() {
    for seed in 0..4 {
        run(seed).await;
    }
}

/// More seeds, by hand: `LINK_SEEDS=1000 cargo test ... -- --ignored`.
#[tokio::test(start_paused = true)]
#[ignore = "a long run"]
async fn the_rules_hold_for_many_seeds() {
    let seeds = std::env::var("LINK_SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(200);
    for seed in 100..100 + seeds {
        run(seed).await;
    }
}
