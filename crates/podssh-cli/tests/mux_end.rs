//! The end of a machine of a home, `mux remove` and `mux stop`: what waited is
//! never sent, and what was sent is named until its end is sure
//! (`src/mux/home/cmd_end.rs`, `src/mux/engine/sent.rs`).
#![cfg(target_os = "linux")]

#[path = "mux_end/join.rs"]
mod join;
#[path = "mux_end/line.rs"]
mod line;
mod mux_home_kit;

use std::collections::BTreeSet;
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};

use line::{exec, named, ran, writes, Heard, Line, SLOW};
use mux_home_kit::{runtime, wait, Lab};
use podssh_cli::mux::home::place::Who;
use serde_json::Value;

const LIMIT: Duration = Duration::from_secs(30);

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// How many rounds of 20 commands; the whole measurement takes 20.
fn rounds() -> usize {
    std::env::var("PODSSH_TEST_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4)
}

/// A build from before `--drain` is measured, not judged.
fn is_old() -> bool {
    std::env::var_os("PODSSH_TEST_OLD").is_some()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Slow,
    Silent,
    /// Silent in the middle, and back while the drain waits.
    Back,
}

/// 20 commands on a line of `kind`, each round, and `words` in the middle of
/// them, each time at another moment: whatever starts after those returned is
/// named by them.
fn round_after_round(kind: Kind, words: &[&str], drain: Option<&str>) {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (line, at) = Line::of(&lab, "m1", &rt);
    lab.start();
    let (mut late, mut unnamed, mut told, mut unsent) = (0, 0, 0, 0);
    for round in 0..rounds() {
        assert_eq!(lab.typed(&["exec", "-n", "m1", "true"], b"").status.code(), Some(0));
        // The sessions ahead are there again.
        pause(150);
        line.slow.store(kind == Kind::Slow, SeqCst);
        let ids: Vec<String> = (0..20).map(|n| format!("r{round}c{n}")).collect();
        let commands: Vec<_> = (0u64..20)
            .zip(&ids)
            .map(|(n, id)| {
                let (home, id) = (lab.home.clone(), id.clone());
                let command = writes(&lab, &id, if n % 4 == 0 { "sleep 0.5" } else { "true" });
                rt.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(n * 80)).await;
                    exec(home, "m1", id, command).await
                })
            })
            .collect();
        pause(100 + (round as u64 * 370) % 1300);
        line.held.store(kind != Kind::Slow, SeqCst);
        if kind == Kind::Back {
            let line = line.clone();
            rt.spawn(async move {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                line.held.store(false, SeqCst);
            });
        }
        pause(200);
        let mut all = words.to_vec();
        all.extend(drain.iter().filter(|_| !is_old()).flat_map(|seconds| ["--drain", seconds]));
        let output = lab.run(&all);
        let returned = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let (code, value) = mux_home_kit::read(&output);
        line.held.store(false, SeqCst);
        // What is under way comes to the server, and starts there.
        pause(1100);
        line.slow.store(false, SeqCst);
        let heard: Vec<Heard> = commands.into_iter().map(|task| rt.block_on(task).unwrap()).collect();
        let names = named(&value);
        let starts = line::starts(&lab);
        let started = ran(&lab);
        let once: BTreeSet<&String> = started.iter().collect();
        assert_eq!(once.len(), started.len(), "a command ran twice");
        for (id, heard) in ids.iter().zip(&heard) {
            let is_late = starts.iter().any(|(ran, at)| ran == id && *at > returned);
            if let Heard::NotSent(code, why) = heard {
                assert!(!started.contains(id), "{id} was told as not sent");
                assert!(is_old() || matches!(code, 69 | 78), "{id}: {code} {why}");
                unsent += 1;
            }
            if is_late {
                late += 1;
                unnamed += usize::from(!names.contains(id));
            }
            if is_old() {
                continue;
            }
            if matches!(heard, Heard::Ended(0)) {
                assert!(started.contains(id), "no timestamp for {id}");
            }
            assert!(!is_late || names.contains(id), "{id} started late: {value}");
            assert!(*heard != Heard::Unknown || names.contains(id), "{id} is unknown, and not named: {value}");
        }
        told += names.len();
        if !is_old() {
            assert_eq!(value["unnamed"], 0, "{value}");
            if drain == Some("10") {
                assert!(names.is_empty(), "the line recovered within the drain: {value}");
            }
            assert_eq!(code, if !names.is_empty() { 79 } else { 0 }, "{value}");
        }
        match words[0] {
            "remove" => {
                lab.put(&["add", "m1", "--host-key", &lab.key(&lab.dir)], &lab.words(at));
            }
            _ => drop(lab.good(&["start", "m1"])),
        }
        lab.all_up();
    }
    eprintln!(
        "{kind:?} {words:?} {drain:?}: {} rounds, {late} started after it returned, {unnamed} of them not named; \
         {told} named, {unsent} never sent",
        rounds()
    );
}

