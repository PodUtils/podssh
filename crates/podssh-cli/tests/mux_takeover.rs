//! A new program takes the place of the one that runs, machine by machine,
//! under load and with a crash at each step (`src/mux/home/takeover.rs`).
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::time::{Duration, Instant};

use mux_home_kit::{alive, wait, zombies, Lab};
use podssh_cli::mux::home::place::Who;
use podssh_cli::mux::home::{client, wire};
use serde_json::{json, Value};

const SOON: Duration = Duration::from_secs(20);

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

/// 200 short requests and one long one over each of 20 changes: each is
/// answered, once, and the long one by the process that took it.
#[test]
fn nothing_is_cut_by_a_change_under_load() {
    let lab = Lab::new(1);
    lab.start();
    lab.good(&["tunnel", "add", "m1", "-R", "8022:localhost:22"]);
    let guard = lab.pid(Who::Guard);
    let runtime = runtime();
    let (mut slowest, mut changes) = (Duration::ZERO, Vec::new());
    for round in 0..20 {
        let old = lab.pid(Who::Machine("m1"));
        let home = lab.home.clone();
        let long = runtime.spawn(async move {
            let mut talk = client::reach(&home, "m1", SOON).await.unwrap();
            let request = wire::request("stream", json!({"ms": 1500}));
            talk.send(podssh_cli::mux::frame::Kind::Request, &request).await.unwrap();
            let mut seen = 0;
            loop {
                match talk.frames.next(&mut talk.stream).await.unwrap().expect("the stream was cut") {
                    (podssh_cli::mux::frame::Kind::Stdout, body) => {
                        assert_eq!(body, seen.to_string().as_bytes());
                        seen += 1;
                    }
                    (_, body) => return (seen, serde_json::from_slice::<Value>(&body).unwrap()),
                }
            }
        });
        std::thread::sleep(Duration::from_millis(50));
        let short: Vec<_> = (0..200u64)
            .map(|n| {
                let home = lab.home.clone();
                runtime.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(n * 5)).await;
                    let began = Instant::now();
                    let mut talk = client::reach(&home, "m1", SOON).await.unwrap();
                    // Asked once: an answer that does not come is a failure.
                    let answer = talk.ask(&wire::request("work", json!({"ms": n % 40}))).await;
                    (answer.map(|a| a["pid"].as_i64().unwrap()), began.elapsed())
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(100));
        let began = Instant::now();
        lab.good(&["restart"]);
        changes.push(began.elapsed());
        let new = lab.pid(Who::Machine("m1"));
        assert_ne!(new, old, "round {round}");
        let mut by = [0, 0];
        for task in short {
            let (answer, took) = runtime.block_on(task).unwrap();
            let pid = answer.unwrap_or_else(|e| panic!("round {round}: a request was lost: {e}"));
            by[usize::from(pid == i64::from(new))] += 1;
            slowest = slowest.max(took);
        }
        assert!(by[0] > 0 && by[1] > 0, "the change was not under the load: {by:?}");
        let (seen, end) = runtime.block_on(long).unwrap();
        assert_eq!((&end["count"], &end["pid"]), (&json!(seen), &json!(old)), "round {round}");
        assert_eq!(lab.good(&["tunnel", "list"])["tunnels"][0]["up"], true);
        wait("the old process ended", SOON, || (!alive(old)).then_some(()));
    }
    assert_eq!(lab.pid(Who::Guard), guard, "the same program needs no new guard");
    assert_eq!(zombies(guard), 0);
    changes.sort();
    eprintln!("a change took {:?} (median), the slowest request {slowest:?}", changes[10]);
    assert!(slowest < Duration::from_secs(2), "{slowest:?}");
}

