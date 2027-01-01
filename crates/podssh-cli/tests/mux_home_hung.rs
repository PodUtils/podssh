//! A home where the dial programs of some machines stand still, as stock `ssh`
//! does on a key agent that gives no answer: the others connect, who waits
//! hears why, the programs end at the limit of an answer, and a machine with
//! a further way gets there.
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::time::{Duration, Instant};

use mux_home_kit::{alive, wait, Lab};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The programs that stand still, by the pid that each wrote.
fn hung(lab: &Lab) -> Vec<i32> {
    let pids = std::fs::read_to_string(lab.dir.join("pids")).unwrap_or_default();
    pids.lines().filter_map(|pid| pid.parse().ok()).filter(|pid| alive(*pid)).collect()
}

#[test]
fn programs_that_stand_still_hold_no_other_machine_up() {
    let Some(lab) = Lab::new(2) else { return };
    // Before the two that are well, by their names and by their place.
    let pids = lab.dir.join("pids").display().to_string();
    let still = lab.program_way("still.sh", &format!("echo $$ >>{pids}; exec sleep 600\n"));
    for name in ["a1", "a2", "a3", "a4", "a5"] {
        lab.put(&["add", name, "--host-key", &lab.key(&lab.dir), "--answer-limit", "4"], &still);
    }
    let words = lab.words(lab.port());
    let good: Vec<&str> = words.iter().map(String::as_str).collect();
    lab.good(&["change", "a5", "--fallback", &good.join(" ")]);
    let begun = Instant::now();
    lab.good(&["start", "--all"]);
    for name in ["m1", "m2"] {
        wait("it is up", Duration::from_secs(10), || (lab.machine(name)["state"] == "up").then_some(()));
    }
    assert!(begun.elapsed() < Duration::from_secs(4), "before the first of the others ended: {:?}", begun.elapsed());

    // Who waits hears that it is the first connection, and then why the last
    // try failed.
    let out = lab.typed(&["exec", "-n", "--wait", "7", "a1", "true"], b"");
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(75), "{said}");
    assert!(said.contains("waiting for the first connection of a1, ") && said.contains(" s: connecting"), "{said}");
    assert!(said.contains("no SSH server answered through the program of ProxyCommand within 4 s"), "{said}");

    wait("the further way serves", Duration::from_secs(20), || (lab.machine("a5")["way"] == "fallback").then_some(()));
    let row = lab.machine("a2");
    let why = row["waiting_reason"].as_str().unwrap_or_default();
    assert!(why.contains("no SSH server answered") && why.contains("within 4 s"), "{row}");
    assert_eq!((&row["answer_limit_s"], &row["connected"]), (&4.into(), &false.into()), "{row}");
    assert!(hung(&lab).len() <= 4, "one for each at most: {:?}", hung(&lab));
    assert!(lab.log().contains("no connection yet: ") && lab.log().contains("no SSH server answered"), "{}", lab.log());

    // With no limit but that of the whole dial it hangs, and the status says
    // so, with the command that waits.
    lab.good(&["change", "a1", "--answer-limit", "0"]);
    let mut waits = std::process::Command::new(mux_home_kit::program());
    waits.args(["mux", "--home"]).arg(&lab.home.dir).args(["exec", "-n", "a1", "true"]);
    let mut waits = waits.stderr(std::process::Stdio::null()).spawn().unwrap();
    let state = wait("a dial hangs", Duration::from_secs(40), || {
        let (_, state) = lab.ask(&["status"]);
        (state["dials_hanging"] == 1).then_some(state)
    });
    assert_eq!(state["commands_waiting"], 1, "{state}");
    assert!(lab.machine("a1")["dial_hangs_since"].is_string());
    let out = lab.typed(&["status"], b"");
    assert!(
        text(&out.stderr).contains("commands that wait for a connection: 1; dials with no answer for over 10 s: 1"),
        "{out:?}"
    );
    lab.good(&["stop", "--all"]);
    assert_ne!(waits.wait().unwrap().code(), Some(0));
    wait("no program is left", Duration::from_secs(5), || hung(&lab).is_empty().then_some(()));
}

/// `--wait` bounds the wait until a command is sent, and never one that runs,
/// nor a reader of its output that takes its time.
#[test]
fn a_command_that_runs_outlives_the_limit_of_its_wait() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let out = lab.typed(&["exec", "-n", "--wait", "1", "m1", "sleep 4; echo late; exit 3"], b"");
    assert_eq!((out.status.code(), &*text(&out.stdout), &*text(&out.stderr)), (Some(3), "late\n", ""));

    let mut slow = std::process::Command::new(mux_home_kit::program());
    slow.args(["mux", "--home"]).arg(&lab.home.dir);
    slow.args(["exec", "-n", "--wait", "1", "m1", "head -c 3000000 /dev/zero; echo end"]);
    let mut slow = slow.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let mut got = Vec::new();
    std::io::Read::read_to_end(&mut slow.stdout.take().unwrap(), &mut got).unwrap();
    let out = slow.wait_with_output().unwrap();
    assert_eq!((out.status.code(), &*text(&out.stderr)), (Some(0), ""));
    assert_eq!((got.len(), got.ends_with(b"\0end\n")), (3_000_004, true));
}
