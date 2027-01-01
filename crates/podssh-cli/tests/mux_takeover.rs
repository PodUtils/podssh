//! A new program takes the place of the one that runs, with all machines at
//! once, under load and with a crash at each step (`src/mux/home/takeover.rs`).
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::time::{Duration, Instant};

use mux_home_kit::{alive, exec, runtime, wait, zombies, Lab};
use podssh_cli::mux::home::place::Who;

const SOON: Duration = Duration::from_secs(20);

/// 200 short commands and a long one over each of 20 changes, on three
/// machines: each is answered, once, and the long one is not cut.
#[test]
fn nothing_is_cut_by_a_change_under_load() {
    let Some(lab) = Lab::new(3) else { return };
    lab.start();
    let guard = lab.pid(Who::Guard);
    let runtime = runtime();
    let once = lab.dir.join("once");
    let (mut waits, mut changes) = (Vec::new(), Vec::new());
    for round in 0..20 {
        let old = lab.pid(Who::All);
        let home = lab.home.clone();
        let count = "i=0; while [ $i -lt 60 ]; do echo $i; i=$((i+1)); sleep 0.05; done";
        let long = runtime.spawn(async move { exec(&home, "m1", count).await });
        std::thread::sleep(Duration::from_millis(50));
        let short: Vec<_> = (0..200u64)
            .map(|n| {
                let home = lab.home.clone();
                let command = format!("echo {round}-{n} >>{}; echo {n}", once.display());
                runtime.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(n * 10)).await;
                    let began = Instant::now();
                    let ran = exec(&home, &format!("m{}", 1 + n % 3), &command).await;
                    (ran, began.elapsed())
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(100));
        let began = Instant::now();
        lab.good(&["restart"]);
        changes.push(began.elapsed());
        assert_ne!(lab.pid(Who::All), old, "round {round}");
        for (n, task) in short.into_iter().enumerate() {
            let (ran, took) = runtime.block_on(task).unwrap();
            let ran = ran.unwrap_or_else(|e| panic!("round {round}: command {n} was lost: {e}\n{}", lab.log()));
            assert_eq!((ran.code, ran.out), (0, n.to_string()));
            waits.push(took);
        }
        let seen = runtime.block_on(long).unwrap().expect("the long command");
        assert_eq!(seen.out.lines().count(), 60, "round {round}");
        wait("the old process ended", SOON, || (!alive(old)).then_some(()));
    }
    assert!(!lab.log().contains("a fault of the program"), "the end of a machine was taken for a fault: {}", lab.log());
    let mut ran: Vec<String> = std::fs::read_to_string(&once).unwrap().lines().map(String::from).collect();
    ran.sort();
    let twice: Vec<_> = ran.windows(2).filter(|two| two[0] == two[1]).map(|two| two[0].clone()).collect();
    assert_eq!((ran.len(), &twice), (4000, &Vec::new()), "a command ran twice, or not at all");
    assert_eq!(lab.pid(Who::Guard), guard, "the same program needs no new guard");
    assert_eq!(zombies(guard), 0);
    changes.sort();
    waits.sort();
    eprintln!(
        "a change took {:?} (median); a command {:?} (median), {:?} (all but 40), {:?} at most",
        changes[10], waits[2000], waits[3960], waits[3999]
    );
    assert!(waits[3999] < Duration::from_secs(3), "{:?}", waits[3999]);
}

/// Whether what runs on the old process is lost by a crash at `step`.
fn crashes_old(step: &str) -> bool {
    step.starts_with("old:") || step == "new:taken"
}

/// A crash at each step of the change: the machines always have a process
/// that answers within a moment, and one process is left.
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
        let Some(lab) = Lab::new(1) else { return };
        lab.start();
        let old = lab.pid(Who::All);
        std::fs::write(&lab.crash, step).unwrap();
        let mut restart = lab.command(&["restart"]).spawn().unwrap();
        let runtime = runtime();
        let (mut slowest, mut lost) = (Duration::ZERO, false);
        while restart.try_wait().unwrap().is_none() {
            let began = Instant::now();
            // A command that ran on the process that crashed is lost, once,
            // and said so; the next one is served.
            if let Err(e) = runtime.block_on(exec(&lab.home, "m1", "true")) {
                assert!(crashes_old(step) && !lost, "{step}: {e}\n{}", lab.log());
                lost = true;
            }
            slowest = slowest.max(began.elapsed());
        }
        // The old process may reach its last steps after the answer.
        wait("the step was reached", SOON, || (!lab.crash.exists()).then_some(()));
        assert!(slowest < Duration::from_secs(3), "{step}: a client waited {slowest:?}\n{}", lab.log());
        lab.all_up();
        wait("two processes are left", SOON, || (lab.processes().len() == 2).then_some(()));
        let now = lab.pid(Who::All);
        assert_eq!(Some(now == old), old_goes_on, "{step}\n{}", lab.log());
        let state = lab.machine("m1");
        assert_eq!((&state["retiring"], &state["taking_over"]), (&false.into(), &false.into()), "{step} {state}");
        // The next change works.
        lab.good(&["restart"]);
        assert_ne!(lab.pid(Who::All), now, "{step}\n{}", lab.log());
        eprintln!("{step}: a client waited at most {slowest:?}");
    }
}

