//! `podssh mux` (T-1082) as processes, against the test's SSH server, which
//! counts its connections: `start` sends a master into the background, two
//! `exec` and two forwards go over its one connection, `forward rm` closes
//! one forward live while the other still carries, `check` and `stop` speak
//! to it; with no mux, `exec` fails with 255, and `PODSSH_LISTEN=no`
//! refuses `start` and `forward add` (78). A lost connection in a command
//! says so with 255, `list` names a host as `start` did, and a second
//! `start` names what it did not take (T-1114). Starts of one host at once
//! give one master, and each gives 0 (T-1132). On Unix the mux is `podssh ssh`'s control master,
//! so this is the front over it; Windows' named pipe has `src/mux/frame.rs`'s
//! tests and the lead's build for Windows.
#![cfg(unix)]

mod cleanup;
mod ssh_harness;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(30);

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

/// The short place of the socket, removed when the test ends: the socket
/// and its host's file, then its directories, each only when empty, as
/// another mux of this user can share them.
struct ShortPlace(PathBuf);

impl Drop for ShortPlace {
    fn drop(&mut self) {
        // As text: Path::starts_with compares whole components.
        let short = |p: &std::path::Path| p.to_string_lossy().starts_with("/tmp/podssh-");
        if !short(&self.0) {
            return;
        }
        let _ = std::fs::remove_file(&self.0);
        // A master that lost its connection leaves its host's file to `list`.
        let _ = std::fs::remove_file(self.0.with_extension("host"));
        // A start that was killed in its turn leaves the turn's file.
        let _ = std::fs::remove_file(self.0.with_extension("lock"));
        let mut dir = self.0.parent();
        while let Some(d) = dir.filter(|d| short(d)) {
            let _ = std::fs::remove_dir(d);
            dir = d.parent();
        }
    }
}

struct Setup {
    home: PathBuf,
    /// The test's own user of the server, so that each test's mux has its
    /// own key: where the cache's places are too long (macOS's TMPDIR), each
    /// socket of this user goes to one short place, where two tests that run
    /// at once must not meet.
    host: String,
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
    Setup { home, host: format!("podtest-{name}@127.0.0.1"), port, connections, _runtime: runtime }
}

impl Setup {
    /// `podssh mux WORDS`, in this test's home and cache.
    fn mux(&self, words: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        // The working directory too: its .podssh is a place of the cache,
        // which a run whose cache is too deep would take in the source tree.
        cmd.arg("mux")
            .args(words)
            .current_dir(&self.home)
            .env("HOME", &self.home)
            .env("PODSSH_CACHE_DIR", self.home.join("cache"))
            .env("PODSSH_SSH_CONFIG", "none")
            // No road but the test's own, also where a start fails.
            .env("PODSSH_LAST_RESORT", "no")
            .env("PODSSH_TRANSIT", "no")
            .env("PODSSH_FORWARDER_FALLBACK", "no")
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
        self.start_as(&self.host)
    }

    /// [`start`](Self::start) of `host`, a name of the test's server.
    fn start_as(&self, host: &str) -> Command {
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
            host,
        ])
    }
}

fn ran(mut cmd: Command) -> Output {
    let child = cmd.spawn().unwrap();
    waited(child, &format!("{cmd:?}"))
}

