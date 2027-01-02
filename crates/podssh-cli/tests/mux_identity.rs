//! What a program reads to know that a home and a machine are still those
//! that it made: the processes, and the hash of the settings; and `add
//! --replace`.
#![cfg(target_os = "linux")]

mod mux_ends_kit;
mod mux_home_kit;

use std::io::Write;
use std::time::Duration;

use mux_ends_kit::{exec as typed, lines, why, Held};
use mux_home_kit::{exec, runtime, wait, Lab};
use podssh_cli::mux::home::place::Who;
use serde_json::{json, Value};

const SOON: Duration = Duration::from_secs(20);

/// The hash as `docs/cli.md` tells a program to make it.
fn hash(lab: &Lab, silent: u64, given: bool, ahead: u64) -> Value {
    use sha2::{Digest, Sha256};
    let (words, key) = (lab.words(lab.port()), lab.key(&lab.dir));
    let form = json!(["m1", [], words, [], key, silent, given, 240, ahead, null]);
    let sum = Sha256::digest(form.to_string().as_bytes());
    sum.iter().map(|b| format!("{b:02x}")).collect::<String>().into()
}

#[test]
fn a_status_names_each_process_and_each_machine() {
    for shape in ["one", "each", "solo"] {
        let Some(lab) = Lab::new(2) else { return };
        lab.good(&["start", "--all", "--processes", shape]);
        let state = lab.all_up();
        let rows = state["processes"].as_array().unwrap();
        assert_eq!(rows.len(), if shape == "each" { 3 } else { 2 }, "{state}");
        assert_eq!((&rows[0]["role"], &rows[0]["pid"]), (&"guard".into(), &lab.pid(Who::Guard).into()));
        assert_eq!((&rows[0]["pid"], &rows[0]["start_time"]), (&state["pid"], &state["start_time"]));
        for row in rows {
            // The words of the system for the birth of that number.
            let stat = std::fs::read_to_string(format!("/proc/{}/stat", row["pid"])).unwrap();
            let ticks = stat.rsplit_once(") ").unwrap().1.split(' ').nth(19).unwrap();
            let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
            assert_eq!(row["start_time"], format!("{}/{ticks}", boot.trim()), "{row}");
            assert_eq!(row["version"], state["version"]);
        }
        for machine in state["machines"].as_array().unwrap() {
            let its = rows.iter().find(|row| row["role"] == "run" && row["pid"] == machine["pid"]).unwrap();
            assert_eq!(its["start_time"], machine["start_time"]);
            assert_eq!(its["machine"], if shape == "each" { machine["name"].clone() } else { Value::Null });
        }
        let before = lab.machine("m1");
        assert_eq!(before["settings_hash"], hash(&lab, 600, false, 3));
        lab.good(&["change", "m1", "--silent-limit", "9", "--ahead", "1"]);
        let after = lab.machine("m1");
        assert_eq!(after["settings_hash"], hash(&lab, 9, true, 1));
        assert_eq!(after["start_time"], before["start_time"], "a setting changes no process");
        if shape != "solo" {
            lab.good(&["restart"]);
            lab.all_up();
            assert_ne!(lab.machine("m1")["start_time"], before["start_time"]);
            assert_eq!(lab.machine("m1")["settings_hash"], after["settings_hash"]);
        }
        lab.good(&["stop", "--all"]);
        let (_, state) = lab.ask(&["status"]);
        let none = (&json!([]), &Value::Null, &Value::Null);
        assert_eq!((&state["processes"], &state["pid"], &state["start_time"]), none);
        assert_eq!(state["machines"][0]["settings_hash"], after["settings_hash"]);
    }
}

/// An older process that ends its commands is there to be seen. A guard that
/// stands still is named by its record.
#[test]
fn a_process_that_retires_or_hangs_is_named() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let (old, runtime) = (lab.pid(Who::All), runtime());
    let (fifo, began) = (lab.dir.join("fifo"), lab.dir.join("began"));
    assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut gate = std::fs::OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
    let command = format!("touch '{}'; read line < '{}'", began.display(), fifo.display());
    let rows = || lab.ask(&["status"]).1["processes"].as_array().unwrap().clone();
    std::thread::scope(|scope| {
        scope.spawn(|| runtime.block_on(exec(&lab.home, "m1", &command)));
        wait("the command began", SOON, || began.exists().then_some(()));
        lab.good(&["restart"]);
        let retiring: Vec<_> = rows().into_iter().filter(|row| row["role"] == "retiring").collect();
        assert_eq!((retiring.len(), &retiring[0]["pid"]), (1, &old.into()), "{retiring:?}");
        assert!(retiring[0]["start_time"].is_string());
        gate.write_all(b"go\n").unwrap();
    });
    wait("it is gone", SOON, || (rows().len() == 2).then_some(()));
    let (_, before) = lab.ask(&["status"]);
    mux_home_kit::signal(lab.pid(Who::Guard), libc::SIGSTOP);
    let (_, state) = lab.ask(&["status"]);
    mux_home_kit::signal(lab.pid(Who::Guard), libc::SIGCONT);
    for field in ["pid", "start_time", "version", "processes"] {
        assert_eq!(state[field], before[field], "{field}");
    }
}

