//! Forty machines in the one process of a home of `podssh mux`: a machine
//! that stands still holds up no other, a process that is only slow is
//! waited for, and what a kill of the whole process costs.
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::time::{Duration, Instant};

use mux_home_kit::{exec, runtime, signal, wait, Lab};
use podssh_cli::mux::home::place::{Home, Who};

const SOON: Duration = Duration::from_secs(60);

fn names(from: usize) -> Vec<String> {
    (from..=40).map(|n| format!("m{n}")).collect()
}

/// The server's process that carries the connection of `name`.
async fn server(home: &Home, name: &str) -> i32 {
    exec(home, name, "echo $PPID").await.unwrap().out.parse().unwrap()
}

/// `true` on each of `names`, `rounds` times, all machines at once: the time
/// of each, sorted.
async fn times(home: &Home, names: &[String], rounds: usize) -> Vec<Duration> {
    let one = |name: String| {
        let home = home.clone();
        tokio::spawn(async move {
            let mut took = Vec::new();
            for _ in 0..rounds {
                let began = Instant::now();
                assert_eq!(exec(&home, &name, "true").await.unwrap().code, 0);
                took.push(began.elapsed());
            }
            took
        })
    };
    let mut all = Vec::new();
    for task in names.iter().cloned().map(one).collect::<Vec<_>>() {
        all.extend(task.await.unwrap());
    }
    all.sort();
    all
}

fn p(all: &[Duration], percent: usize) -> Duration {
    all[(all.len() * percent / 100).min(all.len() - 1)]
}