/// A crash at each step of the change: the machine always has a process
/// that answers within a moment, its tunnel is up, and one process is left.
#[test]
fn a_crash_at_any_step_leaves_the_machine_served() {
    // Whether the process that was there before goes on.
    for (step, old_goes_on) in [
        ("new:start", Some(true)),
        ("new:connected", Some(true)),
        ("new:asked", Some(true)),
        ("new:released", Some(true)),
        ("new:locked", Some(true)),
        ("new:published", Some(true)),
        ("new:recorded", Some(true)),
        // The new process was told to have the name; it died after that.
        ("new:taken", Some(false)),
        ("old:asked", Some(false)),
        ("old:held", Some(false)),
        ("old:released", Some(false)),
        ("old:answered", Some(false)),
        ("old:taken", Some(false)),
        ("old:draining", Some(false)),
    ] {
        let lab = Lab::new(1);
        lab.start();
        lab.good(&["tunnel", "add", "m1", "-R", "8022:localhost:22"]);
        let old = lab.pid(Who::Machine("m1"));
        std::fs::write(&lab.crash, step).unwrap();
        let mut restart = lab.command(&["restart"]).spawn().unwrap();
        let runtime = runtime();
        let request = wire::request("work", json!({"ms": 1}));
        let mut slowest = Duration::ZERO;
        while restart.try_wait().unwrap().is_none() {
            let began = Instant::now();
            let answer = runtime.block_on(client::request(&lab.home, "m1", &request, SOON));
            assert!(answer.is_ok(), "{step}: {answer:?}\n{}", lab.log());
            slowest = slowest.max(began.elapsed());
        }
        // The old process may reach its last steps after the answer.
        wait("the step was reached", SOON, || (!lab.crash.exists()).then_some(()));
        assert!(slowest < Duration::from_secs(3), "{step}: a client waited {slowest:?}\n{}", lab.log());
        wait("the tunnel is up", SOON, || (lab.ask(&["tunnel", "list"]).1["tunnels"][0]["up"] == true).then_some(()));
        wait("two processes are left", SOON, || (lab.processes().len() == 2).then_some(()));
        let now = lab.pid(Who::Machine("m1"));
        assert_eq!(Some(now == old), old_goes_on, "{step}\n{}", lab.log());
        let state = lab.machine("m1");
        assert_eq!((&state["retiring"], &state["taking_over"]), (&false.into(), &false.into()), "{step} {state}");
        // The next change works.
        lab.good(&["restart"]);
        assert_ne!(lab.pid(Who::Machine("m1")), now, "{step}\n{}", lab.log());
        eprintln!("{step}: a client waited at most {slowest:?}");
    }
}

/// Two calls at once: both say that it is done, and one did it.
#[test]
fn two_restarts_at_once_are_one_change() {
    let lab = Lab::new(6);
    lab.start();
    let calls: Vec<_> = (0..2).map(|_| lab.command(&["restart"]).spawn().unwrap()).collect();
    for call in calls {
        let (code, value) = mux_home_kit::read(&call.wait_with_output().unwrap());
        assert_eq!(code, 0, "{value}\n{}", lab.log());
    }
    let log = lab.log();
    assert_eq!(log.lines().filter(|l| l.contains("] has the name")).count(), 6, "{log}");
}

/// Another program file: the guard becomes the new program in its own
/// process, so its children stay its own; and no machine misses a client.
#[test]
fn the_guard_becomes_the_new_program() {
    let mut lab = Lab::new(2);
    lab.start();
    let guard = lab.pid(Who::Guard);
    let copy = lab.dir.join("podssh-new");
    std::fs::copy(mux_home_kit::PROGRAM, &copy).unwrap();
    lab.env.push(("PODSSH_MUX_TEST_VERSION".into(), "9.9.9".into()));
    let mut words = lab.command(&["restart"]);
    let mut new = std::process::Command::new(&copy);
    new.args(words.get_args()).envs(words.get_envs().filter_map(|(k, v)| Some((k, v?))));
    let (code, value) = mux_home_kit::read(&new.output().unwrap());
    assert_eq!(code, 0, "{value}\n{}", lab.log());
    let _ = words.stdin(std::process::Stdio::null());
    assert_eq!(lab.pid(Who::Guard), guard);
    wait("the old processes ended", SOON, || (lab.processes().len() == 3).then_some(()));
    for pid in lab.processes() {
        let program = std::fs::read_link(format!("/proc/{pid}/exe")).unwrap();
        assert_eq!(program, copy, "{pid}");
    }
    assert_eq!(zombies(guard), 0);
    lab.kill(lab.pid(Who::Machine("m1")));
    lab.all_up();
    assert_eq!(zombies(guard), 0);
}

/// A process with another version of these messages is stopped, the new one
/// starts, and a line says that its commands ended.
#[test]
fn an_unknown_version_is_stopped_and_started_with_a_line() {
    let mut lab = Lab::new(1);
    lab.env.push(("PODSSH_MUX_TEST_TAKEOVER".into(), "7".into()));
    lab.start();
    let old = lab.pid(Who::Machine("m1"));
    // The guard gives its environment on, so the new version comes with a
    // guard of its own.
    lab.env.retain(|(name, _)| name != "PODSSH_MUX_TEST_TAKEOVER");
    let guard = lab.pid(Who::Guard);
    lab.kill(guard);
    wait("the guard ended", SOON, || (!alive(guard)).then_some(()));
    let value = lab.good(&["restart"]);
    let text = value["machines"][0]["text"].as_str().unwrap();
    assert!(text.contains("another version"), "{value}");
    assert_ne!(lab.pid(Who::Machine("m1")), old);
    lab.all_up();
}