/// The price of an answer before the next command: a warm command alone takes
/// one round trip. Of many at once all but the first take one more.
#[test]
fn a_warm_command_on_a_slow_line_takes_one_round_trip() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (line, _) = Line::of(&lab, "m1", &rt);
    lab.start();
    line.slow.store(true, SeqCst);
    let run = |after: u64| {
        let home = lab.home.clone();
        rt.spawn(async move {
            tokio::time::sleep(Duration::from_millis(after)).await;
            let began = Instant::now();
            assert_eq!(exec(home, "m1", "c".into(), "true".into()).await, Heard::Ended(0));
            began.elapsed()
        })
    };
    let times = |after: &dyn Fn(u64) -> u64| {
        let all: Vec<_> = (0..20).map(|n| run(after(n))).collect();
        let mut all: Vec<Duration> = all.into_iter().map(|task| rt.block_on(task).unwrap()).collect();
        all.sort();
        pause(1000);
        (all[10], all[19])
    };
    rt.block_on(run(0)).unwrap();
    pause(1500);
    let mut alone: Vec<Duration> = (0..9)
        .map(|_| {
            let took = rt.block_on(run(0)).unwrap();
            pause(300);
            took
        })
        .collect();
    alone.sort();
    let (row, burst) = (times(&|n| n * 100), times(&|_| 0));
    eprintln!("alone {:?} (median); 20 at 0.1 s apart {row:?}, 20 at once {burst:?} (median, most)", alone[4]);
    let trip = SLOW * 2;
    assert!(alone[4] < trip * 3 / 2, "{alone:?}");
    assert!(burst.1 < trip * 8, "each of a burst waits for one answer, not for that of each before it: {burst:?}");
}

#[test]
fn a_slow_line_drained() {
    round_after_round(Kind::Slow, &["remove", "m1"], Some("10"));
    round_after_round(Kind::Slow, &["stop", "m1"], Some("10"));
}

#[test]
fn a_slow_line_not_drained() {
    round_after_round(Kind::Slow, &["remove", "m1"], None);
    round_after_round(Kind::Slow, &["stop", "m1"], None);
}

#[test]
fn a_silent_line_drained() {
    round_after_round(Kind::Silent, &["remove", "m1"], Some("1"));
    round_after_round(Kind::Silent, &["stop", "m1"], Some("1"));
}

#[test]
fn a_silent_line_not_drained() {
    round_after_round(Kind::Silent, &["remove", "m1"], None);
    round_after_round(Kind::Silent, &["stop", "m1"], None);
}

#[test]
fn a_line_that_comes_back_drained() {
    round_after_round(Kind::Back, &["remove", "m1"], Some("10"));
    round_after_round(Kind::Back, &["stop", "m1"], Some("10"));
}