/// The output of `child`, which must end within the limit.
fn waited(mut child: std::process::Child, what: &str) -> Output {
    let deadline = Instant::now() + LIMIT;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("{what} did not end within {LIMIT:?}");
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

/// Within the limit, the file at `path` is gone.
fn gone(path: &str) -> bool {
    let deadline = Instant::now() + LIMIT;
    while std::path::Path::new(path).exists() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// The fields of the one line of `out`'s stdout, split at each tab.
fn fields(out: &Output) -> Vec<String> {
    let text = text(&out.stdout);
    assert_eq!(text.lines().count(), 1, "one line: {text:?}");
    text.trim_end().split('\t').map(str::to_string).collect()
}

/// The fields of the line of `list` whose place is `socket`, if one is: the
/// other directories of the cache may hold another mux of this user.
fn listed(s: &Setup, socket: &str) -> Option<Vec<String>> {
    let out = ran(s.mux(&["list"]));
    assert_eq!(out.status.code(), Some(0), "list: {}", text(&out.stderr));
    let text = text(&out.stdout);
    let line = text.lines().find(|line| line.ends_with(&format!("\t{socket}")))?;
    Some(line.split('\t').map(str::to_string).collect())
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
    let socket = text(&out.stdout).trim().to_string();
    // Before the mux, so dropped after it.
    let _short = ShortPlace(PathBuf::from(&socket));
    let _mux = Detached(pid_of(&err));
    assert!(socket.ends_with(&format!("/mux/{}.sock", s.host)), "start's stdout: {socket:?}");
    assert!(std::path::Path::new(&socket).exists(), "no socket at {socket}");
    // A second start finds it, makes nothing, and names what it did not
    // take: its forward and the connection flags of the test.
    let target = echo_server();
    let (one, two, three) = (free_port(), free_port(), free_port());
    let spec = |port: u16| format!("{port}:127.0.0.1:{target}");
    let mut again = s.start();
    again.args(["-L", &spec(three)]);
    let again = ran(again);
    let said = text(&again.stderr);
    assert_eq!(again.status.code(), Some(0), "{said}");
    assert_eq!(said.lines().count(), 1, "one line: {said}");
    let not_taken = format!("-L {}", spec(three));
    for words in ["runs already", not_taken.as_str(), "the connection flags", "podssh mux forward add -L"] {
        assert!(said.contains(words), "{words}: {said}");
    }
    assert!(TcpStream::connect(("127.0.0.1", three)).is_err(), "a start that found its mux opened a forward");
    // Two commands, each through the one connection.
    for _ in 0..2 {
        let out = ran(s.mux(&["exec", &s.host, "greet"]));
        assert_eq!(out.status.code(), Some(0), "exec: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), ssh_harness::GREETING);
    }
    let file = s.home.join("ran");
    let append = format!("append {} 3 0", file.display());
    let out = ran(s.mux(&["exec", &s.host, &append]));
    assert_eq!(out.status.code(), Some(3), "the command's status: {}", text(&out.stderr));
    assert_eq!(s.connections.load(Ordering::SeqCst), 1, "each exec went over the mux's one connection");
    // PODSSH_LISTEN=no refuses a forward before the mux is asked (78).
    for (flag, forward) in [("-L", spec(three)), ("-D", three.to_string())] {
        let mut cmd = s.mux(&["forward", "add", flag, &forward, &s.host]);
        cmd.env("PODSSH_LISTEN", "no");
        let out = ran(cmd);
        assert_eq!(out.status.code(), Some(78), "forward add {flag}: {}", text(&out.stderr));
        assert!(text(&out.stderr).contains("PODSSH_LISTEN=no"), "{}", text(&out.stderr));
        assert!(TcpStream::connect(("127.0.0.1", three)).is_err(), "forward add {flag} listened");
    }
    // Two forwards added live; one removed, and the other still carries.
    for port in [one, two] {
        let out = ran(s.mux(&["forward", "add", "-L", &spec(port), &s.host]));
        assert_eq!(out.status.code(), Some(0), "forward add {port}: {}", text(&out.stderr));
    }
    assert!(echoes(one) && echoes(two), "both forwards carry");
    let out = ran(s.mux(&["forward", "rm", "-L", &spec(one), &s.host]));
    assert_eq!(out.status.code(), Some(0), "forward rm: {}", text(&out.stderr));
    assert!(closed(one), "the forward that was removed still listens");
    assert!(echoes(two), "the other forward stopped with it");
    // A remote one: the master asks its server, which is on this host.
    for (word, carries) in [("add", true), ("rm", false)] {
        let out = ran(s.mux(&["forward", word, "-R", &spec(three), &s.host]));
        assert_eq!((out.status.code(), echoes(three)), (Some(0), carries), "forward {word} -R: {}", text(&out.stderr));
    }
    let out = ran(s.mux(&["forward", "rm", "-L", &spec(one), &s.host]));
    assert_eq!(out.status.code(), Some(255), "a forward that is gone: {}", text(&out.stderr));
    assert_eq!(s.connections.load(Ordering::SeqCst), 1, "the forwards went over the same connection");
    // check, list, then stop: the mux ends, and its socket goes. check
    // writes running, the pid and the socket; list, the host first.
    let out = ran(s.mux(&["check", &s.host]));
    assert_eq!(out.status.code(), Some(0), "check: {}", text(&out.stderr));
    let check = fields(&out);
    assert_eq!(check.len(), 3, "{check:?}");
    assert!(check[0] == "running" && check[1].parse::<u32>().is_ok() && check[2] == socket, "{check:?}");
    let row = listed(&s, &socket).expect("list names the mux");
    assert_eq!(row, [s.host.as_str(), "running", check[1].as_str(), socket.as_str()], "list");
    let out = ran(s.mux(&["stop", &s.host]));
    assert_eq!(out.status.code(), Some(0), "stop: {}", text(&out.stderr));
    assert!(gone(&socket), "the socket stayed after stop");
    assert!(closed(two), "a forward of the mux outlived it");
    let out = ran(s.mux(&["exec", &s.host, "greet"]));
    assert_eq!(out.status.code(), Some(255), "exec with no mux: {}", text(&out.stderr));
    assert!(text(&out.stderr).contains(&format!("no mux of {}", s.host)), "{}", text(&out.stderr));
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
    let out = ran(s.mux(&["check", &s.host]));
    assert_eq!(out.status.code(), Some(255), "{}", text(&out.stderr));
}

/// A host that is no plain name is listed as `start` named it, and `check`
/// and `stop` take it, as they take the key of its socket (T-1114, F5).
#[test]
fn a_host_that_is_no_plain_name_is_listed_as_start_named_it() {
    let s = setup("named");
    // The port is -p's, as in each start of the test.
    let host = format!("ssh://{}", s.host);
    let out = ran(s.start_as(&host));
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "start: {err}");
    let socket = text(&out.stdout).trim().to_string();
    let _short = ShortPlace(PathBuf::from(&socket));
    let _mux = Detached(pid_of(&err));
    let key = socket.rsplit('/').next().and_then(|name| name.strip_suffix(".sock")).unwrap().to_string();
    assert!(key.contains('+'), "a host with :/ has a key with a digest: {key}");
    let row = listed(&s, &socket).expect("list names the mux");
    assert_eq!((row.len(), row[0].as_str(), row[1].as_str()), (4, host.as_str(), "running"), "{row:?}");
    for name in [host.as_str(), key.as_str()] {
        let out = ran(s.mux(&["check", name]));
        assert_eq!(out.status.code(), Some(0), "check {name}: {}", text(&out.stderr));
    }
    let out = ran(s.mux(&["stop", &host]));
    assert_eq!(out.status.code(), Some(0), "stop: {}", text(&out.stderr));
    assert!(gone(&socket), "the socket stayed after stop");
    let kept = std::path::Path::new(&socket).with_extension("host");
    assert!(!kept.exists(), "the host's file stayed after stop: {}", kept.display());
    assert_eq!(listed(&s, &socket), None, "list names a mux that stopped");
}

/// A connection lost in a command says so in one line, and gives 255, as
/// `podssh ssh` says it; the mux ends with its connection (T-1114, F1).
#[test]
fn a_connection_lost_in_a_command_says_so() {
    let s = setup("lost");
    for (command, said) in [
        ("cut-bare 0", "was lost before the session ended"),
        ("cut 0", "was lost before the output ended (the remote command had exited with 0)"),
    ] {
        let out = ran(s.start());
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "start: {err}");
        let socket = text(&out.stdout).trim().to_string();
        let _short = ShortPlace(PathBuf::from(&socket));
        let _mux = Detached(pid_of(&err));
        let out = ran(s.mux(&["exec", &s.host, command]));
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(255), "{command}: {err}");
        assert_eq!(err.lines().filter(|line| line.contains(said)).count(), 1, "{command}: {err}");
        assert!(gone(&socket), "{command}: the mux outlived its connection");
    }
}

