//! The life of a home of `podssh mux` with real processes and a stock sshd: what a guard, the process of the machines and both survive, what outlives
//! the starter, and what the commands answer. The change of a running
//! program is in `mux_takeover.rs`.
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::io::Read;
use std::process::Stdio;
use std::time::{Duration, Instant};

use mux_home_kit::{exec, runtime, signal, wait, zombies, Lab, KEY};
use podssh_cli::mux::home::place::Who;
use serde_json::Value;

const SOON: Duration = Duration::from_secs(20);

/// Each command answers with one document of version 1 and its exit code,
/// also where it is refused; and a question starts nothing.
#[test]
fn the_commands_answer_as_the_contract_says() {
    let lab = Lab::new(0).unwrap();
    lab.good(&["add", "m1", "--host-key", KEY, "u@h.invalid"]);
    for (words, code, reason, kind) in [
        (&["add", "x", "u@h"][..], 78, "host_key_missing", "refused"),
        (&["add", "x", "--host-key", "ssh-ed25519 AAAA", "u@h"], 78, "config_bad", "refused"),
        (&["add", "m1", "--host-key", KEY, "u@other"], 78, "config_bad", "refused"),
        (&["add", "x", "--host-key", KEY], 64, "usage", "usage"),
        (&["add", "x", "--host-key", KEY, "u@h", "uptime"], 64, "usage", "usage"),
        (&["add", "x", "--host-key", KEY, "-p", "22", "u@h"], 64, "usage", "usage"),
        (&["change", "nobody", "--ahead", "1"], 78, "no_such_machine", "refused"),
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
                  dial_limit_s answer_limit_s dial_hangs_since host_key version pid retiring taking_over"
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
    let Some(lab) = Lab::new(3) else { return };
    lab.start();
    let others = |state: &Value| -> Vec<Value> {
        let machines = state["machines"].as_array().unwrap().iter();
        machines
            .filter(|m| m["name"] == "m1" || m["name"] == "m3")
            .map(|m| serde_json::json!([m["pid"], m["since"], m["drops"]]))
            .collect()
    };
    let before = lab.all_up();
    let runtime = runtime();
    let home = lab.home.clone();
    let long = runtime.spawn(async move { exec(&home, "m1", "sleep 3; echo whole").await });
    // A setting: the same connection. Another key: the old one ends, and the
    // machine is refused, never taken with the key that it has.
    let since = lab.machine("m2")["since"].clone();
    assert_eq!(lab.good(&["change", "m2", "--silent-limit", "2m", "--alias", "two"])["applied"], true);
    let changed = lab.machine("two");
    assert_eq!((&changed["silent_limit_s"], &changed["since"]), (&120.into(), &since));
    let old_key = changed["host_key"].clone();
    lab.good(&["change", "m2", "--host-key", KEY]);
    let refused =
        wait("the other key is refused", SOON, || Some(lab.machine("m2")).filter(|m| m["state"] == "refused"));
    assert_ne!(refused["host_key"], old_key);
    assert_eq!((&refused["reason_code"], &refused["connected"]), (&"host_key_changed".into(), &false.into()));
    lab.add("M \u{f6} 4", &["--alias", "four"]);
    wait("the new one is up", SOON, || (lab.machine("four")["state"] == "up").then_some(()));
    assert_eq!(lab.machine("four")["name"], "M \u{f6} 4");
    lab.good(&["tunnel", "add", "m2", "-R", "9:localhost:9"]);
    lab.good(&["remove", "m2"]);
    let after = lab.all_up();
    assert_eq!(after["machines"].as_array().unwrap().len(), 3);
    assert_eq!(others(&before), others(&after));
    assert_eq!(runtime.block_on(long).unwrap().unwrap().out, "whole");
    assert_eq!(lab.good(&["tunnel", "list"])["tunnels"].as_array().unwrap().len(), 0);
}

/// A tunnel is kept once, by its place; one that would listen where another
/// does is refused.
#[test]
fn a_tunnel_is_added_and_removed_while_the_home_runs() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let port = lab.forward_port();
    let spec = format!("{port}:localhost:{}", lab.port());
    let other = format!("{port}:localhost:1");
    let added = lab.good(&["tunnel", "add", "m1", "-R", &spec]);
    assert_eq!(added["applied"], true, "{added}");
    lab.good(&["tunnel", "add", "m1", "-R", &spec]);
    let (code, twice) = lab.ask(&["tunnel", "add", "m1", "-R", &other]);
    assert_eq!((code, &twice["reason_code"]), (78, &"port_held".into()), "{twice}");
    assert_eq!(lab.good(&["tunnel", "list", "m1"])["tunnels"].as_array().unwrap().len(), 1);
    lab.good(&["tunnel", "remove", "m1", "-R", &port.to_string()]);
    assert_eq!(lab.good(&["tunnel", "list", "m1"])["tunnels"].as_array().unwrap().len(), 0);
}