/// On a line that just fell silent the sessions that wait open take one
/// command, and no second one: that waits for an answer.
#[test]
fn a_silent_line_gets_one_command_and_no_second() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (line, _) = Line::of(&lab, "m1", &rt);
    lab.start();
    assert_eq!(lab.typed(&["exec", "-n", "m1", "true"], b"").status.code(), Some(0));
    pause(200);
    line.held.store(true, SeqCst);
    let run = |id: &str| rt.spawn(exec(lab.home.clone(), "m1", id.into(), writes(&lab, id, "true")));
    let first = run("first");
    pause(100);
    let more: Vec<_> = ["second", "third"].into_iter().map(run).collect();
    pause(300);
    let (code, value) = lab.ask(&["remove", "m1"]);
    assert_eq!((code, named(&value)), (79, vec![String::from("first")]), "{value}");
    let row = &value["remaining"][0];
    assert_eq!((&row["state"], &row["started"]), (&"unknown".into(), &false.into()), "{value}");
    assert!(row["age_ms"].as_u64().unwrap() >= 300, "{value}");
    line.held.store(false, SeqCst);
    wait("the first comes to the server", LIMIT, || (!ran(&lab).is_empty()).then_some(()));
    pause(500);
    assert_eq!(ran(&lab).len(), 1, "{:?}", ran(&lab));
    assert_eq!(rt.block_on(first).unwrap(), Heard::Unknown);
    for one in more {
        assert_eq!(rt.block_on(one).unwrap(), Heard::NotSent(69, "not_running".into()));
    }
}

/// Clients that wait for a machine that is away are told, before `remove` or
/// `stop` returned or right after, and in the words of a program.
#[test]
fn what_waits_is_given_up_and_never_sent() {
    for words in [&["remove", "m1"][..], &["stop", "m1"], &["remove", "m1", "--drain", "20"]] {
        let Some(lab) = Lab::new(1) else { return };
        let rt = runtime();
        let (line, _) = Line::of(&lab, "m1", &rt);
        line.held.store(true, SeqCst);
        lab.good(&["start", "--all"]);
        let result = |n: usize| lab.dir.join(format!("result{n}"));
        let clients: Vec<_> = (0..5)
            .map(|n| {
                let file = result(n).display().to_string();
                let id = format!("w{n}");
                let mut cmd = std::process::Command::new(mux_home_kit::program());
                cmd.args(["mux", "--home"])
                    .arg(&lab.home.dir)
                    .args(["exec", "-n", "--id", &id, "--result", &file, "m1"]);
                cmd.arg(writes(&lab, &id, "true")).env("HOME", &lab.dir).env_remove("PODSSH_LISTEN");
                cmd.stderr(std::process::Stdio::null()).spawn().unwrap()
            })
            .collect();
        wait("five wait", LIMIT, || (lab.machine("m1")["sessions_waiting"] == 5).then_some(()));
        let began = Instant::now();
        let value = lab.good(words);
        assert!(began.elapsed() < Duration::from_secs(5), "nothing was sent, so nothing is waited for");
        assert_eq!((&value["remaining"], &value["unnamed"]), (&Value::Array(vec![]), &0.into()), "{value}");
        line.held.store(false, SeqCst);
        for (n, mut client) in clients.into_iter().enumerate() {
            let status = client.wait().unwrap();
            let said: Value = serde_json::from_slice(&std::fs::read(result(n)).unwrap()).unwrap();
            assert_eq!(status.code(), Some(69), "{said}");
            let want = (&false.into(), &"not_running".into(), &"refused".into(), &format!("w{n}").into());
            assert_eq!((&said["sent"], &said["reason_code"], &said["kind"], &said["id"]), want, "{said}");
        }
        pause(300);
        assert!(ran(&lab).is_empty());
    }
}

