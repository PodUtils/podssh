//! What a fault of the program ends (`src/fault.rs`): each command, at once
//! and with a signal, also where the fault is in a thread that nobody waits
//! for; but not the process of a home of `podssh mux`, whose machines go on.
//! That a fault in the task of one machine starts that one again is in
//! `mux_home.rs`.
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use mux_home_kit::{exec, program, runtime, wait, Lab};
use podssh_cli::mux::home::place::Who;

const PLANTED: &str = "PODSSH_TEST_FAULT";

/// Commands that would wait for ever, as the server says nothing or the far
/// command takes its time: a session, a copy and a client of a mux, each with
/// a fault in a thread beside it.
#[test]
fn a_fault_in_a_thread_ends_each_command() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let home = lab.home.dir.display().to_string();
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port().to_string();
    for words in [
        &["ssh", "--direct", "-F", "none", "-p", &port, "nobody@127.0.0.1", "true"][..],
        &["cp", "--timeout", "60s", "--direct", "-P", &port, "/etc/hostname", "nobody@127.0.0.1:x"],
        &["mux", "exec", "--home", &home, "m1", "sleep 60"],
    ] {
        let mut cmd = Command::new(program());
        cmd.args(words).env(PLANTED, "1").env("HOME", &lab.dir).env("PODSSH_CACHE_DIR", lab.dir.join("cache"));
        for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "PODSSH_MUX_HOME"] {
            cmd.env_remove(name);
        }
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
        let began = Instant::now();
        let status = wait("the command ends", Duration::from_secs(20), || child.try_wait().unwrap());
        assert_eq!(status.signal(), Some(libc::SIGABRT), "{words:?}: {status}");
        assert!(began.elapsed() > Duration::from_secs(1), "{words:?} ended before the fault");
        let mut said = String::new();
        std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut said).unwrap();
        assert!(said.contains("a planted fault"), "{words:?}: {said}");
    }
}

/// The same fault in the process of the machines: said in the log, and the
/// command that runs there is whole.
#[test]
fn a_fault_in_a_thread_does_not_end_the_machines() {
    let Some(mut lab) = Lab::new(2) else { return };
    lab.env.push((PLANTED.into(), "1".into()));
    let mut run = lab.command(&["run"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    wait("the machines are up", Duration::from_secs(20), || {
        (lab.log().matches(": connected").count() == 2).then_some(())
    });
    // The guard is a command like each other: it would die of its own planted
    // fault, so the process of the machines starts none.
    std::fs::write(lab.home.stopped(), "").unwrap();
    let ran = runtime().block_on(exec(&lab.home, "m1", "sleep 3; echo whole")).unwrap();
    assert_eq!(ran.out, "whole");
    assert!(lab.log().contains("a fault of the program at"), "{}", lab.log());
    assert_eq!(lab.pid(Who::All), i32::try_from(run.id()).unwrap());
    let _ = run.kill();
    let _ = run.wait();
}
