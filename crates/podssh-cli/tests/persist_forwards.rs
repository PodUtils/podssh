//! The state word of each forward (T-840) against OpenSSH's sshd, software
//! that podssh did not write (`live_harness::sshd`), with `--direct`. With
//! `--persist -N -L`, a stand-in of the network between podssh and the
//! server cuts the link and refuses each dial for a while: the forward says
//! `waiting`, with the loss, then `up` once the link is back, and carries
//! again. A server with `AllowTcpForwarding no` refuses a `-R` (`refused`,
//! with `--persist` too), as `--result-file` lists it. `-W` and `-L` follow
//! one rule and say one line (T-1115): the policy's refusal is `refused`
//! with the code's words, and a target that is down fails one connection
//! and leaves the word. `-N` has no pty and so no `~#`: the lines of
//! `--persist` and the result file carry the words. A host with no sshd
//! skips each test with a line, as its neighbours do.
//! Ctrl-C ends `--persist -N` as `interrupted`, with 130 and its result
//! file, both while the forwards are up and in the wait after a loss (T-866).
#![cfg(unix)]

mod cleanup;
mod live_harness;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long each step may take: a new connection of `--persist` waits the
/// relay's backoff first, a few seconds at its first attempts.
const LIMIT: Duration = Duration::from_secs(60);

/// A fresh directory, removed when the test ends.
fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-persist-fwd-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir
}

/// A key of the test, and OpenSSH's server that takes it with the lines
/// `more` in its configuration; `None`, said, where no sshd runs here.
fn server(dir: &Path, more: &str) -> Option<(PathBuf, live_harness::sshd::Sshd)> {
    let key = dir.join("id");
    let made = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .stdin(Stdio::null())
        .status()
        .expect("podssh keygen runs");
    assert!(made.success());
    match live_harness::sshd::start_with(dir, &key.with_extension("pub"), more) {
        Ok(sshd) => Some((key, sshd)),
        Err(why) => {
            eprintln!("did not run: {why}");
            None
        }
    }
}

/// `podssh ssh --direct` to this user at `port` with `key`, and `flags`.
fn podssh(dir: &Path, key: &Path, port: u16, flags: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.args(["ssh", "--direct", "-p", &port.to_string(), "-i"]).arg(key);
    cmd.args(["-o", "BatchMode=yes", "-o", "IdentitiesOnly=yes", "-o", "IdentityAgent=none"]);
    cmd.args(["-o", "StrictHostKeyChecking=accept-new", "-o"]);
    cmd.arg(format!("UserKnownHostsFile={}", dir.join("known_hosts").display()));
    cmd.args(flags).arg(format!("{}@127.0.0.1", live_harness::this_user()));
    cmd.env("PODSSH_SSH_CONFIG", "none").env("PODSSH_SETTINGS", "none").env("HOME", dir);
    for name in ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"] {
        cmd.env_remove(name);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    cmd
}

/// A process that is killed when the test ends, also when it fails, with
/// its stderr as it comes.
struct Running {
    child: Child,
    err: Arc<Mutex<String>>,
}

impl Running {
    fn start(mut cmd: Command) -> Running {
        let mut child = cmd.spawn().expect("podssh ssh runs");
        let err = Arc::new(Mutex::new(String::new()));
        let (mut from, into) = (child.stderr.take().unwrap(), err.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = from.read(&mut buf) {
                if n == 0 {
                    break;
                }
                into.lock().unwrap().push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        });
        Running { child, err }
    }

    fn err(&self) -> String {
        self.err.lock().unwrap().clone()
    }