/// `remove --drain` waits for a command that runs, whose client gets its whole
/// end; past its time it names the command and ends it all the same.
#[test]
fn a_drain_waits_for_what_runs_and_names_it_past_its_time() {
    for each in [false, true] {
        let Some(lab) = Lab::new(3) else { return };
        let rt = runtime();
        let processes = if each { "each" } else { "one" };
        lab.good(&["start", "--all", "--processes", processes]);
        lab.all_up();
        let run =
            |name, id: &str, s: &str| rt.spawn(exec(lab.home.clone(), name, id.into(), format!("sleep {s}; exit 7")));
        let (short, long, other) = (run("m1", "short", "2"), run("m2", "long", "20"), run("m3", "other", "5"));
        pause(700);
        let began = Instant::now();
        let value = lab.good(&["remove", "m1", "--drain", "15"]);
        assert!((1..8).contains(&began.elapsed().as_secs()), "{:?}", began.elapsed());
        assert_eq!((&value["applied"], &value["remaining"]), (&true.into(), &Value::Array(vec![])), "{value}");
        assert_eq!(rt.block_on(short).unwrap(), Heard::Ended(7));
        let (code, value) = lab.ask(&["stop", "m2", "--drain", "1"]);
        assert_eq!((code, &value["ok"], &value["was_running"]), (79, &false.into(), &true.into()), "{value}");
        assert_eq!((&value["reason_code"], &value["kind"]), (&"drain_incomplete".into(), &"unknown".into()), "{value}");
        let row = &value["remaining"][0];
        assert_eq!((&row["id"], &row["state"], &row["started"]), (&"long".into(), &"running".into(), &true.into()));
        assert_eq!(rt.block_on(long).unwrap(), Heard::Unknown);
        assert_eq!(rt.block_on(other).unwrap(), Heard::Ended(7), "another machine is not touched");
        assert_eq!(lab.machine("m2")["connected"], false);
        // It takes commands again.
        lab.good(&["start", "m2", "--wait", "20"]);
        assert_eq!(rt.block_on(run("m2", "again", "0")).unwrap(), Heard::Ended(7));
        let value = lab.good(&["remove", "m2", "--drain", "5"]);
        assert_eq!(value["remaining"], Value::Array(vec![]), "the stop told of the long one already: {value}");
    }
}

/// A command whose connection broke is named, and waited for by nobody.
#[test]
fn a_command_of_a_lost_connection_is_unknown() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (line, _) = Line::of(&lab, "m1", &rt);
    lab.start();
    let lost = rt.spawn(exec(lab.home.clone(), "m1", "lost".into(), "sleep 3".into()));
    pause(500);
    line.cut.store(true, SeqCst);
    assert_eq!(rt.block_on(lost).unwrap(), Heard::Unknown);
    line.cut.store(false, SeqCst);
    assert_eq!(rt.block_on(exec(lab.home.clone(), "m1", "next".into(), "true".into())), Heard::Ended(0));
    let began = Instant::now();
    let (code, value) = lab.ask(&["remove", "m1", "--drain", "20"]);
    assert_eq!((code, named(&value)), (79, vec!["lost".to_string()]), "{value}");
    let row = &value["remaining"][0];
    assert_eq!((&row["state"], &row["started"]), (&"unknown".into(), &true.into()), "{value}");
    assert!(began.elapsed() < Duration::from_secs(5), "nothing more can be learned of it");
}

/// A newer podssh takes over while commands run and others wait: the drain
/// reaches the process that leaves too, and hears of what that one lost.
#[test]
fn a_drain_reaches_the_process_that_gives_its_name_away() {
    for (drain, code) in [("20", 0), ("1", 79)] {
        let Some(lab) = Lab::new(2) else { return };
        let rt = runtime();
        let (line, _) = Line::of(&lab, "m1", &rt);
        lab.start();
        let old = lab.pid(Who::All);
        let run = |name, id: &str, command: String| rt.spawn(exec(lab.home.clone(), name, id.into(), command));
        let long = run("m1", "long", "sleep 5; exit 7".into());
        let other = run("m2", "other", "sleep 7; exit 7".into());
        pause(700);
        lab.good(&["restart"]);
        assert_ne!(lab.pid(Who::All), old);
        // Leave an idle process between this one and the oldest. The
        // drain still has to reach the oldest after the idle one could exit.
        lab.good(&["restart"]);
        pause(600);
        // One that the new process serves.
        let new = run("m1", "new", "sleep 1; exit 7".into());
        pause(300);
        let (got, value) = lab.ask(&["remove", "m1", "--drain", drain]);
        assert_eq!(got, code, "{value}\n{}", lab.log());
        let ended = |of: tokio::task::JoinHandle<Heard>| rt.block_on(of).unwrap();
        if code == 0 {
            assert_eq!((ended(long), ended(new)), (Heard::Ended(7), Heard::Ended(7)), "{value}");
        } else {
            assert_eq!((named(&value).contains(&"long".to_string()), ended(long)), (true, Heard::Unknown), "{value}");
        }
        assert_eq!(ended(other), Heard::Ended(7), "another machine of the old process is not touched");
        line.held.store(false, SeqCst);
    }
}

