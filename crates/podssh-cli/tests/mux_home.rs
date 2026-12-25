//! The life of a home of `podssh mux` with real processes, on the stand-in
//! engine: what a guard, a machine's process and both survive, what outlives
//! the starter, and what the commands answer. The change of a running
//! program is in `mux_takeover.rs`.
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::io::Read;
use std::process::Stdio;
use std::time::{Duration, Instant};

use mux_home_kit::{alive, signal, wait, zombies, Lab, KEY};
use podssh_cli::mux::home::place::Who;
use serde_json::Value;

const SOON: Duration = Duration::from_secs(20);

/// Each command answers with one document of version 1 and its exit code,
/// also where it is refused; and a question starts nothing.
#[test]
fn the_commands_answer_as_the_contract_says() {
    let lab = Lab::new(1);
    for (words, code, reason, kind) in [
        (&["add", "x", "u@h"][..], 78, "host_key_missing", "refused"),
        (&["add", "x", "--host-key", "ssh-ed25519 AAAA", "u@h"], 78, "config_bad", "refused"),
        (&["add", "m1", "--host-key", KEY, "u@other"], 78, "config_bad", "refused"),
        (&["add", "x", "--host-key", KEY], 64, "usage", "usage"),
        (&["add", "x", "--host-key", KEY, "u@h", "uptime"], 64, "usage", "usage"),
        (&["add", "x", "--host-key", KEY, "-p", "22", "u@h"], 64, "usage", "usage"),
        (&["change", "nobody", "--spares", "1"], 78, "no_such_machine", "refused"),
        (&["change", "m1"], 64, "usage", "usage"),
        (&["change", "m1", "--dial-limit", "soon"], 64, "usage", "usage"),
        (&["remove", "nobody"], 78, "no_such_machine", "refused"),
        (&["tunnel", "add", "m1", "-R", "0:localhost:22"], 64, "usage", "usage"),
        (&["tunnel", "remove", "m1", "-R", "99"], 64, "usage", "usage"),
        (&["start"], 64, "usage", "usage"),
        (&["status", "--all"], 64, "usage", "usage"),
        (&["autostart", "maybe"], 64, "usage", "usage"),
    ] {
        let (got, value) = lab.ask(words);
        assert_eq!(
            (got, &value["reason_code"], &value["kind"]),
            (code, &reason.into(), &kind.into()),
            "{words:?} {value}"
        );
        assert_eq!((&value["ok"], &value["schema"]), (&false.into(), &1.into()), "{words:?}");
        assert!(value["error"].as_str().is_some_and(|e| !e.is_empty()), "{words:?} {value}");
    }
    let (code, state) = lab.ask(&["status"]);
    assert_eq!((code, &state["running"], &state["ok"]), (69, &false.into(), &true.into()));
    let machine = state["machines"][0].as_object().unwrap();
    assert_eq!((&machine["state"], &machine["reason_code"]), (&"down".into(), &"not_running".into()));
    for field in "name state connected since silent_since round_trip_ms drops failed_tries waiting_reason reason_code \
                  dial_exit_code retry_at way way_name sessions_open sessions_waiting connections silent_limit_s \
                  dial_limit_s host_key version pid retiring taking_over"
        .split_whitespace()
    {
        assert!(machine.contains_key(field), "{field}");
    }
    assert!(machine["host_key"].as_str().unwrap().starts_with("SHA256:"), "the fingerprint, not the key");
    assert_eq!(lab.good(&["tunnel", "add", "m1", "-R", "8022:localhost:22"])["applied"], false);
    let (code, list) = lab.ask(&["tunnel", "list"]);
    assert_eq!((code, &list["running"]), (69, &false.into()));
    let tunnel = list["tunnels"][0].as_object().unwrap();
    for field in "machine kind spec remote_port local_port state up since last_error reason_code held_by held_by_name \
                  connections_open connections_total"
        .split_whitespace()
    {
        assert!(tunnel.contains_key(field), "{field}");
    }
    assert_eq!((&tunnel["remote_port"], &tunnel["local_port"]), (&8022.into(), &22.into()));
    assert!(lab.processes().is_empty(), "a question or a change started a process");
    assert_eq!(lab.good(&["stop", "--all"])["was_running"], false);
}

