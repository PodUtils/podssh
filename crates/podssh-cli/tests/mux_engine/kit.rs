//! A mux of a home against OpenSSH's sshd on the loopback, as processes: a
//! scratch directory with a home, a key and the server's files, and the runs
//! of `podssh mux` in it, each with a time limit.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use crate::live_harness::sshd::{self, Sshd};

pub const LIMIT: Duration = Duration::from_secs(60);

pub struct Kit {
    pub dir: PathBuf,
    /// Runs until the kit goes, or a test stops it.
    sshd: Option<Sshd>,
    /// A port in front of sshd's, where a test has one.
    pub port: u16,
    pub host: String,
    /// What goes with it beside its own directory.
    pub also: Vec<PathBuf>,
}

impl Drop for Kit {
    /// The directories go here, once nothing writes in them: a kit of a
    /// thread that the test started can outlive that thread's own cleanup.
    fn drop(&mut self) {
        let _ = self.mux(&["stop", &self.host]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        self.sshd = None;
        self.also.push(self.dir.clone());
        // A client that ends late can make a file in them once more.
        let mut gone = 0;
        for _ in 0..100 {
            self.also.iter().for_each(|dir| drop(std::fs::remove_dir_all(dir)));
            gone = if self.also.iter().any(|dir| dir.exists()) { 0 } else { gone + 1 };
            if gone == 10 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// A kit whose sshd has the lines `more`; `None`, said, where this host has
/// no sshd that runs.
pub fn kit(name: &str, more: &str) -> Option<Kit> {
    let dir = std::env::temp_dir().join(format!("podssh-me-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::cleanup::at_test_end(&dir);
    let key = dir.join("key");
    let made = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(made.success());
    let sshd = sshd::here(sshd::start_with(&dir, &key.with_extension("pub"), more))?;
    let port = sshd.port;
    Some(Kit { dir, sshd: Some(sshd), port, host: "box".into(), also: Vec::new() })
}

impl Kit {
    /// Put `delay` between this kit's runs and its sshd, each way, with no
    /// limit of the rate.
    pub fn far(mut self, delay: Duration) -> Kit {
        self.port = late(self.port, delay, None);
        self
    }

    /// [`far`](Self::far), and `rate` bytes a second each way at most.
    #[allow(dead_code)]
    pub fn far_and_slow(mut self, delay: Duration, rate: u32) -> Kit {
        self.port = late(self.port, delay, Some(rate));
        self
    }

    pub fn home(&self) -> PathBuf {
        self.dir.join("home")
    }

    /// The machine's row, as `status` gives it on the local stream.
    #[allow(dead_code)]
    pub fn row(&self) -> serde_json::Value {
        let mut stream = std::os::unix::net::UnixStream::connect(self.socket()).unwrap();
        let body = br#"{"schema":1,"op":"status"}"#;
        let mut frame = vec![1];
        frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
        frame.extend_from_slice(body);
        stream.write_all(&frame).unwrap();
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).unwrap();
        serde_json::from_slice(&reply[5..]).unwrap()
    }

    /// No new connection comes to the server; those that it has live on.
    #[allow(dead_code)]
    pub fn stop_server(&mut self) {
        self.sshd = None;
    }

    #[allow(dead_code)]
    pub fn start_server(&mut self) {
        self.sshd = Some(sshd::again(&self.dir, self.port).unwrap());
    }

    /// `podssh mux WORDS` in this kit's home, with no terminal.
    pub fn mux(&self, words: &[&str]) -> Command {
        let binary = std::env::var_os("PODSSH_TEST_BINARY").unwrap_or_else(|| env!("CARGO_BIN_EXE_podssh").into());
        let mut cmd = Command::new(binary);
        cmd.arg("mux")
            .args(words)
            .current_dir(&self.dir)
            .env("HOME", &self.dir)
            .env("PODSSH_CACHE_DIR", self.dir.join("cache"))
            .env("PODSSH_MUX_HOME", self.home())
            .env("PODSSH_SSH_CONFIG", self.dir.join("config"))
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

    /// `podssh mux WORDS` with no home: the control master of this system.
    pub fn master(&self, words: &[&str]) -> Command {
        let mut cmd = self.mux(words);
        cmd.env_remove("PODSSH_MUX_HOME");
        cmd
    }

    pub fn start(&self, more: &[&str]) -> Output {
        let words = self.start_words(more);
        ran(self.mux(&words.iter().map(String::as_str).collect::<Vec<_>>()), b"")
    }

    /// The words of a `start`, with the host's block in a file of the kit.
    pub fn start_words(&self, more: &[&str]) -> Vec<String> {
        let user = crate::live_harness::this_user();
        let config = format!(
            "Host {}\n HostName 127.0.0.1\n Port {}\n User {user}\n IdentityFile {}\n IdentitiesOnly yes\n \
             BatchMode yes\n StrictHostKeyChecking accept-new\n UserKnownHostsFile {}\n",
            self.host,
            self.port,
            self.dir.join("key").display(),
            self.dir.join("known_hosts").display()
        );
        std::fs::write(self.dir.join("config"), config).unwrap();
        let config = self.dir.join("config").display().to_string();
        let words = ["start", "--direct", "-F", config.as_str()];
        words.iter().chain(more).map(|w| w.to_string()).chain([self.host.clone()]).collect()
    }

    /// [`start`](Self::start), which must work.
    pub fn started(&self, more: &[&str]) {
        let out = self.start(more);
        assert_eq!(out.status.code(), Some(0), "start: {}", text(&out.stderr));
    }

    pub fn exec(&self, words: &[&str], input: &[u8]) -> Output {
        let mut all = vec!["exec"];
        all.extend_from_slice(words);
        ran(self.mux(&all), input)
    }

    /// The pid that `check` gives.
    pub fn pid(&self) -> i32 {
        let out = ran(self.mux(&["check", &self.host]), b"");
        assert_eq!(out.status.code(), Some(0), "check: {}", text(&out.stderr));
        text(&out.stdout).split('\t').nth(1).unwrap().parse().unwrap()
    }

    pub fn socket(&self) -> PathBuf {
        std::fs::canonicalize(self.home()).unwrap().join("run").join(format!("{}.sock", self.host))
    }
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `cmd` with `input` on its stdin, ended within [`LIMIT`]; its output.
pub fn ran(mut cmd: Command, input: &[u8]) -> Output {
    let what = format!("{cmd:?}");
    if !input.is_empty() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn().unwrap();
    let writer = child.stdin.take().map(|mut stdin| {
        let input = input.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        })
    });
    let out = waited(child, &what);
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    out
}

/// The output of `child`, read while it runs.
pub fn waited(mut child: Child, what: &str) -> Output {
    let (stdout, stderr) = (reader(child.stdout.take()), reader(child.stderr.take()));
    let deadline = Instant::now() + LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("{what} did not end within {LIMIT:?}; stderr: {}", text(&stderr.join().unwrap()));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

fn reader(from: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut got = Vec::new();
        if let Some(mut from) = from {
            let _ = from.read_to_end(&mut got);
        }
        got
    })
}

/// Within [`LIMIT`], `done` holds.
pub fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + LIMIT;
    while !done() {
        assert!(Instant::now() < deadline, "not within {LIMIT:?}: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `n` bytes with no pattern that a mistake could hide in.
#[allow(dead_code)]
pub fn noise(n: usize) -> Vec<u8> {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut out = Vec::with_capacity(n + 8);
    while out.len() < n {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(n);
    out
}

/// The JSON object at `path`.
pub fn object(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// A command that writes for ever, and leaves its pid in `file`.
pub fn endless(file: &Path) -> String {
    format!("echo $$ >{}; exec yes", file.display())
}

/// The process that [`endless`] became.
pub fn endless_pid(file: &Path) -> i32 {
    until("the command runs", || std::fs::read_to_string(file).is_ok_and(|text| text.ends_with('\n')));
    std::fs::read_to_string(file).unwrap().trim().parse().unwrap()
}

/// A zombie has exited even if its parent has not yet collected it.
#[cfg(target_os = "linux")]
fn zombie(pid: i32) -> std::io::Result<bool> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
    Ok(pod_core::proc_stat::after_name(&stat).is_some_and(|fields| fields.first() == Some(&"Z")))
}

/// Whether a process can still run.
pub fn lives(pid: i32) -> bool {
    #[cfg(target_os = "linux")]
    if pid > 0 && zombie(pid).unwrap_or(false) {
        return false;
    }
    // SAFETY: signal zero queries the pid or process group.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Within `limit`, the process `pid` is gone.
pub fn gone_within(pid: i32, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while lives(pid) {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Commands that write nothing, each with the most that it may take to end
/// once its client was killed. Each leaves its pid, the number of its process
/// group, in the file.
pub fn silent(file: &Path) -> [(String, Duration); 5] {
    // Wide bars, for a machine with much to do: each sleeps for 777 s.
    let (mark, f) = (Duration::from_secs(5), file.display());
    let slow = Duration::from_secs(8);
    [
        (format!("echo $$ >{f}; exec sleep 777"), mark),
        (format!("echo $$ >{f}; sleep 777 | cat"), mark),
        (format!("echo $$ >{f}; sleep 777 & wait"), mark),
        // One that heeds no HUP hears TERM, a second later.
        (format!("trap '' HUP; echo $$ >{f}; exec sleep 777"), slow),
        (format!("trap '' HUP; echo $$ >{f}; sleep 777 | cat"), slow),
    ]
}

/// Commands that no signal may reach: one whose stdin ends while it runs, and
/// one that ended and left a process behind. Each makes `file` if one does,
/// and the second makes `after` 2 s later.
pub fn unharmed(file: &Path, after: &Path) -> [String; 2] {
    let (f, a) = (file.display(), after.display());
    [
        format!("trap 'touch {f}' HUP TERM; cat >/dev/null; sleep 1.5; echo done"),
        format!("(trap 'touch {f}' HUP TERM; sleep 2; touch {a}) >/dev/null 2>&1 </dev/null & echo done"),
    ]
}

/// Within `limit`, no process of the group `group` is left.
pub fn group_gone_within(group: i32, limit: Duration) -> bool {
    if gone_within(-group, limit) {
        return true;
    }
    // Signal zero includes a grandchild that exited but whose new parent
    // has not reaped it. It cannot run or keep the SSH session open.
    #[cfg(target_os = "linux")]
    if let Ok(processes) = std::fs::read_dir("/proc") {
        let mut exited = false;
        for process in processes.flatten() {
            let Some(pid) = process.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
            // SAFETY: getpgid reads the group, without sending a signal.
            if unsafe { libc::getpgid(pid) } != group {
                continue;
            }
            match zombie(pid) {
                Ok(true) => exited = true,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                _ => return false,
            }
        }
        // A group that vanished during the scan is over too.
        return exited || gone_within(-group, Duration::ZERO);
    }
    false
}

/// How many bytes the process `pid` read in the last second.
#[cfg(target_os = "linux")]
pub fn read_in_a_second(pid: i32) -> u64 {
    let read = || {
        let io = std::fs::read_to_string(format!("/proc/{pid}/io")).unwrap();
        io.lines().find_map(|l| l.strip_prefix("rchar: ")).unwrap().parse::<u64>().unwrap()
    };
    let before = read();
    std::thread::sleep(Duration::from_secs(1));
    read() - before
}
#[cfg(not(target_os = "linux"))]
pub fn read_in_a_second(_: i32) -> u64 {
    0
}

/// A port whose connections go to `port`, each byte `delay` late each way, and
/// `rate` bytes a second.
fn late(port: u16, delay: Duration, rate: Option<u32>) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for near in listener.incoming().flatten() {
            let Ok(far) = std::net::TcpStream::connect(("127.0.0.1", port)) else { continue };
            for stream in [&near, &far] {
                stream.set_nodelay(true).unwrap();
            }
            one_way(near.try_clone().unwrap(), far.try_clone().unwrap(), delay, rate);
            one_way(far, near, delay, rate);
        }
    });
    at
}

fn one_way(mut from: std::net::TcpStream, mut to: std::net::TcpStream, delay: Duration, rate: Option<u32>) {
    let (queue, queued) = std::sync::mpsc::channel::<(Instant, Vec<u8>)>();
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 64 * 1024];
        // When the last byte before left the narrowest place of the path.
        let mut left = Instant::now();
        while let Ok(n @ 1..) = from.read(&mut buf) {
            left = left.max(Instant::now());
            left += rate.map_or(Duration::ZERO, |rate| Duration::from_secs_f64(n as f64 / f64::from(rate)));
            if queue.send((left + delay, buf[..n].to_vec())).is_err() {
                return;
            }
        }
    });
    std::thread::spawn(move || {
        for (at, bytes) in queued {
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            if to.write_all(&bytes).is_err() {
                return;
            }
        }
        let _ = to.shutdown(std::net::Shutdown::Write);
    });
}
