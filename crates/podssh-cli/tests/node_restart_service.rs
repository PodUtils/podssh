//! A node that meets the relay's `409` for longer than the crate's 30 s
//! (T-1154, GitHub #391): a node run as a service (here a unit of systemd,
//! `INVOCATION_ID`, with no terminal) connects again for as long as its pair
//! is valid, says the age of the relay's hold once a minute, and comes
//! online once the old socket ends; a node run by hand ends at 30 s, as T-416
//! decided. The stand-in relay answers `409` while a node of the pair is
//! connected, so the first node stands for the socket that the relay holds.
//! The check says that it did not run when this host has no Python or no
//! openssl for the stand-in.
#![cfg(unix)]

mod ssh_harness;
mod throughput_harness;

use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use throughput_harness::{Cell, Session};

/// Wait until `text` holds `word`, within `limit`.
fn wait_for(text: &Arc<Mutex<String>>, word: &str, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if text.lock().unwrap().contains(word) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

/// Wait until `child` ends, within `limit`.
fn ends_within(child: &mut Child, limit: Duration) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    None
}

#[test]
fn a_service_node_waits_out_a_409_past_30_s_and_a_node_in_a_terminal_ends_at_30_s() {
    let session = Session::start("restart-service");
    let cell = match Cell::fake_relay(&session) {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return;
        }
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (relay, ca) = (at("--relay-host"), at("--ca-file"));
    let pins = ["--relay-addr".to_string(), "relay-a.test=127.0.0.1".to_string()];
    let command = |args: &[String]| session.stand_in(args, &ca);
    let mut args = vec!["relay".to_string(), "pair".into(), "lab".into(), "--relay-host".into(), relay];
    args.extend(pins.iter().cloned());
    let out = command(&args).stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "podssh relay pair: {}", String::from_utf8_lossy(&out.stderr));

    let mut node_args = vec!["node".to_string(), "lab".into(), format!("127.0.0.1:{}", session.port)];
    node_args.extend(pins.iter().cloned());
    // A test runner can itself run under a unit: each node's kind is set here.
    let start = |unit: bool| {
        let mut cmd = command(&node_args);
        match unit {
            true => cmd.env("INVOCATION_ID", "0123456789abcdef0123456789abcdef"),
            false => cmd.env_remove("INVOCATION_ID"),
        };
        let mut child = Kill(cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap());
        let lines = Arc::new(Mutex::new(String::new()));
        read_lines(&mut child.0, &lines);
        (child, lines)
    };
    let (mut first, first_lines) = start(false);
    assert!(wait_for(&first_lines, "online", Duration::from_secs(30)), "{}", first_lines.lock().unwrap());

    // Two more nodes of the pair meet 409 while the first holds it.
    let (mut by_hand, by_hand_lines) = start(false);
    let (mut service, service_lines) = start(true);
    assert!(wait_for(&service_lines, "(409)", Duration::from_secs(15)), "{}", service_lines.lock().unwrap());
    let held = Instant::now();

    // The node run by hand ends at its 30 s window (the crate's wait, with podssh's guard of T-1193 at
    // the deadline, not a backoff of up to 45 s after it); 45 s is the window and a margin for the
    // start and the exit, and stays.
    let ended = ends_within(&mut by_hand.0, Duration::from_secs(45));
    assert!(ended.is_some_and(|s| !s.success()), "{ended:?}: {}", by_hand_lines.lock().unwrap());
    assert!(service.0.try_wait().unwrap().is_none(), "{}", service_lines.lock().unwrap());

    // Past a minute, the service says how long the relay has held the name:
    // at its first 409 past the minute, which the crate's backoff (up to 45 s,
    // jittered) can put that much after it. The limit counts from the first
    // 409, as the age does, with 15 s for the try itself.
    let limit = Duration::from_secs(60 + 45 + 15).saturating_sub(held.elapsed());
    let aged = wait_for(&service_lines, "the relay has held this name for 1 min", limit);
    assert!(aged, "{}", service_lines.lock().unwrap());
    assert!(!service_lines.lock().unwrap().contains("online"), "{}", service_lines.lock().unwrap());

    // The first node ends: its socket goes, and the service comes online.
    first.0.kill().unwrap();
    first.0.wait().unwrap();
    assert!(wait_for(&service_lines, "online", Duration::from_secs(60)), "{}", service_lines.lock().unwrap());
    assert!(service.0.try_wait().unwrap().is_none(), "the node serves on");
}

/// Kill a node at the end of a test.
struct Kill(Child);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Each line of the child's stderr, into `lines`.
fn read_lines(child: &mut Child, lines: &Arc<Mutex<String>>) {
    let (lines, stderr) = (lines.clone(), child.stderr.take().unwrap());
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let mut text = lines.lock().unwrap();
            text.push_str(&line);
            text.push('\n');
        }
    });
}
