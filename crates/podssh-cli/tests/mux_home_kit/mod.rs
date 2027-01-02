//! A home of the test with real processes, its machines on a stock sshd of
//! this user, and what a test sees of them.
#![allow(dead_code)]

#[path = "../live_harness/sshd.rs"]
pub mod sshd;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use podssh_cli::mux::frame::{self, Kind};
use podssh_cli::mux::home::place::{Home, Who};
use podssh_cli::mux::home::{client, wire};
use serde_json::Value;

pub const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ";
/// The program of this build, or another one that is measured with the tests
/// (`PODSSH_TEST_BINARY`, such as a release build).
pub fn program() -> String {
    std::env::var("PODSSH_TEST_BINARY").unwrap_or_else(|_| env!("CARGO_BIN_EXE_podssh").to_string())
}

pub struct Lab {
    pub home: Home,
    pub dir: PathBuf,
    pub crash: PathBuf,
    pub panic: PathBuf,
    pub env: Vec<(String, String)>,
    sshd: Option<sshd::Sshd>,
}

/// How one command of a machine went.
#[derive(Debug, PartialEq, Eq)]
pub struct Ran {
    pub code: i32,
    pub out: String,
}

/// Run `command` on the machine `name` as the client of `mux exec` does: once
/// more where the process ended before the command was sent, and never after
/// it, so that an end with no status is an error.
pub async fn exec(home: &Home, name: &str, command: &str) -> Result<Ran, String> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let mut sent = false;
        match try_exec(home, name, command, &mut sent).await {
            Err(_) if !sent && Instant::now() < until => tokio::time::sleep(Duration::from_millis(20)).await,
            done => return done,
        }
    }
}

async fn try_exec(home: &Home, name: &str, command: &str, sent: &mut bool) -> Result<Ran, String> {
    let mut talk = client::reach(home, name, Duration::from_secs(30)).await.map_err(|fail| {
        *sent = true;
        fail.text
    })?;
    let said = |e: std::io::Error| e.to_string();
    let request = wire::request("exec", serde_json::json!({"command": command, "told": true}));
    talk.send(Kind::Request, &request).await.map_err(said)?;
    // The command can be over by now: what was said of it is read below.
    let _ = frame::write(&mut talk.stream, Kind::StdinEof, &[]).await;
    let mut out = Vec::new();
    loop {
        match talk.frames.next(&mut talk.stream).await.map_err(said)?.ok_or("the stream was cut")? {
            (Kind::Stdout, data) => out.extend(data),
            (Kind::Exit, data) => {
                let ended = frame::Ended::parse(&data).ok_or("no status")?;
                let out = String::from_utf8_lossy(&out).trim_end().to_string();
                return ended.why.map_or(Ok(Ran { code: ended.code, out }), |why| Err(why.text));
            }
            (Kind::Sent, _) => *sent = true,
            (Kind::Reply, data) => {
                // A refusal is an answer: nobody asks again.
                *sent = true;
                frame::parse_reply(&data).map_err(|(code, why)| format!("{code}: {why}"))?;
            }
            _ => {}
        }
    }
}

pub fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