    /// Until stderr, from byte `from` on, has a line that holds `want`:
    /// where that line ends.
    fn line_with(&mut self, want: &str, from: usize) -> usize {
        let deadline = Instant::now() + LIMIT;
        loop {
            let err = self.err();
            if let Some(at) = err.get(from..).and_then(|rest| rest.find(want)) {
                let end = err[from + at..].find('\n').map_or(err.len(), |n| from + at + n);
                return end;
            }
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("podssh ended ({status}) before a line with {want:?}: {err}");
            }
            assert!(Instant::now() < deadline, "no line with {want:?} within {LIMIT:?}: {err}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The network between podssh and the server, as the test sets it: while
/// open, each connection to its port goes on to the server; [`Gate::cut`]
/// ends each one and closes the port, so that each dial is refused, until
/// [`Gate::open`] listens on it again.
struct Gate {
    port: u16,
    open: Arc<AtomicBool>,
    links: Arc<Mutex<Vec<TcpStream>>>,
}

impl Gate {
    fn new(server: u16) -> Gate {
        let first = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = first.local_addr().unwrap().port();
        let (open, links) = (Arc::new(AtomicBool::new(true)), Arc::new(Mutex::new(Vec::new())));
        let gate = Gate { port, open: open.clone(), links: links.clone() };
        std::thread::spawn(move || {
            let mut listener = Some(first);
            loop {
                if !open.load(Ordering::SeqCst) {
                    listener = None;
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                }
                // std sets SO_REUSEADDR on Unix: the port binds again at once.
                if listener.is_none() {
                    listener = TcpListener::bind(("127.0.0.1", port)).ok();
                }
                let Some(bound) = &listener else {
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                };
                let _ = bound.set_nonblocking(true);
                match bound.accept() {
                    Ok((client, _)) => pass(client, server, &links),
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        });
        gate
    }

    fn cut(&self) {
        self.open.store(false, Ordering::SeqCst);
        for link in self.links.lock().unwrap().drain(..) {
            let _ = link.shutdown(Shutdown::Both);
        }
    }

    fn open(&self) {
        self.open.store(true, Ordering::SeqCst);
    }
}

/// One connection through the gate, both ways, each half on a thread.
fn pass(client: TcpStream, server: u16, links: &Mutex<Vec<TcpStream>>) {
    let _ = client.set_nonblocking(false);
    let Ok(far) = TcpStream::connect(("127.0.0.1", server)) else { return };
    let mut kept = links.lock().unwrap();
    for (from, to) in [(&client, &far), (&far, &client)] {
        let (Ok(mut from), Ok(mut to)) = (from.try_clone(), to.try_clone()) else { return };
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut from, &mut to);
            let _ = to.shutdown(Shutdown::Both);
        });
    }
    kept.push(client);
    kept.push(far);
}

/// A port of the loopback that nothing holds now, for a listener of `-L`.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// `bytes` through the listener of `-L` at `port`, to the echo and back
/// within `wait`.
fn echoes(port: u16, bytes: &[u8], wait: Duration) -> bool {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else { return false };
    let _ = stream.set_read_timeout(Some(wait));
    if stream.write_all(bytes).is_err() {
        return false;
    }
    let mut back = vec![0u8; bytes.len()];
    stream.read_exact(&mut back).is_ok() && back == bytes
}

#[test]
fn persist_l_says_waiting_through_a_cut_and_up_once_back() {
    let dir = scratch("cut");
    let Some((key, sshd)) = server(&dir, "") else { return };
    let gate = Gate::new(sshd.port);
    let (echo, local) = (live_harness::echo_server(), free_port());
    let spec = format!("{local}:127.0.0.1:{echo}");
    let mut run = Running::start(podssh(&dir, &key, gate.port, &["--persist", "-N", "-L", spec.as_str()]));

    let at = run.line_with(&format!("{spec}: up"), 0);
    assert!(echoes(local, b"before the cut", Duration::from_secs(10)), "{}", run.err());

    gate.cut();
    // The line of the change names the loss after the word.
    let at = run.line_with(&format!("{spec}: waiting: "), at);
    // No link carries the listener through the loss.
    let during = echoes(local, b"during the cut", Duration::from_millis(1500));
    assert!(!during, "a connection was carried with no link: {}", run.err());

    gate.open();
    run.line_with(&format!("{spec}: up"), at);
    assert!(echoes(local, b"after the cut", Duration::from_secs(10)), "{}", run.err());
}

#[test]
fn a_server_that_forbids_forwarding_refuses_r() {
    let dir = scratch("refused");
    let Some((key, sshd)) = server(&dir, "AllowTcpForwarding no\n") else { return };
    let echo = live_harness::echo_server();

    // With --persist, a refused -R is a warning, and its word a line.
    let spec = format!("0:127.0.0.1:{echo}");
    let mut run = Running::start(podssh(&dir, &key, sshd.port, &["--persist", "-N", "-R", spec.as_str()]));
    run.line_with(&format!("-R {spec}: refused"), 0);
    drop(run);

    // Without it, ExitOnForwardFailure ends the run, and the result lists
    // the forward refused; a -R refusal carries no reason in SSH.
    let result = dir.join("r.json");
    let path = result.to_str().unwrap();
    let flags = ["-N", "-o", "ExitOnForwardFailure=yes", "-R", spec.as_str(), "--result-file", path];
    let (r, _) = finished(podssh(&dir, &key, sshd.port, &flags), &result, Some(255));
    let f = &r["forwards"][0];
    assert_eq!(
        (f["name"].as_str(), f["state"].as_str()),
        (Some(format!("-R {spec}").as_str()), Some("refused")),
        "{r}"
    );
    assert!(f["reason"].is_null(), "{r}");
}

/// What a forward's object in the result file says: its state, its failed
/// connections, its reason and the server's text (`said`, absent with none).
fn word_of(f: &serde_json::Value) -> (Option<&str>, Option<u64>, Option<&str>, bool) {
    (f["state"].as_str(), f["failed"].as_u64(), f["reason"].as_str(), f.get("said").is_some())
}

/// The line of stderr that holds `want`; empty with none.
fn line_of<'a>(err: &'a str, want: &str) -> &'a str {
    err.lines().find(|line| line.contains(want)).unwrap_or("")
}