/// Another machine takes the name: what waits for the old one is not sent to
/// either. The same words are no other machine.
#[test]
fn a_replaced_machine_takes_its_queue_along() {
    let Some(lab) = Lab::new(1) else { return };
    let (gate, ran) = (Held::new(&lab, "dial"), lab.dir.join("ran"));
    lab.put(&["change", "m1"], &lab.program_way("blocked", &gate.command(75)));
    lab.good(&["start", "--all"]);
    let key = lab.key(&lab.dir);
    let words = lab.words(lab.port());
    let add = |flags: &[&str]| {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        lab.ask(&[&["add", "m1", "--host-key", &key], flags, &["--"], &words].concat())
    };
    let command = format!("echo ran >> '{}'", ran.display());
    std::thread::scope(|scope| {
        let waits = scope.spawn(|| typed(&lab, &["m1", &command]));
        wait("it waits", SOON, || (lab.machine("m1")["sessions_waiting"] == 1).then_some(()));
        let (code, no) = add(&[]);
        assert!(code == 78 && no["error"].as_str().unwrap().contains("--replace"), "{no}");
        assert_eq!(add(&["--replace"]).0, 0);
        assert_eq!(why(&waits.join().unwrap()), (69, false, "not_running"));
    });
    assert_eq!((typed(&lab, &["m1", "exit 3"]).0, lines(&ran)), (3, 0));
    let mut held = Held::new(&lab, "held");
    let long = held.command(6);
    std::thread::scope(|scope| {
        let runs = scope.spawn(|| typed(&lab, &["m1", &long]));
        held.has_begun(1);
        assert_eq!((add(&[]).0, add(&["--replace"]).0), (0, 0));
        assert_eq!(add(&["--replace", "--idle-limit", "5m"]).0, 0);
        held.let_go();
        assert_eq!(runs.join().unwrap().0, 6, "a setting ends nothing");
    });
}

/// A client picked its machine, then waited before its first request or a
/// retry. Neither stream may reach a replacement by the same name.
#[test]
fn a_replacement_rejects_a_late_request_and_a_retry() {
    use podssh_cli::mux::home::{client, wire};
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let runtime = runtime();
    let (home, name) = client::machine_of(&lab.home.dir, "m1").unwrap();
    let mut talk = runtime.block_on(client::reach(&home, &name, SOON)).unwrap();
    let words = lab.words(lab.forward_port());
    lab.put(&["add", "--replace", "m1", "--host-key", &lab.key(&lab.dir)], &words);
    let answer = runtime.block_on(async {
        tokio::time::timeout(SOON, talk.ask(&wire::request("check", Value::Null))).await.unwrap().unwrap()
    });
    assert_eq!(answer["reason_code"], "not_running");
    let fail = runtime.block_on(client::reach(&home, &name, SOON)).err().unwrap();
    assert_eq!(fail.exit, 69);
}

/// The guard and its child still belong to the home as they finish a command
/// beside a new start.
#[test]
fn a_status_counts_those_finishing_after_the_owner_ended() {
    let Some(lab) = Lab::new(1) else { return };
    let mut owner = mux_ends_kit::Owner::new();
    lab.good(&["start", "--all", "--while-pid", &owner.pid(), "--wait", "30"]);
    let before = lab.all_up();
    let mut held = Held::new(&lab, "held");
    let command = held.command(6);
    let after = std::thread::scope(|scope| {
        let run = scope.spawn(|| typed(&lab, &["m1", &command]));
        held.has_begun(1);
        owner.ends();
        wait("the home ended", SOON, || lab.home.stopped().exists().then_some(()));
        lab.start();
        let after = lab.all_up();
        held.let_go();
        assert_eq!(run.join().unwrap().0, 6);
        after
    });
    for old in before["processes"].as_array().unwrap() {
        assert!(after["processes"].as_array().unwrap().iter().any(|p| {
            p["role"] == "retiring" && ["pid", "start_time", "version"].iter().all(|key| p[key] == old[key])
        }));
    }
    wait("the old processes ended", SOON, || (lab.good(&["status"])["processes"].as_array()?.len() == 2).then_some(()));
}