/// Where each place of the cache is too long for a socket's address (macOS's
/// TMPDIR, a deep home), the socket goes to `/tmp/podssh-UID/mux`, and each
/// client finds it there: the gate's macOS run refused it with 78 before.
#[test]
fn a_deep_cache_puts_the_socket_in_the_short_place() {
    let s = setup("deep");
    let deep = s.home.join("d".repeat(60)).join("e".repeat(60));
    std::fs::create_dir_all(&deep).unwrap();
    let with_deep = |mut cmd: Command| {
        // The working directory too: its .podssh is a place of the cache.
        cmd.env("PODSSH_CACHE_DIR", deep.join("cache")).env("HOME", &deep).env("TMPDIR", &deep).current_dir(&deep);
        // XDG_RUNTIME_DIR is a short place of its own: without it, the last one.
        cmd.env_remove("XDG_RUNTIME_DIR");
        cmd
    };
    let host = format!("ssh://{}", s.host);
    let out = ran(with_deep(s.start_as(&host)));
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "start: {err}");
    let socket = text(&out.stdout).trim().to_string();
    // Declared before the mux, so dropped after it: the gate fails a run
    // that leaves a podssh-* entry in the temporary directory (T-272).
    let _short = ShortPlace(PathBuf::from(&socket));
    let _mux = Detached(pid_of(&err));
    assert!(socket.starts_with("/tmp/podssh-") && socket.contains("/mux/"), "the short place: {socket}");
    let out = ran(with_deep(s.mux(&["check", &host])));
    assert_eq!(out.status.code(), Some(0), "check finds it: {}", text(&out.stderr));
    let out = ran(with_deep(s.mux(&["stop", &host])));
    assert_eq!(out.status.code(), Some(0), "stop: {}", text(&out.stderr));
}