pub fn wait<T>(what: &str, limit: Duration, mut look: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + limit;
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < until, "not within {limit:?}: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl Lab {
    /// A home with `count` machines, `m1` and so on, not started; `None`,
    /// said, where a machine needs an sshd and this host has none.
    pub fn new(count: usize) -> Option<Lab> {
        Self::with_server(count, "")
    }

    /// Extra lines for this test's sshd, such as a subsystem.
    pub fn with_server(count: usize, extra: &str) -> Option<Lab> {
        // The client of this process starts the program, not the test.
        // SAFETY: each test sets the one same value.
        unsafe { std::env::set_var("PODSSH_MUX_TEST_PROGRAM", program()) };
        let dir = std::env::temp_dir().join(format!("pmh-{:08x}", rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let (crash, panic) = (dir.join("crash"), dir.join("panic"));
        let mut lab =
            Lab { home: Home::open(&dir.join("home"), true).unwrap(), crash, panic, env: Vec::new(), sshd: None, dir };
        if count > 0 {
            let mut keygen = Command::new(program());
            keygen.args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"]).arg(lab.dir.join("id"));
            assert!(keygen.status().unwrap().success());
            // Tests of commands that write in HOME need a private remote home.
            let extra = extra.replace("{test_dir}", &lab.dir.to_string_lossy());
            let more = format!("MaxStartups 200\nLogLevel ERROR\n{extra}");
            lab.sshd = Some(sshd::here(sshd::start_with(&lab.dir, &lab.dir.join("id.pub"), &more))?);
        }
        for n in 1..=count {
            lab.add(&format!("m{n}"), &[]);
        }
        Some(lab)
    }

    /// Keep the machine `name` on the test's sshd.
    pub fn add(&self, name: &str, flags: &[&str]) {
        let words = self.words(self.sshd.as_ref().unwrap().port);
        self.put(&[&["add", name, "--host-key", &self.key(&self.dir)][..], flags].concat(), &words);
    }

    /// The line of the host key of the sshd in `dir`.
    pub fn key(&self, dir: &Path) -> String {
        let key = std::fs::read_to_string(dir.join("sshd_host_key.pub")).unwrap();
        key.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
    }

    /// The words of `podssh ssh` for the sshd on `port`.
    pub fn words(&self, port: u16) -> Vec<String> {
        let id = self.dir.join("id").display().to_string();
        let user = Command::new("id").arg("-un").output().unwrap();
        let host = format!("{}@127.0.0.1", String::from_utf8_lossy(&user.stdout).trim());
        ["--direct", "-F", "none", "-i", &id, "-p", &port.to_string(), &host].map(String::from).to_vec()
    }

    /// `add` or `change`, then the words of a way.
    pub fn put(&self, command: &[&str], words: &[String]) -> Value {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        self.good(&[command, &["--"], &words].concat())
    }

    /// The words of a way whose program is the script `text`.
    pub fn program_way(&self, name: &str, text: &str) -> Vec<String> {
        let path = self.dir.join(name);
        std::fs::write(&path, text).unwrap();
        let user = self.words(1).pop().unwrap().split('@').next().unwrap().to_string();
        let id = self.dir.join("id").display().to_string();
        let way = format!("ProxyCommand=exec:sh {}", path.display());
        ["-F", "none", "-i", &id, "-o", &way, &format!("{user}@machine.example")].map(String::from).to_vec()
    }

    /// A loopback port for this test's remote forward.
    pub fn forward_port(&self) -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    pub fn port(&self) -> u16 {
        self.sshd.as_ref().unwrap().port
    }

    /// `mux WORDS` as a user types it, with `input`.
    pub fn typed(&self, words: &[&str], input: &[u8]) -> Output {
        use std::io::Write;
        let json = self.command(words);
        let mut cmd = Command::new(program());
        cmd.args(json.get_args().filter(|word| *word != "--json"));
        cmd.envs(json.get_envs().filter_map(|(k, v)| Some((k, v?))));
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(input);
        child.wait_with_output().unwrap()
    }

    /// The sessions of the test's sshd that serve a login.
    pub fn logins(&self) -> Vec<i32> {
        children(self.server())
    }

    /// The number of the test's sshd itself.
    pub fn server(&self) -> i32 {
        self.sshd.as_ref().unwrap().pid()
    }

    pub fn command(&self, words: &[&str]) -> Command {
        let mut cmd = Command::new(program());
        cmd.arg("mux").args(["--json", "--home"]).arg(&self.home.dir).args(words);
        cmd.env("PODSSH_MUX_TEST_CRASH", &self.crash).env("PODSSH_MUX_TEST_PANIC", &self.panic).env("HOME", &self.dir);
        cmd.env_remove("PODSSH_LISTEN").env_remove("PODSSH_MUX_TEST_PROGRAM");
        cmd.envs(self.env.iter().map(|(k, v)| (k, v)));
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd
    }

    pub fn run(&self, words: &[&str]) -> Output {
        self.command(words).output().unwrap()
    }

    /// The document and the exit code of `mux WORDS --json`.
    pub fn ask(&self, words: &[&str]) -> (i32, Value) {
        read(&self.run(words))
    }

    pub fn good(&self, words: &[&str]) -> Value {
        let (code, value) = self.ask(words);
        assert_eq!((code, &value["ok"]), (0, &true.into()), "{words:?}: {value}\n{}", self.log());
        value
    }

    pub fn start(&self) {
        self.good(&["start", "--all"]);
        self.all_up();
    }

    pub fn all_up(&self) -> Value {
        wait("each machine is up", Duration::from_secs(30), || {
            let (_, state) = self.ask(&["status"]);
            let machines = state["machines"].as_array()?;
            machines.iter().all(|m| m["state"] == "up").then_some(state.clone())
        })
    }

    pub fn machine(&self, name: &str) -> Value {
        let (_, state) = self.ask(&["status", name]);
        state["machines"][0].clone()
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.home.file("mux.log")).unwrap_or_default()
    }

    /// The number of the process that has the name, once one has it.
    pub fn pid(&self, who: Who) -> i32 {
        wait("a process has the name", Duration::from_secs(20), || {
            let pid = self.home.read_record(who)?["pid"].as_i64()?;
            self.home.held(who).then_some(i32::try_from(pid).ok()?)
        })
    }

    pub fn kill(&self, pid: i32) {
        signal(pid, libc::SIGKILL);
    }

    /// Each process of this home that lives, by its working directory.
    pub fn processes(&self) -> Vec<i32> {
        let entries = std::fs::read_dir("/proc").unwrap().flatten();
        let pids = entries.filter_map(|e| e.file_name().to_str()?.parse().ok());
        pids.filter(|pid| std::fs::read_link(format!("/proc/{pid}/cwd")).is_ok_and(|cwd| cwd == self.home.dir))
            .collect()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("--- the log of the home\n{}", self.log());
        }
        for pid in self.processes() {
            signal(pid, libc::SIGCONT);
        }
        let _ = self.run(&["stop", "--all"]);
        for pid in self.processes() {
            self.kill(pid);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn read(out: &Output) -> (i32, Value) {
    let text = String::from_utf8_lossy(&out.stdout);
    let value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("no document ({e}): {text:?} {}", String::from_utf8_lossy(&out.stderr)));
    (out.status.code().unwrap_or(-1), value)
}

pub fn signal(pid: i32, signal: i32) {
    // SAFETY: a signal to a process of the test's own home.
    unsafe { libc::kill(pid, signal) };
}

fn stats() -> impl Iterator<Item = String> {
    let all = std::fs::read_dir("/proc").unwrap().flatten();
    all.filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
}

pub fn children(parent: i32) -> Vec<i32> {
    let of = |stat: String| {
        let (pid, rest) = (stat.split(' ').next()?.parse().ok()?, stat.rsplit_once(") ")?.1);
        (rest.split(' ').nth(1)?.parse() == Ok(parent)).then_some(pid)
    };
    stats().filter_map(of).collect()
}

/// The zombies whose parent is `parent`.
pub fn zombies(parent: i32) -> usize {
    let of = |s: &String| s.rsplit_once(") ").is_some_and(|(_, r)| r.starts_with(&format!("Z {parent} ")));
    stats().filter(of).count()
}

pub fn alive(pid: i32) -> bool {
    let stat = std::fs::read_to_string(Path::new("/proc").join(pid.to_string()).join("stat")).unwrap_or_default();
    stat.rsplit_once(") ").is_some_and(|(_, rest)| !rest.starts_with('Z'))
}
