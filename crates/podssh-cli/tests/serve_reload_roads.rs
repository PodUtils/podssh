//! `podssh serve reload NAME` cycles the roads whose settings changed and
//! keeps the others (T-1076). Through the stand-in relay of the reverse
//! road, serve NAME runs on the pair stored under NAME. A reload that changed
//! nothing says so, cycles no road, says who may come in, and a session
//! held across it ends only on a word written after the reload's lines.
//! Then another pair is stored under NAME: the next reload cycles the pair's
//! road, names the relay but not the pair, and a new login reaches the node
//! on the new pair and runs its command. Unix's; a host with neither Python
//! nor openssl says that the test did not run.

#![cfg(unix)]

mod pair_harness;
mod ssh_harness;
mod throughput_harness;

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use throughput_harness::{lines_of, wait_for, Cell, Session};

/// The label of serve's node, and of the pair that replaces its own.
const LABEL: &str = "lab-roads";
const NEXT: &str = "lab-roads-next";
/// The command of the held session: a line when it runs, then a line that
/// it reads, so that it ends only once the test wrote after the reload.
const HELD: &str = "echo UP; read word; echo LIVED:$word";
/// How long a session that lives may take to end.
const END_LIMIT: Duration = Duration::from_secs(45);
/// How long the node may take to be online on the new pair after a cycle.
const CYCLE_LIMIT: Duration = Duration::from_secs(60);

const PINS: (&str, &str) = ("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1");

/// A child that is killed and reaped when the test leaves, at each end.
struct Running(Option<Child>);

impl Running {
    /// Its exit within `limit`, or None (killed) past it.
    fn exit_within(&mut self, limit: Duration) -> Option<ExitStatus> {
        let child = self.0.as_mut()?;
        let started = Instant::now();
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                self.0 = None;
                return Some(status);
            }
            if started.elapsed() > limit {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|s| s.to_string()).collect()
}

/// serve NAME's node and what a login needs.
struct Node {
    lines: Receiver<String>,
    ca: String,
    relay: String,
}

/// Pair LABEL and NEXT at the stand-in relay, and start serve LABEL with the
/// session's key; None where the stand-in cannot run here.
fn start(s: &Session) -> Option<Node> {
    let cell = match Cell::fake_relay_mode(s, "normal", "the stand-in relay") {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return None;
        }
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (relay, ca) = (at("--relay-host"), at("--ca-file"));
    for label in [LABEL, NEXT] {
        let mut pair = s.stand_in(&words(&["relay", "pair", label, "--relay-host", &relay]), &ca);
        let out = pair.env(PINS.0, PINS.1).output().unwrap();
        assert!(out.status.success(), "podssh relay pair {label}: {}", String::from_utf8_lossy(&out.stderr));
        s.revoke_later(label);
    }

    let file = s.home.join("authorized_keys");
    std::fs::copy(s.home.join("host_key.pub"), &file).unwrap();
    let shown = file.display().to_string();
    let serve = words(&["serve", LABEL, "--authorized-keys", &shown, "--shell", "/bin/sh"]);
    let mut cmd = s.stand_in(&serve, &ca);
    cmd.env(PINS.0, PINS.1).stdin(Stdio::null()).stderr(Stdio::piped());
    let mut node = cmd.spawn().unwrap();
    let lines = lines_of(&mut node);
    s.keep(node);
    wait_for(&lines, "serving").expect("serve's node starts");
    wait_for(&lines, "online").expect("the node is online");
    Some(Node { lines, ca, relay })
}

impl Node {
    /// `podssh ssh node://user@LABEL COMMAND` with the session's key.
    fn login(&self, s: &Session, command: &str) -> Command {
        let user = std::env::var("USER").unwrap_or_else(|_| "tester".into());
        let key = s.home.join("host_key").display().to_string();
        let mut args = words(&["ssh", "-i", &key, "-o", "IdentitiesOnly=yes"]);
        args.extend(s.common());
        args.extend([format!("node://{user}@{LABEL}"), command.into()]);
        let mut cmd = s.stand_in(&args, &self.ca);
        cmd.env(PINS.0, PINS.1).stdin(Stdio::null());
        cmd
    }