/// What the old process lost is told by the new one, long after the old one
/// is gone.
#[test]
fn the_new_process_knows_what_the_old_one_lost() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (line, _) = Line::of(&lab, "m1", &rt);
    lab.start();
    let lost = rt.spawn(exec(lab.home.clone(), "m1", "lost".into(), "sleep 3".into()));
    pause(500);
    line.cut.store(true, SeqCst);
    assert_eq!(rt.block_on(lost).unwrap(), Heard::Unknown);
    line.cut.store(false, SeqCst);
    lab.all_up();
    let old = lab.pid(Who::All);
    lab.good(&["restart"]);
    wait("the old process ended", LIMIT, || (!mux_home_kit::alive(old)).then_some(()));
    let (code, value) = lab.ask(&["remove", "m1", "--drain", "5"]);
    assert_eq!((code, named(&value)), (79, vec!["lost".to_string()]), "{value}\n{}", lab.log());
}

/// `check --json`, and `stop --wait` on a process that stands still.
#[test]
fn a_program_can_check_and_can_bound_a_stop() {
    let Some(lab) = Lab::new(1) else { return };
    assert_eq!(lab.ask(&["check", "m1"]).0, 69, "a question starts nothing");
    lab.start();
    let value = lab.good(&["check", "m1"]);
    assert_eq!((&value["schema"], &value["state"], &value["name"]), (&1.into(), &"up".into(), &"m1".into()), "{value}");
    assert!(value["pid"].is_u64() && value["place"].is_string(), "{value}");
    let (code, value) = lab.ask(&["check", "none"]);
    assert_eq!((code, &value["ok"], &value["reason_code"]), (78, &false.into(), &"no_such_machine".into()), "{value}");
    // Signal delivery is asynchronous. Start the clock only once the
    // process has stopped, so a prompt answer cannot win that race.
    let freeze = |pid| {
        mux_home_kit::signal(pid, libc::SIGSTOP);
        wait("process stopped", LIMIT, || {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            (pod_core::proc_stat::after_name(&stat)?.first() == Some(&"T")).then_some(())
        });
    };
    let pid = lab.pid(Who::All);
    freeze(pid);
    let began = Instant::now();
    let (code, value) = lab.ask(&["stop", "--wait", "2", "m1"]);
    let took = began.elapsed();
    mux_home_kit::signal(pid, libc::SIGCONT);
    assert_eq!((code, &value["reason_code"]), (75, &"busy_elsewhere".into()), "{value}");
    assert!(took >= Duration::from_secs(2) && took < Duration::from_secs(6), "{took:?}");
    assert_eq!(lab.ask(&["stop", "--wait", "5", "m1"]).0, 79, "the earlier drain was unconfirmed");
    lab.add("other", &[]);
    lab.good(&["start", "--all", "--processes", "each", "--wait", "20"]);
    let other = lab.pid(Who::Machine("other"));
    freeze(other);
    let result = lab.ask(&["stop", "--wait", "2", "m1"]);
    mux_home_kit::signal(other, libc::SIGCONT);
    assert_eq!(result.0, 0, "a stopped sibling held up this stop: {}", result.1);
}

