//! A machine of a home whose time ends (`--valid-until`), and one that nobody
//! uses (`--idle-limit`), on a stock sshd.
#![cfg(target_os = "linux")]

mod mux_ends_kit;
mod mux_home_kit;

use std::time::{Duration, Instant};

use mux_ends_kit::{by_program, exec, last_pid, lines, now, why, Held, SOON};
use mux_home_kit::{alive, wait, Lab};

/// A command before the end runs on after it, one after it is not sent, and
/// the connection and its program go with the last command. `change` gives
/// more time, and the machine is there again.
#[test]
fn nothing_new_goes_out_after_the_end_and_what_runs_goes_on() {
    let Some(lab) = Lab::new(2) else { return };
    let pids = by_program(&lab, "m1");
    lab.start();
    let mut held = Held::new(&lab, "held");
    let command = held.command(5);
    std::thread::scope(|scope| {
        let runs = scope.spawn(|| exec(&lab, &["m1", &command]));
        held.has_begun(1);
        let end = (now() + 2).to_string();
        lab.good(&["change", "m1", "--valid-until", &end]);
        wait("the end", SOON, || (lab.machine("m1")["state"] == "expired").then_some(()));
        let row = lab.machine("m1");
        assert_eq!((&row["connections"], &row["connected"]), (&1.into(), &false.into()), "{row}");
        assert!(row["valid_until"].as_str().is_some_and(|at| at.ends_with('Z')), "{row}");
        for _ in 0..3 {
            assert_eq!(why(&exec(&lab, &["m1", &command])), (77, false, "expired"));
        }
        let (code, check) = lab.ask(&["check", "m1"]);
        assert_eq!((code, &check["reason_code"]), (77, &"expired".into()), "{check}");
        let (code, tunnel) = lab.ask(&["tunnel", "add", "m1", "-D", "1"]);
        assert_eq!((code, &tunnel["reason_code"]), (77, &"expired".into()), "{tunnel}");
        assert_eq!(exec(&lab, &["m2", "exit 3"]).0, 3, "another machine has its own time");
        held.let_go();
        assert_eq!(runs.join().unwrap().0, 5);
    });
    wait("the connection and its program end", SOON, || {
        (lab.machine("m1")["connections"] == 0 && !alive(last_pid(&pids))).then_some(())
    });
    assert_eq!((held.runs(), lines(&pids)), (1, 1), "no command ran after the end, and nothing was dialed");
    lab.good(&["change", "m1", "--valid-until", "none"]);
    assert_eq!(exec(&lab, &["m1", "exit 4"]).0, 4);
    assert_eq!(lines(&pids), 2);
}

/// A command that waits for its machine as the time ends hears the end, and
/// never runs, also once the machine is there.
#[test]
fn a_command_that_waits_at_the_end_is_not_sent() {
    let Some(lab) = Lab::new(1) else { return };
    let (gate, ran) = (Held::new(&lab, "dial"), lab.dir.join("ran"));
    lab.put(&["change", "m1"], &lab.program_way("blocked", &gate.command(75)));
    lab.good(&["start", "--all"]);
    let command = format!("echo ran >> '{}'", ran.display());
    std::thread::scope(|scope| {
        let waits = scope.spawn(|| exec(&lab, &["m1", &command]));
        wait("it waits", SOON, || (lab.machine("m1")["sessions_waiting"] == 1).then_some(()));
        lab.good(&["change", "m1", "--valid-until", &(now() + 1).to_string()]);
        assert_eq!(why(&waits.join().unwrap()), (77, false, "expired"));
    });
    lab.put(&["change", "m1", "--valid-until", "none"], &lab.words(lab.port()));
    assert_eq!(exec(&lab, &["m1", "true"]).0, 0);
    assert_eq!(lines(&ran), 0);
}