    /// `podssh serve reload LABEL`: exit 0, then the node's line that holds
    /// `needle`.
    fn reload(&self, s: &Session, needle: &str) -> String {
        let out = s.stand_in(&words(&["serve", "reload", LABEL]), &self.ca).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "serve reload: {}", String::from_utf8_lossy(&out.stderr));
        wait_for(&self.lines, needle).unwrap_or_else(|why| panic!("the reload's line: {why}"))
    }
}

/// A login that runs `echo DONE` within [`CYCLE_LIMIT`]: the node may still
/// be connecting on its new pair at the first tries.
fn done_within(node: &Node, s: &Session) -> Result<(), String> {
    let deadline = Instant::now() + CYCLE_LIMIT;
    loop {
        let out = node.login(s, "echo DONE").output().unwrap();
        if out.status.code() == Some(0) && String::from_utf8_lossy(&out.stdout) == "DONE\n" {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!("{:?}: {}", out.status.code(), String::from_utf8_lossy(&out.stderr)));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[test]
fn a_reload_keeps_the_roads_that_did_not_change_and_cycles_the_pairs_road_when_its_pair_did() {
    let s = Session::start("serve-reload-roads");
    let Some(node) = start(&s) else { return };

    // A session held across a reload that changed nothing lives on: it
    // ends only on the word that the test writes after the reload's lines.
    let mut held = node.login(&s, HELD);
    held.stdin(Stdio::piped());
    let mut child = held.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut input = child.stdin.take().expect("stdin");
    let out = stdout_of(&mut child);
    let mut running = Running(Some(child));
    assert_eq!(out.recv_timeout(Duration::from_secs(60)).as_deref(), Ok("UP"), "the session runs its command");
    let none = node.reload(&s, "no road's settings changed");
    assert!(none.contains("each road that runs keeps its link"), "{none}");
    // With no --allow and no net, the pair's connect token is the door.
    let door = wait_for(&node.lines, "the door is read at each login").expect("the reload says who may come in");
    assert!(door.contains("no road cycles for it"), "{door}");
    assert!(door.contains("the pair's connect token"), "{door}");
    assert!(running.exit_within(Duration::from_millis(500)).is_none(), "the held session waits for its word");
    writeln!(input, "after").unwrap();
    drop(input);
    let status = running.exit_within(END_LIMIT);
    assert_eq!(status.and_then(|s| s.code()), Some(0), "the held session lives past the reload to its end");
    assert_eq!(out.recv_timeout(Duration::from_secs(5)).as_deref(), Ok("LIVED:after"));

    // Another pair under the label: the pair's road cycles onto it.
    let cache = s.home.join("cache").join("podssh");
    let dirs: [PathBuf; 1] = [cache];
    let next = podssh_relay::pair::load_from(&dirs, NEXT).unwrap().expect("the second pair is stored");
    podssh_relay::pair::store_in_first(&dirs, LABEL, &next).expect("the second pair stored under the label");
    let cycled = node.reload(&s, "the pair's road cycled");
    let host = node.relay.split(':').next().unwrap_or(&node.relay);
    assert!(cycled.contains(host), "the line names the relay: {cycled}");
    assert!(!cycled.contains(&next.name), "no pair's name in a line: {cycled}");
    assert!(cycled.contains("the resumable layer keeps its sessions"), "{cycled}");

    // A login on the new pair reaches the node and runs its command.
    done_within(&node, &s).expect("a login on the new pair runs its command");

    // The same pair again: no road cycles.
    let again = node.reload(&s, "no road's settings changed");
    assert!(again.contains("SIGHUP"), "{again}");
}

/// The lines of a child's stdout, as they come.
fn stdout_of(child: &mut Child) -> Receiver<String> {
    let stdout = child.stdout.take().expect("stdout");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    rx
}