/// A home that is moved for a while keeps its mux; one that is deleted loses
/// it, once the command that runs there ended.
#[test]
fn a_mux_goes_with_its_deleted_home() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    lab.start();
    let (mux, guard) = (lab.pid(Who::All), lab.pid(Who::Guard));
    let aside = lab.dir.join("aside");
    std::fs::rename(&lab.home.dir, &aside).unwrap();
    // One look at the least.
    pause(33_000);
    std::fs::rename(&aside, &lab.home.dir).unwrap();
    assert_eq!((lab.pid(Who::All), lab.pid(Who::Guard)), (mux, guard), "a home that was moved is there");
    let runs = rt.spawn(exec(lab.home.clone(), "m1", "runs".into(), writes(&lab, "runs", "sleep 45; exit 7")));
    wait("it runs", LIMIT, || (!ran(&lab).is_empty()).then_some(()));
    std::fs::remove_dir_all(&lab.home.dir).unwrap();
    wait("the guard ends", Duration::from_secs(40), || (!mux_home_kit::alive(guard)).then_some(()));
    assert!(mux_home_kit::alive(mux) && !lab.logins().is_empty(), "a command runs");
    assert_eq!(rt.block_on(runs).unwrap(), Heard::Ended(7));
    wait("the mux ends", Duration::from_secs(5), || (!mux_home_kit::alive(mux)).then_some(()));
    wait("its login ends", Duration::from_secs(5), || lab.logins().is_empty().then_some(()));
    assert!(!lab.home.dir.exists(), "nobody made the home again");
}

/// The commands of stock ssh and scp through the mux count as those of `exec`:
/// their sure ends leave nothing, one that runs is waited for, or named.
#[test]
fn stock_ssh_is_waited_for_and_named_too() {
    let Some(lab) = Lab::with_server(1, "Subsystem sftp internal-sftp\n") else { return };
    lab.start();
    let config = lab.dir.join("ssh_config");
    std::fs::write(&config, lab.typed(&["ssh-config", "m1", "box"], b"").stdout).unwrap();
    let stock = |program: &str, words: &[&str]| {
        let mut cmd = std::process::Command::new(program);
        cmd.arg("-F").arg(&config).args(words).env("HOME", &lab.dir).current_dir(&lab.dir);
        cmd.env_remove("PODSSH_MUX_HOME").env_remove("SSH_AUTH_SOCK").stdin(std::process::Stdio::null());
        cmd.spawn().unwrap()
    };
    assert_eq!(stock("ssh", &["box", "exit 3"]).wait().unwrap().code(), Some(3));
    assert_eq!(stock("ssh", &["-tt", "box", "exit 4"]).wait().unwrap().code(), Some(4));
    std::fs::write(lab.dir.join("one"), "text").unwrap();
    let to = format!("box:{}", lab.dir.join("two").display());
    assert!(stock("scp", &["-q", "one", &to]).wait().unwrap().success());
    assert_eq!(std::fs::read(lab.dir.join("two")).unwrap(), b"text");
    // Even on a busy host, stop only after the server saw the command.
    let running = |id: &str, command: &str| {
        let child = stock("ssh", &["box", &writes(&lab, id, command)]);
        wait("the command started", LIMIT, || ran(&lab).iter().any(|name| name == id).then_some(()));
        child
    };
    // Its client goes, and it heeds the signal of that.
    let mut killed = running("killed", "sleep 30");
    killed.kill().unwrap();
    killed.wait().unwrap();
    pause(500);
    let mut runs = running("short", "sleep 2; exit 7");
    let value = lab.good(&["stop", "m1", "--drain", "10"]);
    assert_eq!(value["remaining"], Value::Array(vec![]), "{value}");
    assert_eq!(runs.wait().unwrap().code(), Some(7));
    lab.good(&["start", "m1", "--wait", "20"]);
    let mut runs = running("long", "sleep 20");
    let (code, value) = lab.ask(&["remove", "m1", "--drain", "0"]);
    let row = &value["remaining"][0];
    assert_eq!((code, &row["state"], &row["started"]), (79, &"running".into(), &true.into()), "{value}");
    assert_eq!(runs.wait().unwrap().code(), Some(255));
}
