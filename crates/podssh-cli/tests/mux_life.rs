//! A home that ends by itself: unused (`start --until-idle`), or with the
//! process that it is for (`--while-pid`).
#![cfg(target_os = "linux")]

mod mux_ends_kit;
mod mux_home_kit;

use std::time::{Duration, Instant};

use mux_ends_kit::{exec, lines, why, Held, Owner, SOON};
use mux_home_kit::{alive, wait, Lab};
use podssh_cli::mux::home::place::Who;

/// Nothing of the home may be left after this.
const GONE: Duration = Duration::from_secs(40);
const SHAPES: [&str; 3] = ["one", "each", "solo"];

fn is_gone(lab: &Lab) {
    wait("no process is left", GONE, || lab.processes().is_empty().then_some(()));
    assert!(lab.home.stopped().exists());
    // As after `stop --all`, and until a start.
    assert_eq!(why(&exec(lab, &["m1", "true"])), (69, false, "not_running"));
    assert!(lab.processes().is_empty());
}

/// The process of the home ended, as a zombie too: nothing is left. A new
/// start is for nobody.
#[test]
fn a_home_ends_with_its_process() {
    for shape in SHAPES {
        let Some(lab) = Lab::new(2) else { return };
        let mut owner = Owner::new();
        lab.good(&["start", "--all", "--processes", shape, "--while-pid", &owner.pid()]);
        let state = lab.all_up();
        assert_eq!(state["while_pid"].to_string(), owner.pid());
        owner.ends();
        is_gone(&lab);
        drop(owner);
        lab.good(&["start", "--all"]);
        assert_eq!(lab.all_up()["while_pid"], serde_json::Value::Null);
        assert_eq!(lab.good(&["status"])["until_idle_s"], 0);
        assert_eq!(exec(&lab, &["m1", "exit 3"]).0, 3);
    }
}

#[test]
fn a_home_ends_when_nobody_uses_it() {
    for shape in SHAPES {
        let Some(lab) = Lab::new(2) else { return };
        lab.good(&["start", "--processes", shape, "--until-idle", "3"]);
        assert_eq!(lab.all_up()["until_idle_s"], 3);
        let mut held = Held::new(&lab, "busy");
        let command = held.command(3);
        let used = std::thread::scope(|scope| {
            let run = scope.spawn(|| exec(&lab, &["m2", &command]));
            held.has_begun(1);
            let began = Instant::now();
            wait("the command spans the idle limit", SOON, || {
                assert!(!run.is_finished());
                (began.elapsed() > Duration::from_secs(3)).then_some(())
            });
            let used = Instant::now();
            held.let_go();
            assert_eq!(run.join().unwrap().0, 3, "{shape}");
            used
        });
        is_gone(&lab);
        assert!(used.elapsed() >= Duration::from_secs(3), "{:?}", used.elapsed());
    }
}

/// A start of a home that was long unused is use, and a standing tunnel is.
#[test]
fn a_start_and_a_tunnel_are_use() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();

    lab.good(&["start", "--until-idle", "3"]);

    assert_eq!(exec(&lab, &["m1", "true"]).0, 0);
    let port = lab.forward_port().to_string();
    lab.good(&["tunnel", "add", "m1", "-D", &port]);
    let since = Instant::now();
    wait("a tunnel spans the idle limit", SOON, || {
        assert!(!lab.home.stopped().exists());
        (since.elapsed() > Duration::from_secs(4)).then_some(())
    });
    assert!(!lab.home.stopped().exists());
    lab.good(&["tunnel", "remove", "m1", "-D", &port]);
    is_gone(&lab);
}