/// Two calls at once: both say that it is done, and one did it.
#[test]
fn two_restarts_at_once_are_one_change() {
    let Some(lab) = Lab::new(6) else { return };
    lab.start();
    let calls: Vec<_> = (0..2).map(|_| lab.command(&["restart"]).spawn().unwrap()).collect();
    for call in calls {
        let (code, value) = mux_home_kit::read(&call.wait_with_output().unwrap());
        assert_eq!(code, 0, "{value}\n{}", lab.log());
    }
    let log = lab.log();
    assert_eq!(log.lines().filter(|l| l.contains("] has the name")).count(), 1, "{log}");
}

/// A change while the process of the one before still has a command: the new
/// one asks the process that has the name, and no command is cut.
#[test]
fn a_restart_does_not_wait_for_the_end_of_the_one_before() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let runtime = runtime();
    let count = "i=0; while [ $i -lt 60 ]; do echo $i; i=$((i+1)); sleep 0.05; done";
    let mut long = Vec::new();
    for _ in 0..4 {
        let home = lab.home.clone();
        long.push(runtime.spawn(async move { exec(&home, "m1", count).await }));
        std::thread::sleep(Duration::from_millis(300));
        lab.good(&["restart"]);
    }
    assert!(lab.processes().len() > 2, "each older process ended before its command");
    for one in long {
        assert_eq!(runtime.block_on(one).unwrap().expect("a long command").out.lines().count(), 60);
    }
    wait("the old processes ended", Duration::from_secs(2), || (lab.processes().len() == 2).then_some(()));
}

/// A question of the process itself that its server does not answer is no
/// work: the old process ends once its clients are gone.
#[test]
fn a_question_with_no_answer_keeps_no_old_process() {
    use std::os::unix::fs::PermissionsExt;
    let Some(lab) = Lab::new(1) else { return };
    // The server's shell stands still where the process asks who it is there.
    let (dir, bin) = (lab.dir.join("second"), lab.dir.join("bin"));
    std::fs::create_dir(&dir).unwrap();
    std::fs::create_dir(&bin).unwrap();
    let shell = "#!/bin/sh\ncase \"$*\" in *mark*) exec /bin/sleep 60 ;; esac\nexec /bin/sh \"$@\"\n";
    std::fs::write(bin.join("sh"), shell).unwrap();
    std::fs::set_permissions(bin.join("sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let more = format!("SetEnv PATH={}:/usr/bin:/bin\n", bin.display());
    let second = mux_home_kit::sshd::start_with(&dir, &lab.dir.join("id.pub"), &more).unwrap();
    lab.put(&["change", "m1", "--host-key", &lab.key(&dir)], &lab.words(second.port));
    let near = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let far = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    lab.good(&["tunnel", "add", "m1", "-R", &format!("{far}:127.0.0.1:{near}")]);
    lab.start();
    wait("the tunnel is up", SOON, || (lab.good(&["tunnel", "list"])["tunnels"][0]["up"] == true).then_some(()));
    let old = lab.pid(Who::All);
    lab.good(&["restart"]);
    wait("the old process ended", Duration::from_secs(8), || (!alive(old)).then_some(()));
}

/// Another program file: the guard becomes the new program in its own
/// process, so its children stay its own; and no machine misses a client.
#[test]
fn the_guard_becomes_the_new_program() {
    let Some(mut lab) = Lab::new(2) else { return };
    lab.start();
    let guard = lab.pid(Who::Guard);
    let copy = lab.dir.join("podssh-new");
    std::fs::copy(mux_home_kit::program(), &copy).unwrap();
    lab.env.push(("PODSSH_MUX_TEST_VERSION".into(), "9.9.9".into()));
    let mut words = lab.command(&["restart"]);
    let mut new = std::process::Command::new(&copy);
    new.args(words.get_args()).envs(words.get_envs().filter_map(|(k, v)| Some((k, v?))));
    let (code, value) = mux_home_kit::read(&new.output().unwrap());
    assert_eq!(code, 0, "{value}\n{}", lab.log());
    let _ = words.stdin(std::process::Stdio::null());
    assert_eq!(lab.pid(Who::Guard), guard);
    wait("the old processes ended", SOON, || (lab.processes().len() == 2).then_some(()));
    for pid in lab.processes() {
        let program = std::fs::read_link(format!("/proc/{pid}/exe")).unwrap();
        assert_eq!(program, copy, "{pid}");
    }
    // The guard takes the end of a child soon after it, and not in the same moment.
    let taken = || wait("the guard took the ends of its children", SOON, || (zombies(guard) == 0).then_some(()));
    taken();
    lab.kill(lab.pid(Who::All));
    lab.all_up();
    taken();
}

/// A process with another version of these messages is stopped, the new one
/// starts, and a line says that its commands ended.
#[test]
fn an_unknown_version_is_stopped_and_started_with_a_line() {
    let Some(mut lab) = Lab::new(1) else { return };
    lab.env.push(("PODSSH_MUX_TEST_TAKEOVER".into(), "7".into()));
    lab.start();
    let old = lab.pid(Who::All);
    // The guard gives its environment on, so the new version comes with a
    // guard of its own.
    lab.env.retain(|(name, _)| name != "PODSSH_MUX_TEST_TAKEOVER");
    let guard = lab.pid(Who::Guard);
    lab.kill(guard);
    wait("the guard ended", SOON, || (!alive(guard)).then_some(()));
    let value = lab.good(&["restart"]);
    let text = value["processes"][0]["text"].as_str().unwrap();
    assert!(text.contains("another version"), "{value}");
    assert_ne!(lab.pid(Who::All), old);
    lab.all_up();
}
