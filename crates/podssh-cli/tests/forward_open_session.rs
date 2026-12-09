//! `podssh forward open` against OpenSSH's sshd (T-1168), software that podssh did not write
//! (`live_harness::sshd`): the probe script runs in the shell of a real host, and a forward of
//! a port it listed carries bytes. Host and client are one machine, so the listener of the test
//! is "the host's" server. A host with no sshd skips with a line, as its neighbours do. A host
//! with no `/proc/net/tcp`, `ss` or `netstat` cannot be made here: the script reads `/proc`
//! of the machine that runs it, and the product has no seam to hide it, so that case is
//! covered by the parser's unit tests only.
#![cfg(unix)]

mod cleanup;
mod live_harness;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(30);

/// A server and the arguments that reach it.
struct Host {
    dir: PathBuf,
    args: Vec<String>,
    _sshd: live_harness::sshd::Sshd,
}

/// A podssh process that is killed when the test ends.
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A fresh directory, removed when the test ends.
fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-forward-open-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir
}

/// A port that nothing here listens on now.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The sshd and the arguments of `forward open` for it, or `None`, said, where no sshd runs here.
fn start(tag: &str) -> Option<Host> {
    let dir = scratch(tag);
    let bin = env!("CARGO_BIN_EXE_podssh");
    let key = dir.join("id");
    let made = Command::new(bin)
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .stdin(Stdio::null())
        .status()
        .expect("podssh keygen runs");
    assert!(made.success());
    let sshd = match live_harness::sshd::start(&dir, &key.with_extension("pub")) {
        Ok(sshd) => sshd,
        Err(why) => {
            eprintln!("did not run: {why}");
            return None;
        }
    };
    let known = format!("UserKnownHostsFile={}", dir.join("known_hosts").display());
    let mut args: Vec<String> = ["forward", "open", "--direct", "-p"].map(String::from).to_vec();
    args.push(sshd.port.to_string());
    args.extend(["-i".to_string(), key.display().to_string()]);
    for option in ["BatchMode=yes", "IdentitiesOnly=yes", "IdentityAgent=none", "StrictHostKeyChecking=accept-new"] {
        args.extend(["-o".to_string(), option.to_string()]);
    }
    args.extend(["-o".to_string(), known]);
    Some(Host { dir, args, _sshd: sshd })
}

impl Host {
    /// `podssh forward open ARGS... user@127.0.0.1`, on the loopback and with no terminal.
    fn command(&self, more: &[&str]) -> Command {
        let mut cmd = live_harness::command(&self.dir, &[]);
        cmd.args(&self.args).args(more).arg(format!("{}@127.0.0.1", live_harness::this_user()));
        cmd.env("PODSSH_SETTINGS", "none").env("TERM", "dumb");
        for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"] {
            cmd.env_remove(name);
        }
        cmd.stdin(Stdio::null());
        cmd
    }
}

/// The lines of a pipe, as they come, so that a wait on one has a limit.
fn lines<R: Read + Send + 'static>(pipe: R) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    rx
}

/// What a pipe has said so far, waiting a moment for the last lines of a process that ended.
fn drained(rx: &mpsc::Receiver<String>) -> Vec<String> {
    let mut all = Vec::new();
    while let Ok(line) = rx.recv_timeout(Duration::from_millis(500)) {
        all.push(line);
    }
    all
}

/// The list of the host holds the port of a listener of this test, bound to the loopback.
#[test]
fn the_list_of_a_real_host_holds_the_port_of_a_listener_here() {
    let Some(host) = start("list") else { return };
    let port = live_harness::echo_server();
    let mut cmd = host.command(&["--list"]);
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("podssh runs");
    let (out, err) = (lines(child.stdout.take().unwrap()), lines(child.stderr.take().unwrap()));
    let mut child = Guard(child);
    let end = Instant::now() + LIMIT;
    while child.0.try_wait().expect("wait").is_none() {
        assert!(Instant::now() < end, "forward open --list did not end in time");
        std::thread::sleep(Duration::from_millis(50));
    }
    let status = child.0.wait().expect("wait");
    let said = drained(&out);
    let errs = drained(&err);
    assert_eq!(status.code(), Some(0), "stdout {said:?} stderr {errs:?}");
    // A row is `PORT  BIND  PROCESS`, the port first.
    let row = said.iter().find(|l| l.split_whitespace().next() == Some(&port.to_string()));
    let row = row.unwrap_or_else(|| panic!("port {port} is not listed: {said:?} {errs:?}"));
    assert!(row.contains("127.0.0.1"), "the listener is bound to 127.0.0.1: {row}");
}

/// `--target PORT --local-port LOCAL` prints the URL, and a byte written to LOCAL comes back from
/// the listener of this test, through the host's sshd.
#[test]
fn a_target_is_forwarded_and_carries_bytes_to_the_listener() {
    let Some(host) = start("target") else { return };
    let port = live_harness::echo_server();
    let local = free_port();
    let target = port.to_string();
    let local_arg = local.to_string();
    let mut child = host
        .command(&["--target", &target, "--local-port", &local_arg])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("podssh runs");
    let (out, err) = (lines(child.stdout.take().unwrap()), lines(child.stderr.take().unwrap()));
    let child = Guard(child);
    let url = out.recv_timeout(LIMIT).unwrap_or_else(|e| panic!("no URL on stdout ({e}): {:?}", drained(&err)));
    assert_eq!(url, format!("http://localhost:{local}/"));
    // The listener of the forward comes up after the login: try until it accepts.
    let end = Instant::now() + LIMIT;
    let mut stream = loop {
        match TcpStream::connect_timeout(&format!("127.0.0.1:{local}").parse().unwrap(), Duration::from_secs(2)) {
            Ok(stream) => break stream,
            Err(e) => {
                assert!(Instant::now() < end, "nothing listens on {local}: {e}: {:?}", drained(&err));
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    };
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    stream.set_write_timeout(Some(Duration::from_secs(10))).unwrap();
    stream.write_all(b"hello forward open\n").unwrap();
    let mut echoed = String::new();
    BufReader::new(&stream).read_line(&mut echoed).expect("the echo came back");
    assert_eq!(echoed, "hello forward open\n");
    drop(child);
}