/// What runs goes to its end after the home's own, which has its name and its
/// ports free at once: a new start serves beside it. The commands that wait
/// are not sent.
#[test]
fn a_new_start_does_not_wait_for_what_still_runs() {
    for shape in SHAPES {
        let Some(lab) = Lab::new(1) else { return };
        let port = lab.forward_port().to_string();
        lab.good(&["tunnel", "add", "m1", "-D", &port]);
        let mut owner = Owner::new();
        lab.good(&["start", "--all", "--processes", shape, "--while-pid", &owner.pid(), "--wait", "30"]);
        let mut held = Held::new(&lab, "held");
        let command = held.command(17);
        std::thread::scope(|scope| {
            let runs = scope.spawn(|| exec(&lab, &["m1", &command]));
            held.has_begun(1);
            owner.ends();
            wait("the home ended", SOON, || lab.home.stopped().exists().then_some(()));
            let asked = Instant::now();
            let next = Owner::new();
            lab.good(&["start", "--all", "--while-pid", &next.pid(), "--wait", "30"]);
            assert!(asked.elapsed() < SOON, "{:?}", asked.elapsed());
            assert_eq!(exec(&lab, &["m1", "exit 4"]).0, 4);
            wait("the tunnel has its port", SOON, || {
                let (_, rows) = lab.ask(&["tunnel", "list"]);
                (rows["tunnels"][0]["up"] == true).then_some(())
            });
            assert_eq!(held.runs(), 1);
            held.let_go();
            assert_eq!(runs.join().unwrap().0, 17, "{shape}");
            drop(next);
            wait("no process is left", GONE, || lab.processes().is_empty().then_some(()));
        });
    }
}

/// A client has selected its machine before the end but sends its command
/// after the engine has given up its name. It still receives a refusal.
#[test]
fn a_connected_client_gets_the_refusal_after_shutdown() {
    use podssh_cli::mux::home::client;
    let Some(lab) = Lab::new(1) else { return };
    let mut owner = Owner::new();
    lab.good(&["start", "--all", "--while-pid", &owner.pid(), "--wait", "30"]);
    let rt = mux_home_kit::runtime();
    let mut talk = rt.block_on(client::reach(&lab.home, "m1", SOON)).unwrap();
    owner.ends();
    wait("the engine gave up its name", SOON, || (!lab.home.held(Who::All)).then_some(()));
    let request = serde_json::json!({"schema": 1, "op": "exec", "command": "true"});
    let answer = rt.block_on(async { tokio::time::timeout(SOON, talk.ask(&request)).await.unwrap().unwrap() });
    assert_eq!(answer["reason_code"], "not_running");
}

/// A start at the moment of the end: what it says it started is there.
#[test]
fn a_start_at_the_moment_of_the_end_starts() {
    for shape in SHAPES {
        let Some(lab) = Lab::new(1) else { return };
        let mut owner = Owner::new();
        lab.good(&["start", "--all", "--processes", shape, "--while-pid", &owner.pid(), "--wait", "30"]);
        let pid = owner.pid().parse().unwrap();
        owner.ends();
        wait("the owner is a zombie", SOON, || (!alive(pid)).then_some(()));
        lab.good(&["start", "--all", "--wait", "30"]);
        assert_eq!(lab.all_up()["while_pid"], serde_json::Value::Null);
        assert_eq!(exec(&lab, &["--no-start", "m1", "exit 3"]).0, 3, "{shape}");
    }
}

/// Stop the engine while the guard asks it to finish. A concurrent start
/// must wait for the mark and start a new guard, even without --wait.
#[test]
fn a_start_during_finish_has_a_new_guard() {
    use mux_home_kit::signal;
    use podssh_cli::mux::home::place::is_held;
    let Some(lab) = Lab::new(1) else { return };
    let mut owner = Owner::new();
    lab.good(&["start", "--all", "--while-pid", &owner.pid(), "--wait", "30"]);
    let guard = lab.pid(Who::Guard);
    let engine = lab.pid(Who::All);
    signal(engine, libc::SIGSTOP);
    owner.ends();
    wait("the guard is asking the engine to finish", SOON, || is_held(&lab.home.file("lifetime.lock")).then_some(()));
    let start = lab.command(&["start", "--all"]).spawn().unwrap();
    signal(engine, libc::SIGCONT);
    let out = start.wait_with_output().unwrap();
    assert_eq!(mux_home_kit::read(&out).0, 0);
    assert_ne!(lab.pid(Who::Guard), guard);
    assert_eq!(lab.all_up()["while_pid"], serde_json::Value::Null);
    assert_eq!(exec(&lab, &["--no-start", "m1", "exit 3"]).0, 3);
}