/// One machine is changed, added or removed; the process and the connection
/// of each other one stay the same.
#[test]
fn a_change_of_one_machine_does_not_touch_the_others() {
    let lab = Lab::new(3);
    lab.start();
    let others = |state: &Value| -> Vec<Value> {
        let machines = state["machines"].as_array().unwrap().iter();
        machines
            .filter(|m| m["name"] == "m1" || m["name"] == "m3")
            .map(|m| serde_json::json!([m["pid"], m["since"], m["drops"]]))
            .collect()
    };
    let before = lab.all_up();
    let old_key = lab.machine("m2")["host_key"].clone();
    let new_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAILM+rvN+ot98qgEN796jTiQfZfG1KaT0PtFDJ/XFSqti";
    assert_eq!(lab.good(&["change", "m2", "--host-key", new_key, "--silent-limit", "2m"])["applied"], true);
    let changed = lab.machine("m2");
    assert_ne!(changed["host_key"], old_key);
    assert_eq!(changed["silent_limit_s"], 120);
    assert_eq!(
        lab.good(&["add", "M \u{f6} 4", "--host-key", KEY, "--alias", "four", "--", "-p", "2", "u@h"])["applied"],
        true
    );
    lab.all_up();
    assert_eq!(lab.machine("four")["name"], "M \u{f6} 4");
    let gone = lab.pid(Who::Machine("m2"));
    lab.good(&["tunnel", "add", "m2", "-R", "9:localhost:9"]);
    lab.good(&["remove", "m2"]);
    assert!(!alive(gone));
    let after = lab.all_up();
    assert_eq!(after["machines"].as_array().unwrap().len(), 3);
    assert_eq!(others(&before), others(&after));
    assert_eq!(lab.good(&["tunnel", "list"])["tunnels"].as_array().unwrap().len(), 0);
}

/// A tunnel is up once it is added, and its place is free once `remove`
/// returned; the same place twice is refused.
#[test]
fn a_tunnel_is_added_and_removed_while_the_home_runs() {
    let lab = Lab::new(1);
    lab.start();
    let added = lab.good(&["tunnel", "add", "m1", "-R", "8022:localhost:22"]);
    assert_eq!((&added["applied"], &added["state"]), (&true.into(), &"up".into()), "{added}");
    lab.good(&["tunnel", "add", "m1", "-R", "8022:localhost:22"]);
    let (code, twice) = lab.ask(&["tunnel", "add", "m1", "-R", "8022:localhost:23"]);
    assert_eq!((code, &twice["reason_code"]), (78, &"port_held".into()), "{twice}");
    assert_eq!(lab.good(&["tunnel", "list", "m1"])["tunnels"].as_array().unwrap().len(), 1);
    lab.good(&["tunnel", "remove", "m1", "-R", "8022"]);
    assert_eq!(lab.good(&["tunnel", "add", "m1", "-R", "8022:localhost:23"])["state"], "up");
}

/// Kill -9 of the guard, of a machine's process, and of both at once.
#[test]
fn whoever_is_killed_comes_back_and_the_others_live_on() {
    let lab = Lab::new(2);
    lab.start();
    let (guard, one, two) = (lab.pid(Who::Guard), lab.pid(Who::Machine("m1")), lab.pid(Who::Machine("m2")));

    lab.kill(one);
    let new_one = wait("m1 runs again", SOON, || Some(lab.pid(Who::Machine("m1"))).filter(|p| *p != one));
    assert_eq!((lab.pid(Who::Guard), lab.pid(Who::Machine("m2"))), (guard, two));
    assert_eq!(zombies(guard), 0, "the guard left a zombie");

    lab.kill(guard);
    let new_guard = wait("a guard runs again", SOON, || {
        lab.home.held(Who::Guard).then(|| lab.pid(Who::Guard)).filter(|p| *p != guard)
    });
    assert_eq!((lab.pid(Who::Machine("m1")), lab.pid(Who::Machine("m2"))), (new_one, two), "a machine was touched");
    // The new guard has adopted them: it starts again what ends now.
    lab.kill(two);
    let new_two = wait("m2 runs again", SOON, || Some(lab.pid(Who::Machine("m2"))).filter(|p| *p != two));

    lab.kill(new_guard);
    lab.kill(new_two);
    let last = wait("both run again", SOON, || {
        let guard = lab.home.held(Who::Guard).then(|| lab.pid(Who::Guard)).filter(|p| *p != new_guard)?;
        lab.home.held(Who::Machine("m2")).then(|| lab.pid(Who::Machine("m2"))).filter(|p| *p != new_two)?;
        Some(guard)
    });
    assert_eq!(lab.pid(Who::Machine("m1")), new_one);
    assert_eq!(lab.processes().len(), 3, "one guard and two machines: {:?}", lab.processes());
    assert_eq!(zombies(last), 0);
}

/// Each of them is killed: any call that needs the home brings it back, a
/// question does not.
#[test]
fn a_home_that_was_killed_as_a_whole_is_started_by_a_call() {
    let lab = Lab::new(2);
    lab.start();
    for pid in lab.processes() {
        lab.kill(pid);
    }
    wait("all are gone", SOON, || lab.processes().is_empty().then_some(()));
    assert_eq!(lab.ask(&["status"]).0, 69);
    assert!(lab.processes().is_empty());
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let request = podssh_cli::mux::home::wire::request("work", serde_json::json!({"ms": 1}));
    let answer = runtime.block_on(podssh_cli::mux::home::client::request(&lab.home, "m1", &request, SOON)).unwrap();
    assert_eq!(answer["ok"], true);
    lab.all_up();
}

