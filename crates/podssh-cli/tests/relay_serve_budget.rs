//! The bytes of a session at the user's own relay role (T-1084, GitHub
//! #373): `podssh relay serve --max-session-mib 256`, named with
//! `--relay-host`, carries a copy of 72 MiB on one session, where a client
//! opened a second at its own 60 MiB before; the same role under the default
//! relay's name carries it on one session too, with no line of a relay that
//! is not the default one. The role offers no resumable layer here
//! (`--resume-budget 0`), so the contract's road carries each session, and
//! the client reads the role's `/relays.json` once before it, as it reads a
//! named host's offer of the layer. It says that it did not run where this
//! host has no `sftp-server`, or no openssl for the role's certificate.

mod ssh_harness;
mod throughput_harness;

use std::io::Read;
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use throughput_harness::{Cell, Session};

const MIB: u64 = 1 << 20;
/// More than the default relay's 64 MiB of a session, under the role's 256.
const LEN: u64 = 72 * MIB;
/// The role: private targets (the test's server), 256 MiB a session, and
/// no resumable layer.
const ROLE: [&str; 5] = ["--allow-private", "--max-session-mib", "256", "--resume-budget", "0"];
/// The bound on one copy.
const LIMIT: Duration = Duration::from_secs(240);

/// Whether this host has an `sftp-server` for the test's server.
fn sftp_here() -> bool {
    let found = ssh_harness::sftp::server_path().is_some();
    if !found {
        eprintln!("did not run: no sftp-server here; PODSSH_TEST_SFTP_SERVER names one");
    }
    found
}

/// The file of [`LEN`] bytes in the session's home, where the test's
/// server writes too.
fn make_file(s: &Session, name: &str) {
    let block: Vec<u8> = (0..MIB as usize).map(|i| (i % 251) as u8).collect();
    let mut data = Vec::with_capacity(LEN as usize);
    for _ in 0..LEN / MIB {
        data.extend_from_slice(&block);
    }
    std::fs::write(s.home.join(name), data).unwrap();
}

/// `podssh cp -v --parallel 1 FILE DEST:far` through `cell`, with no proxy
/// of this host, no layer asked for and no budget of the environment:
/// its exit code, what it said on stderr, and the connections that the
/// test's server took for it.
fn copy_up(s: &Session, cell: &Cell, file: &str, far: &str) -> (Option<i32>, String, usize) {
    let ca = cell.args.iter().position(|a| a == "--ca-file").map(|i| cell.args[i + 1].clone()).unwrap();
    let (dest, middle) = cell.args.split_last().unwrap();
    let mut args =
        vec!["cp".to_string(), "-v".into(), "--timeout".into(), "600s".into(), "--parallel".into(), "1".into()];
    args.extend(middle.iter().skip(1).map(|a| if a == "-p" { "-P".to_string() } else { a.clone() }));
    args.extend([file.to_string(), format!("{dest}:{far}")]);
    let before = s.connections.load(Ordering::SeqCst);
    let mut child = s
        .stand_in(&args, &ca)
        .env_remove("PODSSH_RELAY_LAYER")
        .env_remove("PODSSH_SESSION_BUDGET")
        .current_dir(&s.home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let said = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let end = Instant::now() + LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the copy took more than {} s", LIMIT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let said = said.join().unwrap();
    (status.code(), said, s.connections.load(Ordering::SeqCst) - before)
}

/// The far copy is whole: as long as the file, with its bytes.
fn whole(s: &Session, file: &str, far: &str) -> bool {
    let (sent, got) = (std::fs::read(s.home.join(file)).unwrap(), std::fs::read(s.home.join(far)).unwrap_or_default());
    sent.len() as u64 == LEN && sent == got
}

#[test]
fn a_copy_past_64_mib_takes_one_session_at_the_user_s_own_role() {
    if !sftp_here() {
        return;
    }
    let s = Session::start("budget-own");
    let cell = match Cell::podssh_relay(&s, "podssh's relay role, 256 MiB a session", &ROLE) {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return;
        }
    };
    make_file(&s, "budget.bin");
    let (code, said, connections) = copy_up(&s, &cell, "budget.bin", "budget-far.bin");
    assert_eq!(code, Some(0), "{said}");
    assert!(whole(&s, "budget.bin", "budget-far.bin"), "the copy came whole: {said}");
    // The budget that the client took, as -v says it.
    let own = "the relay host relay-a.test is not the default relay's, and its /relays.json publishes 256 MiB a \
               session: a session carries up to 252 MiB before podssh cp opens a new one";
    assert!(said.contains(own), "the role's cap was taken: {said}");
    assert_eq!(connections, 1, "one session carried the copy: {said}");
    let events = std::fs::read_to_string(s.home.join("fake-relay-normal-events.log")).unwrap_or_default();
    let capped = events.lines().filter(|l| podssh_relay::serve::said::words(l) == "end close 1009 session byte cap");
    assert_eq!(capped.count(), 0, "no session ended at the role's cap: {events}");
}

#[test]
fn the_default_relay_s_published_cap_is_taken_with_no_line() {
    if !sftp_here() {
        return;
    }
    let s = Session::start("budget-default");
    let cell = match Cell::podssh_relay_as_default(&s, &ROLE) {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return;
        }
    };
    make_file(&s, "budget.bin");
    let (code, said, connections) = copy_up(&s, &cell, "budget.bin", "budget-far.bin");
    assert_eq!(code, Some(0), "{said}");
    assert!(whole(&s, "budget.bin", "budget-far.bin"), "the copy came whole: {said}");
    assert!(!said.contains("is not the default relay's"), "the default relay is not the user's own: {said}");
    assert_eq!(connections, 1, "one session under the published 256 MiB: {said}");
}