/// One machine stands still with commands that wait on it, and then moves
/// much: the 39 others answer as before.
#[test]
fn a_machine_that_stands_still_holds_up_no_other() {
    let Some(lab) = Lab::new(40) else { return };
    lab.start();
    let (runtime, home) = (runtime(), lab.home.clone());
    let others = names(2);
    runtime.block_on(times(&home, &others, 5));
    let before = runtime.block_on(times(&home, &others, 20));
    let frozen = runtime.block_on(server(&home, "m1"));
    let held: Vec<_> = (0..8)
        .map(|n| {
            let home = home.clone();
            runtime.spawn(async move { exec(&home, "m1", &format!("sleep 1; echo {n}")).await })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(500));
    signal(frozen, libc::SIGSTOP);
    std::thread::sleep(Duration::from_secs(4));
    let still = runtime.block_on(times(&home, &others, 20));
    signal(frozen, libc::SIGCONT);
    for (n, task) in held.into_iter().enumerate() {
        assert_eq!(runtime.block_on(task).unwrap().unwrap().out, n.to_string(), "{}", lab.log());
    }
    let copy = {
        let home = home.clone();
        runtime.spawn(async move { exec(&home, "m1", "head -c 400000000 /dev/zero").await })
    };
    let busy = runtime.block_on(times(&home, &others, 20));
    copy.abort();
    for (what, all) in [("before", &before), ("one frozen", &still), ("one copies", &busy)] {
        eprintln!("{what}: p50 {:?}, p95 {:?}, most {:?} (n={})", p(all, 50), p(all, 95), p(all, 100), all.len());
    }
    let limit = p(&before, 95) * 3 + Duration::from_millis(100);
    assert!(p(&still, 95) < limit, "a frozen machine held up the others: {:?} > {limit:?}", p(&still, 95));
}

/// The process is stopped for some seconds, as on a host under heavy load:
/// each client waits for it, and nobody starts a second one.
#[test]
fn a_process_that_is_only_slow_is_waited_for() {
    let Some(lab) = Lab::new(3) else { return };
    lab.start();
    let (runtime, process, guard) = (runtime(), lab.pid(Who::All), lab.pid(Who::Guard));
    signal(process, libc::SIGSTOP);
    let asks: Vec<_> = (0..30)
        .map(|n| {
            let home = lab.home.clone();
            runtime.spawn(async move { exec(&home, &format!("m{}", 1 + n % 3), &format!("echo {n}")).await })
        })
        .collect();
    // Starts of the program beside it change nothing either.
    let starts: Vec<_> = (0..3).map(|_| lab.command(&["start", "--all"]).spawn().unwrap()).collect();
    std::thread::sleep(Duration::from_secs(8));
    let mut seen = lab.processes();
    seen.sort();
    let mut own = vec![process, guard];
    own.sort();
    assert_eq!(seen, own, "somebody started a second process");
    signal(process, libc::SIGCONT);
    for (n, ask) in asks.into_iter().enumerate() {
        assert_eq!(runtime.block_on(ask).unwrap().unwrap().out, n.to_string());
    }
    for start in starts {
        let (code, value) = mux_home_kit::read(&start.wait_with_output().unwrap());
        assert_eq!(code, 0, "{value}");
    }
    assert_eq!((lab.pid(Who::All), lab.pid(Who::Guard)), (process, guard));
    assert_eq!(lab.log().matches("starts, podssh").count(), 2, "{}", lab.log());
}

/// Kill -9 of the one process with a command on each of 40 machines: each
/// client hears that its command was lost, none is run twice, and each
/// machine is back.
#[test]
fn a_kill_of_the_process_costs_what_runs_and_nothing_else() {
    let Some(lab) = Lab::new(40) else { return };
    lab.start();
    let (runtime, process) = (runtime(), lab.pid(Who::All));
    let ran = lab.dir.join("ran");
    let running: Vec<_> = names(1)
        .into_iter()
        .map(|name| {
            let (home, command) = (lab.home.clone(), format!("echo {name} >>{}; sleep 60", ran.display()));
            runtime.spawn(async move { exec(&home, &name, &command).await })
        })
        .collect();
    let lines = || std::fs::read_to_string(&ran).unwrap_or_default().lines().count();
    wait("each command runs", SOON, || (lines() == 40).then_some(()));
    let began = Instant::now();
    lab.kill(process);
    for task in running {
        assert!(runtime.block_on(task).unwrap().is_err(), "a lost command must say so");
    }
    let told = began.elapsed();
    let first = runtime.block_on(times(&lab.home, &names(1), 1));
    let back = began.elapsed();
    assert_eq!(lines(), 40, "a command ran twice");
    assert_ne!(lab.pid(Who::All), process);
    eprintln!("told after {told:?}; the next command of each ended after {back:?}, the first of them {:?}", first[0]);
    assert!(back < Duration::from_secs(20), "{back:?}");
}

/// What the process holds a while after a copy of 48 MB both ways is what it
/// held before: no buffer of a connection keeps the size of its busiest hour.
/// The next keepalive, after 10 s, is what gives the last one back. With
/// `PODSSH_TEST_LIVE_BYTES` set the places of the large pieces are shown, and
/// their own notes count too.
#[test]
fn a_copy_leaves_no_large_buffer_behind() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let (runtime, home) = (runtime(), lab.home.clone());
    let ask = |op: &str| {
        let request = podssh_cli::mux::home::wire::request(op, serde_json::Value::Null);
        let asked = podssh_cli::mux::home::wire::ask(&home, Who::All, &request, SOON);
        runtime.block_on(asked).unwrap()
    };
    let live = || ask("memory")["live"].as_u64().unwrap();
    runtime.block_on(times(&home, &names(1)[..1], 20));
    std::thread::sleep(Duration::from_secs(12));
    let before = live();
    let data = lab.dir.join("data");
    std::fs::write(&data, vec![7u8; 48 << 20]).unwrap();
    for (what, words) in [("down", &["exec", "-n", "m1"][..]), ("both ways", &["exec", "m1"])] {
        let mut copy = std::process::Command::new(mux_home_kit::program());
        copy.arg("mux").arg(words[0]).arg("--home").arg(&home.dir).args(&words[1..]);
        copy.arg(if what == "down" { format!("cat {}", data.display()) } else { "cat".into() });
        copy.stdin(std::fs::File::open(&data).unwrap());
        let out = copy.output().unwrap();
        assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 48 << 20), "{what}");
        std::thread::sleep(Duration::from_secs(12));
        let after = live();
        eprintln!("{what}: {before} bytes before, {after} after");
        for row in ask("memory")["large"].as_array().unwrap().iter().take(12) {
            eprintln!("  {} pieces, {} bytes: {}", row[0], row[1], row[2].as_str().unwrap());
        }
        assert!(after < before + 256 * 1024, "{what}: {} KiB more than before", (after - before) >> 10);
    }
}
