//! `podssh mux` (T-1082) as processes, against the test's SSH server, which
//! counts its connections: `start` sends a master into the background, two
//! `exec` and two forwards go over its one connection, `forward rm` closes
//! one forward live while the other still carries, `check` and `stop` speak
//! to it; with no mux, `exec` fails with 255, and `PODSSH_LISTEN=no`
//! refuses `start` (78). On Unix the mux is `podssh ssh`'s control master,
//! so this is the front over it; Windows' named pipe has `src/mux/frame.rs`'s
//! tests and the lead's build for Windows.
#![cfg(unix)]

mod cleanup;
mod ssh_harness;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(30);
const HOST: &str = "podtest@127.0.0.1";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("podssh-mux-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir
}

/// The mux in the background, ended when the test ends, also when it fails.
struct Detached(i32);

impl Drop for Detached {
    fn drop(&mut self) {
        // SAFETY: a signal to the pid of the test's own mux.
        unsafe { libc::kill(self.0, libc::SIGKILL) };
    }
}

struct Setup {
    home: PathBuf,
    port: u16,
    connections: Arc<std::sync::atomic::AtomicUsize>,
    _runtime: tokio::runtime::Runtime,
}

fn setup(name: &str) -> Setup {
    let home = scratch(name);
    let key = home.join("host_key");
    let made = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(made.success());
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let (port, connections) = runtime.block_on(ssh_harness::start_counting(&key));
    Setup { home, port, connections, _runtime: runtime }
}

impl Setup {
    /// `podssh mux WORDS`, in this test's home and cache.
    fn mux(&self, words: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.arg("mux")
            .args(words)
            .env("HOME", &self.home)
            .env("PODSSH_CACHE_DIR", self.home.join("cache"))
            .env("PODSSH_SSH_CONFIG", "none")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in
            ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK", "PODSSH_LISTEN"]
        {
            cmd.env_remove(name);
        }
        cmd
    }

    /// `mux start` with the flags of the test's server.
    fn start(&self) -> Command {
        let known = format!("UserKnownHostsFile={}", self.home.join("known_hosts").display());
        let port = self.port.to_string();
        self.mux(&[
            "start",
            "--direct",
            "-p",
            &port,
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            &known,
            HOST,
        ])
    }
}

fn ran(mut cmd: Command) -> Output {
    let mut child = cmd.spawn().unwrap();
    let deadline = Instant::now() + LIMIT;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("{cmd:?} did not end within {LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The background run's pid, from the line that `-f` writes.
fn pid_of(stderr: &str) -> i32 {
    let at = stderr.find("in the background, pid ").unwrap_or_else(|| panic!("no line of the background: {stderr}"));
    let rest = &stderr[at + "in the background, pid ".len()..];
    rest.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
}

/// A TCP server that sends back what it gets, each connection on a thread.
fn echo_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut buf = [0u8; 1024];
                while let Ok(n) = stream.read(&mut buf) {
                    if n == 0 || stream.write_all(&buf[..n]).is_err() {
                        return;
                    }
                }
            });
        }
    });
    port
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Whether a connection to `port` carries bytes there and back.
fn echoes(port: u16) -> bool {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    if stream.write_all(b"ping").is_err() {
        return false;
    }
    let mut got = [0u8; 4];
    stream.read_exact(&mut got).is_ok() && &got == b"ping"
}