/// Many starts at once make one guard; after a stop nobody starts one.
#[test]
fn starts_at_once_make_one_guard_and_a_stop_holds() {
    let lab = Lab::new(2);
    let calls: Vec<_> = (0..12).map(|_| lab.command(&["start", "--all"]).spawn().unwrap()).collect();
    for call in calls {
        assert!(call.wait_with_output().unwrap().status.success());
    }
    lab.all_up();
    assert_eq!(
        lab.log().lines().filter(|l| l.contains(" guard [") && l.contains("starts, podssh")).count(),
        1,
        "{}",
        lab.log()
    );
    assert_eq!(lab.processes().len(), 3);
    let held = lab.good(&["stop", "m1"]);
    assert_eq!(held["was_running"], true);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(lab.processes().len(), 2, "a machine that was stopped came back");
    lab.good(&["start", "m1"]);
    lab.all_up();
    assert_eq!(lab.good(&["stop", "--all"])["was_running"], true);
    assert!(lab.processes().is_empty(), "{:?}", lab.processes());
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let request = podssh_cli::mux::home::wire::request("status", Value::Null);
    let fail = runtime.block_on(podssh_cli::mux::home::client::request(&lab.home, "m1", &request, SOON)).unwrap_err();
    assert_eq!((fail.exit, fail.code), (69, "not_running"));
    assert!(lab.processes().is_empty());
}

/// The processes hold nothing of the starter: its pipes end with it, its
/// process group takes none along, and no terminal is theirs.
#[test]
fn the_processes_outlive_the_starter_and_hold_nothing_of_it() {
    use std::os::unix::process::CommandExt;
    let lab = Lab::new(2);
    // A shell with a descriptor of its own, whose whole group is killed.
    let line = format!(
        "exec 7>&1; {} mux --home {} start --all; echo done; sleep 60",
        mux_home_kit::PROGRAM,
        lab.home.dir.display()
    );
    let mut shell = std::process::Command::new("sh");
    shell.args(["-c", &line]).process_group(0).stdout(Stdio::piped()).stdin(Stdio::null());
    let mut shell = shell.spawn().unwrap();
    lab.all_up();
    let mut text = String::new();
    let group = i32::try_from(shell.id()).unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        signal(-group, libc::SIGKILL);
    });
    let began = Instant::now();
    shell.stdout.take().unwrap().read_to_string(&mut text).unwrap();
    assert!(began.elapsed() < Duration::from_secs(10), "a process kept the starter's pipe");
    assert!(text.ends_with("done\n"), "{text:?}");
    let _ = shell.wait();
    let pids = lab.processes();
    assert_eq!(pids.len(), 3, "{}", lab.log());
    for pid in pids {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let fields: Vec<&str> = stat.rsplit_once(") ").unwrap().1.split(' ').collect();
        assert_eq!((fields[3], fields[4]), (pid.to_string().as_str(), "0"), "its own session, and no terminal: {stat}");
    }
}

/// Ten of forty processes hang; the state of all comes within a second, and
/// says which ones do not answer.
#[test]
fn a_status_comes_within_a_second_also_when_processes_hang() {
    let lab = Lab::new(40);
    lab.start();
    lab.good(&["tunnel", "add", "m1", "-R", "8022:localhost:22"]);
    let hung: Vec<i32> = (1..=10).map(|n| lab.pid(Who::Machine(&format!("m{n}")))).collect();
    hung.iter().for_each(|pid| signal(*pid, libc::SIGSTOP));
    for words in [&["status"][..], &["tunnel", "list"]] {
        let began = Instant::now();
        let (code, value) = lab.ask(words);
        let took = began.elapsed();
        assert_eq!((code, &value["running"]), (0, &true.into()));
        assert!(took < Duration::from_secs(1), "{words:?} took {took:?}");
    }
    let state = lab.ask(&["status"]).1;
    let of = |state_: &str| state["machines"].as_array().unwrap().iter().filter(|m| m["state"] == state_).count();
    assert_eq!((of("no_answer"), of("up")), (10, 30), "{state}");
    assert_eq!(state["machines"][0]["pid"], hung[0]);
    hung.iter().for_each(|pid| signal(*pid, libc::SIGCONT));
    lab.all_up();
}

/// No argument of a machine is in the log, as it can hold a secret.
#[test]
fn the_log_shows_no_argument_of_a_machine() {
    let lab = Lab::new(1);
    lab.good(&["add", "s", "--host-key", KEY, "--", "-o", "SetEnv=TOKEN=hush-hush", "u@secret-host"]);
    lab.start();
    lab.good(&["restart"]);
    lab.kill(lab.pid(Who::Machine("s")));
    lab.all_up();
    let log = lab.log();
    assert!(log.contains(" s ["), "{log}");
    assert!(!log.contains("hush") && !log.contains("secret-host"), "{log}");
}