/// A row of the test below: its tag, the server's extra setting, the target's
/// port, the line's lead, `-W`'s state, `-L`'s state and the reason.
type Row =
    (&'static str, &'static str, u16, &'static str, Option<&'static str>, Option<&'static str>, Option<&'static str>);

/// `-W` and `-L` to one target follow one rule and say one line (T-1115),
/// against OpenSSH's sshd: a target that is down fails one connection and
/// leaves the word (`-W`'s `bound`, `-L`'s `up`), with no reason; the
/// policy's refusal is `refused`, with the code's words alone. sshd's text
/// "open failed" says nothing more: no `said`, and no "open failed" in the
/// line. Before, `-W` to a down target was `refused (connect failed)`, and
/// its line read "open failed: administratively prohibited: open failed".
#[test]
fn w_and_l_say_a_down_target_and_a_policy_s_refusal_alike() {
    let dir = scratch("alike");
    let down = free_port();
    let echo = live_harness::echo_server();
    let (connect, policy) = ("the server could not connect to", "the server's policy refuses a connection to");
    let prohibited = Some("administratively prohibited");
    #[rustfmt::skip]
    let rows: [Row; 2] = [
        // A server that forwards, to a port where nothing listens.
        ("down", "", down, connect, Some("bound"), Some("up"), None),
        ("policy", "AllowTcpForwarding no\n", echo, policy, Some("refused"), Some("refused"), prohibited),
    ];
    for (tag, more, port, lead, w_state, l_state, reason) in rows {
        let own = dir.join(tag);
        std::fs::create_dir_all(&own).unwrap();
        let Some((key, sshd)) = server(&own, more) else { return };
        let target = format!("127.0.0.1:{port}");
        let words = if reason.is_some() { "administratively prohibited" } else { "connect failed" };
        let want = format!("{lead} {target}: {words}");

        // -W: its one channel; the run fails as `forward`, with 255.
        let result = dir.join(format!("{tag}-w.json"));
        let path = result.to_str().unwrap();
        let flags = ["-W", target.as_str(), "--result-file", path];
        let (r, err) = finished(podssh(&dir, &key, sshd.port, &flags), &result, Some(255));
        assert_eq!(r["failure"].as_str(), Some("forward"), "{tag}: {r}");
        assert_eq!(word_of(&r["forwards"][0]), (w_state, Some(1), reason, false), "{tag}: {r}");
        let line = line_of(&err, &want);
        assert!(!line.is_empty() && !line.contains("open failed"), "{tag}: {err}");

        // -L: the same line after its name; the listener serves on.
        let local = free_port();
        let spec = format!("{local}:{target}");
        let result = dir.join(format!("{tag}-l.json"));
        let path = result.to_str().unwrap();
        let flags = ["--persist", "-N", "-L", spec.as_str(), "--result-file", path];
        let mut run = Running::start(podssh(&dir, &key, sshd.port, &flags));
        let at = run.line_with(&format!("{spec}: up"), 0);
        // The server's answer closes the client's connection.
        assert!(!echoes(local, b"one connection", Duration::from_secs(10)), "{tag}: {}", run.err());
        run.line_with(&format!("-L {spec}: {want}"), at);
        assert_eq!(ctrl_c(&mut run), Some(130), "{tag}: {}", run.err());
        let err = run.err();
        let r = result_of(&result, &err);
        assert_eq!(word_of(&r["forwards"][0]), (l_state, Some(1), reason, false), "{tag}: {r}");
        let line = line_of(&err, &format!("-L {spec}: {want}"));
        assert!(!line.contains("open failed"), "{tag}: {err}");
        if reason.is_some() {
            // The policy's line ends at the code's words: sshd's filler is out.
            assert!(line.ends_with(&want), "{tag}: {line}");
        }
    }
}

/// A run of `cmd` to its end, within [`LIMIT`], with the exit code `code`:
/// the object of its result file, and its stderr.
fn finished(cmd: Command, result: &Path, code: Option<i32>) -> (serde_json::Value, String) {
    let _ = std::fs::remove_file(result);
    let mut run = Running::start(cmd);
    let deadline = Instant::now() + LIMIT;
    let status = loop {
        if let Some(status) = run.child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "podssh still ran after {LIMIT:?}: {}", run.err());
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(status.code(), code, "{}", run.err());
    let text = std::fs::read_to_string(result).unwrap_or_else(|e| panic!("no result file ({e}): {}", run.err()));
    // The reader of stderr ends at its EOF, a moment after the exit.
    let deadline = Instant::now() + Duration::from_secs(2);
    while !run.err().ends_with('\n') && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    (serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}")), run.err())
}