/// A stdout that refuses the command's output (`/dev/full`): a command that
/// gave 0 gives 74 with one line, and one that failed keeps its status, as
/// in podssh ssh (T-1130). The mux writes to the descriptor that exec
/// passed it, and says so to exec.
#[test]
fn a_full_stdout_gives_74_where_the_command_gave_0() {
    // macOS has no /dev/full; the other tests of a full stdout are Linux's.
    if !Path::new("/dev/full").exists() {
        eprintln!("did not run: this host has no /dev/full");
        return;
    }
    let s = setup("full");
    let out = ran(s.start());
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "start: {err}");
    let socket = text(&out.stdout).trim().to_string();
    let _short = ShortPlace(PathBuf::from(&socket));
    let _mux = Detached(pid_of(&err));
    for (command, code, lines) in [("greet", 74, 1), ("exit 4", 4, 0)] {
        let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
        let mut cmd = s.mux(&["exec", &s.host, command]);
        cmd.env("PODSSH_LAST_RESORT", "no").env("PODSSH_TRANSIT", "no").env("PODSSH_FORWARDER_FALLBACK", "no");
        cmd.stdout(full);
        let out = ran(cmd);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{command}: {err}");
        let said: Vec<&str> = err.lines().filter(|l| l.contains("the output could not be written")).collect();
        assert_eq!(said.len(), lines, "{command}: {err}");
        assert!(said.iter().all(|l| l.contains("No space left on device") && !l.contains("os error")), "{err}");
    }
}

/// Three starts of one host at once (T-1132): each gives 0 and the same
/// place; one master runs on one connection, and each other start says in
/// one line that it runs already. Before, the master's socket, made before
/// its connection, refused the others' binds with 255.
#[test]
fn starts_at_once_give_one_master_and_each_gives_0() {
    let s = setup("race");
    let children: Vec<_> = (0..3).map(|_| s.start().spawn().unwrap()).collect();
    let outs: Vec<Output> = children.into_iter().map(|child| waited(child, "mux start")).collect();
    let socket = text(&outs[0].stdout).trim().to_string();
    // Before the mux, so dropped after it.
    let _short = ShortPlace(PathBuf::from(&socket));
    let master = |out: &&Output| text(&out.stderr).contains("in the background, pid ");
    let masters: Vec<&Output> = outs.iter().filter(master).collect();
    let _mux = masters.first().map(|out| Detached(pid_of(&text(&out.stderr))));
    for out in &outs {
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "start: {err}");
        assert_eq!(text(&out.stdout).trim(), socket, "each start names one place: {err}");
        assert!(!err.contains("listens on it already"), "{err}");
    }
    assert_eq!(masters.len(), 1, "one master: {:?}", outs.iter().map(|o| text(&o.stderr)).collect::<Vec<_>>());
    for out in outs.iter().filter(|out| !master(out)) {
        let err = text(&out.stderr);
        assert_eq!(err.lines().count(), 1, "one line: {err}");
        assert!(err.contains("runs already"), "{err}");
    }
    assert_eq!(s.connections.load(Ordering::SeqCst), 1, "the starts made one connection");
    let turn = std::path::Path::new(&socket).with_extension("lock");
    assert!(!turn.exists(), "the turn's file stayed: {}", turn.display());
    let out = ran(s.mux(&["exec", &s.host, "greet"]));
    assert_eq!(out.status.code(), Some(0), "exec: {}", text(&out.stderr));
    let out = ran(s.mux(&["stop", &s.host]));
    assert_eq!(out.status.code(), Some(0), "stop: {}", text(&out.stderr));
    assert!(gone(&socket), "the socket stayed after stop");
}