/// Kill -9 of the guard, of the process of the machines, and of both at
/// once; with one process for all, and with one for each.
#[test]
fn whoever_is_killed_comes_back_and_the_others_live_on() {
    for (each, count) in [("one", 2), ("each", 3)] {
        let Some(lab) = Lab::new(2) else { return };
        lab.good(&["start", "--all", "--processes", each]);
        lab.all_up();
        let who = |name: &'static str| if each == "one" { Who::All } else { Who::Machine(name) };
        let again = |what: Who<'static>, old: i32| {
            wait("it runs again", SOON, || lab.home.held(what).then(|| lab.pid(what)).filter(|p| *p != old))
        };
        let (guard, one) = (lab.pid(Who::Guard), lab.pid(who("m1")));
        lab.kill(one);
        let new_one = again(who("m1"), one);
        lab.all_up();
        assert_eq!(lab.pid(Who::Guard), guard);
        assert_eq!(zombies(guard), 0, "the guard left a zombie");

        let since = lab.machine("m1")["since"].clone();
        lab.kill(guard);
        let new_guard = again(Who::Guard, guard);
        assert_eq!((lab.pid(who("m1")), &lab.machine("m1")["since"]), (new_one, &since), "a machine was touched");
        // The new guard has adopted it: it starts again what ends now.
        let two = lab.pid(who("m2"));
        lab.kill(two);
        let new_two = again(who("m2"), two);
        lab.all_up();

        lab.kill(new_guard);
        lab.kill(new_two);
        if each == "one" {
            // Nobody is left who could look: the next call does.
            runtime().block_on(exec(&lab.home, "m1", "true")).unwrap();
        }
        let last = again(Who::Guard, new_guard);
        again(who("m2"), new_two);
        lab.all_up();
        assert_eq!(lab.processes().len(), count, "{each}: {:?}\n{}", lab.processes(), lab.log());
        assert_eq!(zombies(last), 0);
    }
}

/// The home changes its shape while it runs, both ways.
#[test]
fn a_home_changes_between_one_process_and_one_for_each() {
    let Some(lab) = Lab::new(3) else { return };
    lab.start();
    for (each, count) in [("each", 4), ("one", 2)] {
        lab.good(&["start", "--all", "--processes", each]);
        wait("the processes of the new shape", SOON, || (lab.processes().len() == count).then_some(()));
        lab.all_up();
        assert_eq!(runtime().block_on(exec(&lab.home, "m2", "echo here")).unwrap().out, "here");
    }
}

/// A fault of the program in the task of one machine: that one starts again
/// by itself, and the commands of the others are not cut.
#[test]
fn a_fault_in_one_machine_ends_no_other() {
    let Some(lab) = Lab::new(3) else { return };
    lab.start();
    let (process, runtime) = (lab.pid(Who::All), runtime());
    let long: Vec<_> = ["m1", "m3"]
        .into_iter()
        .map(|name| {
            let home = lab.home.clone();
            runtime.spawn(async move { exec(&home, name, "sleep 4; echo whole").await })
        })
        .collect();
    let since = lab.machine("m1")["since"].clone();
    std::fs::write(&lab.panic, "m2").unwrap();
    // Another way of the machine makes it dial, which is where it breaks.
    let port = lab.machine("m2")["pid"].clone();
    assert_eq!(port, process);
    lab.good(&["change", "m2", "--fallback", "--direct -F none -p 1 nobody@127.0.0.1"]);
    wait("the fault", SOON, || lab.log().contains("m2: a fault of the program").then_some(()));
    lab.all_up();
    assert_eq!(runtime.block_on(exec(&lab.home, "m2", "echo back")).unwrap().out, "back");
    for task in long {
        assert_eq!(runtime.block_on(task).unwrap().unwrap().out, "whole");
    }
    assert_eq!((lab.pid(Who::All), &lab.machine("m1")["since"]), (process, &since));
    let restarts = |name| lab.machine(name)["restarts"].clone();
    assert_eq!((restarts("m1"), restarts("m2")), (0.into(), 1.into()));
}