/// SIGINT to `run`, as a terminal sends it at Ctrl-C; then its exit code
/// within [`LIMIT`].
fn ctrl_c(run: &mut Running) -> Option<i32> {
    // SAFETY: kill sends a signal to podssh's process and does nothing else.
    let sent = unsafe { libc::kill(run.child.id() as libc::pid_t, libc::SIGINT) };
    assert_eq!(sent, 0, "kill: {}", std::io::Error::last_os_error());
    let deadline = Instant::now() + LIMIT;
    loop {
        if let Some(status) = run.child.try_wait().unwrap() {
            return status.code();
        }
        assert!(Instant::now() < deadline, "podssh did not end at SIGINT: {}", run.err());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The object of the result file at `path`.
fn result_of(path: &Path, err: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("no result file ({e}): {err}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// Ctrl-C ends `--persist -N` as `interrupted`, with 130 (T-866): while the
/// forward is up, and in the wait after a loss, where a failed try came
/// before it and is no cause of the end. Before, the file said `failed`
/// and `connect`, and podssh exited 255.
#[test]
fn ctrl_c_ends_persist_n_as_interrupted_up_and_waiting() {
    let dir = scratch("int");
    let Some((key, sshd)) = server(&dir, "") else { return };
    let echo = live_harness::echo_server();
    for waiting in [false, true] {
        let gate = Gate::new(sshd.port);
        let local = free_port();
        let spec = format!("{local}:127.0.0.1:{echo}");
        let result = dir.join(format!("int-{waiting}.json"));
        let path = result.to_str().unwrap();
        let flags = ["--persist", "-N", "-L", spec.as_str(), "--result-file", path];
        let mut run = Running::start(podssh(&dir, &key, gate.port, &flags));
        let at = run.line_with(&format!("{spec}: up"), 0);
        if waiting {
            gate.cut();
            run.line_with(&format!("{spec}: waiting: "), at);
        }
        let code = ctrl_c(&mut run);
        let err = run.err();
        assert_eq!(code, Some(130), "waiting {waiting}: {err}");
        let r = result_of(&result, &err);
        let got = (&r["exit"], &r["end"], &r["failure"]);
        assert_eq!(got, (&serde_json::json!(130), &serde_json::json!("interrupted"), &serde_json::Value::Null), "{r}");
        let f = &r["forwards"][0];
        let word = if waiting { "waiting" } else { "up" };
        assert!(f["name"].as_str().is_some_and(|name| name.ends_with(&spec)), "{r}");
        assert_eq!(f["state"].as_str(), Some(word), "waiting {waiting}: {r}");
        drop(run);
        gate.open();
    }
}

/// T-1167: `-N -L` with no `--persist` keeps its listener through a cut and forwards again.
#[test]
fn n_with_l_keeps_its_listener_through_a_cut_with_no_flag() {
    let dir = scratch("default");
    let Some((key, sshd)) = server(&dir, "") else { return };
    let gate = Gate::new(sshd.port);
    let (echo, local) = (live_harness::echo_server(), free_port());
    let spec = format!("{local}:127.0.0.1:{echo}");
    let mut run = Running::start(podssh(&dir, &key, gate.port, &["-N", "-L", spec.as_str()]));

    let at = run.line_with(&format!("{spec}: up"), 0);
    assert!(echoes(local, b"before", Duration::from_secs(10)), "{}", run.err());
    gate.cut();
    let at = run.line_with(&format!("{spec}: waiting: "), at);
    assert!(run.child.try_wait().unwrap().is_none(), "the run ended at the cut: {}", run.err());
    gate.open();
    run.line_with(&format!("{spec}: up"), at);
    assert!(echoes(local, b"after", Duration::from_secs(10)), "{}", run.err());
}

/// T-1167: `--no-persist` gives the run that ends with its link; a first failed dial is final too.
#[test]
fn no_persist_ends_the_run_at_the_cut() {
    let dir = scratch("nopersist");
    let Some((key, sshd)) = server(&dir, "") else { return };
    let gate = Gate::new(sshd.port);
    let (echo, local) = (live_harness::echo_server(), free_port());
    let spec = format!("{local}:127.0.0.1:{echo}");
    let mut run = Running::start(podssh(&dir, &key, gate.port, &["--no-persist", "-N", "-L", spec.as_str()]));
    // No state lines without a kept run: the listener's answer says that the link is up.
    let deadline = Instant::now() + LIMIT;
    while !echoes(local, b"first", Duration::from_secs(2)) {
        assert!(Instant::now() < deadline, "no link: {}", run.err());
        std::thread::sleep(Duration::from_millis(200));
    }
    gate.cut();
    let deadline = Instant::now() + LIMIT;
    while run.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "--no-persist kept the run: {}", run.err());
        std::thread::sleep(Duration::from_millis(50));
    }
}