/// `stop --all` ends also what such an end left running.
#[test]
fn a_stop_ends_what_still_runs() {
    let Some(lab) = Lab::new(1) else { return };
    let mut owner = Owner::new();
    lab.good(&["start", "--all", "--while-pid", &owner.pid(), "--wait", "30"]);
    let held = Held::new(&lab, "held");
    let command = held.command(0);
    std::thread::scope(|scope| {
        let runs = scope.spawn(|| exec(&lab, &["m1", &command]));
        held.has_begun(1);
        owner.ends();
        wait("the home ended", SOON, || lab.home.stopped().exists().then_some(()));
        wait("the guard gave up its name", SOON, || (!lab.home.held(Who::Guard)).then_some(()));
        assert!(!runs.is_finished(), "the command runs on");
        lab.good(&["stop", "--all"]);
        let (code, result) = runs.join().unwrap();
        assert_eq!((code, &result["sent"], &result["kind"]), (255, &true.into(), &"unknown".into()), "{result}");
        wait("no process is left", SOON, || lab.processes().is_empty().then_some(()));
    });
}

/// Commands that come in the moment of the end: each ran once and gave its
/// status, or was not sent and says so.
#[test]
fn a_command_at_the_moment_of_the_end_runs_once_or_is_not_sent() {
    let Some(lab) = Lab::new(1) else { return };
    let ran = lab.dir.join("ran");
    let command = format!("echo ran >> '{}'; exit 7", ran.display());
    let (mut good, mut refused) = (0, 0);
    for round in 0..8 {
        lab.good(&["start", "--until-idle", "1", "--wait", "30"]);
        if round > 1 {
            let began = Instant::now();
            wait("commands at the idle boundary", SOON, || {
                (began.elapsed() >= Duration::from_millis(900 + 25 * round)).then_some(())
            });
        }
        if round == 1 {
            wait("the stop mark", SOON, || lab.home.stopped().exists().then_some(()));
        }
        let ends: Vec<_> = std::thread::scope(|scope| {
            let all: Vec<_> = (0..6)
                .map(|_| {
                    let (lab, command) = (&lab, &command);
                    scope.spawn(move || exec(lab, &["m1", command]))
                })
                .collect();
            all.into_iter().map(|one| one.join().unwrap()).collect()
        });
        for end in &ends {
            match why(end) {
                (7, true, "none") => good += 1,
                (69, false, "not_running") => refused += 1,
                other => panic!("{other:?}: {}", end.1),
            }
        }
        assert_eq!(lines(&ran), good, "a command ran twice, or ran and was called unsent");
        is_gone(&lab);
    }
    println!("{good} ran, {refused} were refused");
    assert!(good > 0 && refused > 0);
}

/// The guard was killed, and with it the watch: the next one goes on with it.
#[test]
fn a_guard_that_was_killed_loses_no_end() {
    let Some(lab) = Lab::new(1) else { return };
    let mut owner = Owner::new();
    lab.good(&["start", "--all", "--while-pid", &owner.pid(), "--wait", "30"]);
    lab.kill(lab.pid(Who::Guard));
    owner.ends();
    is_gone(&lab);
    for bad in ["0", "x", "4294967290"] {
        let (code, no) = lab.ask(&["start", "--while-pid", bad]);
        assert_eq!((code, &no["reason_code"]), (64, &"usage".into()), "{no}");
    }
}