/// A time of the past is taken. With nothing running it starts nothing.
#[test]
fn a_time_of_the_past_is_an_end() {
    let Some(lab) = Lab::new(0) else { return };
    let target = std::net::Ipv4Addr::LOCALHOST.to_string();
    let words = ["--", "--direct", &target];
    let add = |name: &str, end: &str| {
        lab.ask(&[&["add", name, "--host-key", mux_home_kit::KEY, "--valid-until", end], &words[..]].concat())
    };
    assert_eq!(add("old", "1970-01-01T00:00:01Z").0, 0);
    let row = lab.machine("old");
    assert_eq!((&row["state"], &row["valid_until"]), (&"expired".into(), &"1970-01-01T00:00:01Z".into()), "{row}");
    assert_eq!(why(&exec(&lab, &["old", "true"])), (77, false, "expired"));
    assert!(lab.processes().is_empty());
    for bad in ["tomorrow", "2027-02-30T00:00:00Z", "1798859045000"] {
        let (code, no) = add("new", bad);
        assert_eq!((code, &no["reason_code"]), (64, &"usage".into()), "{no}");
    }
}

/// Nobody uses it: the connection and its program go. The next command dials
/// and runs once, also after repeated idle periods.
#[test]
fn a_machine_that_nobody_uses_rests_until_the_next_command() {
    let Some(lab) = Lab::new(1) else { return };
    let (pids, ran) = (by_program(&lab, "m1"), lab.dir.join("ran"));
    lab.good(&["change", "m1", "--idle-limit", "1"]);
    lab.start();
    let rests = || {
        wait("it rests", SOON, || {
            let row = lab.machine("m1");
            (row["state"] == "idle" && row["connections"] == 0).then_some(row)
        })
    };
    assert_eq!(rests()["idle_limit_s"], 1);
    wait("its program ends", SOON, || (!alive(last_pid(&pids))).then_some(()));
    let (code, check) = lab.ask(&["check", "m1"]);
    assert_eq!((code, &check["reason_code"]), (75, &"idle".into()), "{check}");
    assert_eq!(lines(&pids), 1, "a question is no use");

    let command = format!("echo ran >> '{}'", ran.display());
    for _ in 0..3 {
        rests();
        assert_eq!(exec(&lab, &["m1", &command]).0, 0);
    }
    assert_eq!(lines(&ran), 3);
    assert!(lines(&pids) > 2, "it never rested");
    let stays_up = || {
        let began = Instant::now();
        wait("the connection stays up past the idle limit", SOON, || {
            assert_eq!(lab.machine("m1")["state"], "up");
            (began.elapsed() > Duration::from_secs(3)).then_some(())
        });
    };
    let mut held = Held::new(&lab, "held");
    let long = held.command(6);
    std::thread::scope(|scope| {
        let runs = scope.spawn(|| exec(&lab, &["m1", &long]));
        held.has_begun(1);
        stays_up();
        assert_eq!(lab.machine("m1")["state"], "up", "a command runs");
        held.let_go();
        assert_eq!(runs.join().unwrap().0, 6);
    });
    rests();
    let port = lab.forward_port().to_string();
    lab.good(&["tunnel", "add", "m1", "-D", &port]);
    wait("a tunnel wants it", SOON, || (lab.machine("m1")["state"] == "up").then_some(()));
    stays_up();
    assert_eq!(lab.machine("m1")["state"], "up");
}

/// A command waiting for its first channel still needs the open connection.
#[test]
fn waiting_for_a_channel_keeps_the_link() {
    let Some(lab) = Lab::new(1) else { return };
    let pids = by_program(&lab, "m1");
    lab.good(&["change", "m1", "--ahead", "0"]);
    lab.start();
    let carrier = last_pid(&pids);
    struct Resume(i32);
    impl Drop for Resume {
        fn drop(&mut self) {
            mux_home_kit::signal(self.0, libc::SIGCONT);
        }
    }
    std::thread::scope(|scope| {
        mux_home_kit::signal(carrier, libc::SIGSTOP);
        let resume = Resume(carrier);
        let pending = scope.spawn(|| exec(&lab, &["--wait", "10", "m1", "true"]));
        wait("a command wants a channel", SOON, || (lab.machine("m1")["sessions_waiting"] == 1).then_some(()));
        lab.good(&["change", "m1", "--idle-limit", "1"]);
        let start = Instant::now();
        let dials = wait("the idle deadline passed", SOON, || {
            let count = lines(&pids);
            (count > 1 || start.elapsed() >= Duration::from_millis(2300)).then_some(count)
        });
        drop(resume);
        let result = pending.join().unwrap();
        assert_eq!(dials, 1, "the waiting command lost its connection");
        assert_eq!(result.0, 0);
    });
}