/// Each of them is killed: any call that needs the home brings it back, a
/// question does not.
#[test]
fn a_home_that_was_killed_as_a_whole_is_started_by_a_call() {
    let Some(lab) = Lab::new(2) else { return };
    lab.start();
    for pid in lab.processes() {
        lab.kill(pid);
    }
    wait("all are gone", SOON, || lab.processes().is_empty().then_some(()));
    assert_eq!(lab.ask(&["status"]).0, 69);
    assert!(lab.processes().is_empty());
    assert_eq!(runtime().block_on(exec(&lab.home, "m1", "exit 7")).unwrap().code, 7);
    lab.all_up();
}

/// Many starts at once make one guard; after a stop nobody starts one.
#[test]
fn starts_at_once_make_one_guard_and_a_stop_holds() {
    let Some(lab) = Lab::new(2) else { return };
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
    assert_eq!(lab.processes().len(), 2);
    let held = lab.good(&["stop", "m1"]);
    assert_eq!(held["was_running"], true);
    std::thread::sleep(Duration::from_millis(1500));
    let stopped = lab.machine("m1");
    assert_eq!((&stopped["state"], &stopped["reason_code"]), (&"down".into(), &"not_running".into()));
    assert!(runtime().block_on(exec(&lab.home, "m1", "true")).unwrap_err().contains("was stopped"));
    assert_eq!(lab.machine("m2")["state"], "up");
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
    let Some(lab) = Lab::new(2) else { return };
    // A shell with a descriptor of its own, whose whole group is killed.
    let line = format!(
        "exec 7>&1; {} mux --home {} start --all; echo done; sleep 60",
        mux_home_kit::program(),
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
    assert_eq!(pids.len(), 2, "{}", lab.log());
    for pid in pids {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let fields: Vec<&str> = stat.rsplit_once(") ").unwrap().1.split(' ').collect();
        assert_eq!((fields[3], fields[4]), (pid.to_string().as_str(), "0"), "its own session, and no terminal: {stat}");
    }
}

/// Ten of forty processes hang, where each machine has one, or the one that
/// has them all: the state comes within a second, and says which do not
/// answer.
#[test]
fn a_status_comes_within_a_second_also_when_processes_hang() {
    for (each, hangs) in [("each", 10), ("one", 40)] {
        let Some(lab) = Lab::new(40) else { return };
        lab.good(&["start", "--all", "--processes", each]);
        lab.all_up();
        let spec = format!("{}:localhost:{}", lab.forward_port(), lab.port());
        lab.good(&["tunnel", "add", "m1", "-R", &spec]);
        let names: Vec<String> = (1..=10).map(|n| format!("m{n}")).collect();
        let hung: Vec<i32> = match each {
            "one" => vec![lab.pid(Who::All)],
            _ => names.iter().map(|name| lab.pid(Who::Machine(name))).collect(),
        };
        hung.iter().for_each(|pid| signal(*pid, libc::SIGSTOP));
        for words in [&["status"][..], &["tunnel", "list"]] {
            // The question waits 0.6 s for those that hang; the rest is the
            // start of its process, which a busy host makes long now and then.
            // A wait that is in the program is in each try.
            let mut tries = Vec::new();
            while tries.len() < 5 && tries.iter().all(|took| *took >= Duration::from_secs(1)) {
                let began = Instant::now();
                let (code, value) = lab.ask(words);
                tries.push(began.elapsed());
                assert_eq!((code, &value["running"]), (0, &true.into()));
            }
            eprintln!("{each} {words:?}: {tries:?}");
            assert!(tries.last().unwrap() < &Duration::from_secs(1), "{each} {words:?} took {tries:?}");
        }
        let state = lab.ask(&["status"]).1;
        let of = |is: &str| state["machines"].as_array().unwrap().iter().filter(|m| m["state"] == is).count();
        assert_eq!((of("no_answer"), of("up")), (hangs, 40 - hangs), "{state}");
        assert_eq!(state["machines"][0]["pid"], hung[0]);
        hung.iter().for_each(|pid| signal(*pid, libc::SIGCONT));
        lab.all_up();
    }
}

/// No option of a machine is in the log, as it can hold a secret.
#[test]
fn the_log_shows_no_option_of_a_machine() {
    let Some(lab) = Lab::new(1) else { return };
    lab.good(&["add", "s", "--host-key", KEY, "--", "-o", "SetEnv=TOKEN=hush-hush", "u@away.invalid"]);
    lab.good(&["start", "--all"]);
    wait("the machine is away", SOON, || (lab.machine("s")["failed_tries"] != 0).then_some(()));
    lab.good(&["restart"]);
    lab.kill(lab.pid(Who::All));
    wait("the machine is away", SOON, || lab.home.held(Who::All).then_some(()));
    let log = lab.log();
    assert!(log.contains(" s: "), "{log}");
    assert!(!log.contains("hush") && !log.contains("TOKEN"), "{log}");
}