/// Within the limit, nothing listens on `port` any more.
fn closed(port: u16) -> bool {
    let deadline = Instant::now() + LIMIT;
    while Instant::now() < deadline {
        if TcpStream::connect(("127.0.0.1", port)).is_err() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn one_connection_carries_each_exec_and_each_forward_until_stop() {
    let s = setup("one");
    let out = ran(s.start());
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "start: {err}");
    let _mux = Detached(pid_of(&err));
    let socket = text(&out.stdout).trim().to_string();
    assert!(socket.ends_with("/mux/podtest@127.0.0.1.sock"), "start's stdout: {socket:?}");
    assert!(std::path::Path::new(&socket).exists(), "no socket at {socket}");
    // A second start finds it, and makes nothing.
    let again = ran(s.start());
    assert_eq!(again.status.code(), Some(0), "{}", text(&again.stderr));
    assert!(text(&again.stderr).contains("runs already"), "{}", text(&again.stderr));
    // Two commands, each through the one connection.
    for _ in 0..2 {
        let out = ran(s.mux(&["exec", HOST, "greet"]));
        assert_eq!(out.status.code(), Some(0), "exec: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), ssh_harness::GREETING);
    }
    let file = s.home.join("ran");
    let append = format!("append {} 3 0", file.display());
    let out = ran(s.mux(&["exec", HOST, &append]));
    assert_eq!(out.status.code(), Some(3), "the command's status: {}", text(&out.stderr));
    assert_eq!(s.connections.load(Ordering::SeqCst), 1, "each exec went over the mux's one connection");
    // Two forwards added live; one removed, and the other still carries.
    let target = echo_server();
    let (one, two) = (free_port(), free_port());
    let spec = |port: u16| format!("{port}:127.0.0.1:{target}");
    for port in [one, two] {
        let out = ran(s.mux(&["forward", "add", "-L", &spec(port), HOST]));
        assert_eq!(out.status.code(), Some(0), "forward add {port}: {}", text(&out.stderr));
    }
    assert!(echoes(one) && echoes(two), "both forwards carry");
    let out = ran(s.mux(&["forward", "rm", "-L", &spec(one), HOST]));
    assert_eq!(out.status.code(), Some(0), "forward rm: {}", text(&out.stderr));
    assert!(closed(one), "the forward that was removed still listens");
    assert!(echoes(two), "the other forward stopped with it");
    let out = ran(s.mux(&["forward", "rm", "-L", &spec(one), HOST]));
    assert_eq!(out.status.code(), Some(255), "a forward that is gone: {}", text(&out.stderr));
    assert_eq!(s.connections.load(Ordering::SeqCst), 1, "the forwards went over the same connection");
    // check, list, then stop: the mux ends, and its socket goes.
    let out = ran(s.mux(&["check", HOST]));
    assert_eq!(out.status.code(), Some(0), "check: {}", text(&out.stderr));
    assert!(text(&out.stdout).starts_with("running\tpid "), "{}", text(&out.stdout));
    let out = ran(s.mux(&["list"]));
    assert!(text(&out.stdout).starts_with("podtest@127.0.0.1\trunning\tpid "), "{}", text(&out.stdout));
    let out = ran(s.mux(&["stop", HOST]));
    assert_eq!(out.status.code(), Some(0), "stop: {}", text(&out.stderr));
    let deadline = Instant::now() + LIMIT;
    while std::path::Path::new(&socket).exists() {
        assert!(Instant::now() < deadline, "the socket stayed after stop");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(closed(two), "a forward of the mux outlived it");
    let out = ran(s.mux(&["exec", HOST, "greet"]));
    assert_eq!(out.status.code(), Some(255), "exec with no mux: {}", text(&out.stderr));
    assert!(text(&out.stderr).contains("no mux of podtest@127.0.0.1"), "{}", text(&out.stderr));
    assert_eq!(s.connections.load(Ordering::SeqCst), 1);
}

#[test]
fn no_listener_is_made_where_podssh_listen_is_no() {
    let s = setup("nolisten");
    let mut cmd = s.start();
    cmd.env("PODSSH_LISTEN", "no");
    let out = ran(cmd);
    assert_eq!(out.status.code(), Some(78), "{}", text(&out.stderr));
    assert_eq!(s.connections.load(Ordering::SeqCst), 0, "a refused start connected");
    let out = ran(s.mux(&["check", HOST]));
    assert_eq!(out.status.code(), Some(255), "{}", text(&out.stderr));
}
