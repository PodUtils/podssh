//! A home of the test with real processes, and what a test sees of them.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use podssh_cli::mux::home::place::{Home, Who};
use serde_json::Value;

pub const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ";
pub const PROGRAM: &str = env!("CARGO_BIN_EXE_podssh");

pub struct Lab {
    pub home: Home,
    pub dir: PathBuf,
    pub crash: PathBuf,
    pub env: Vec<(String, String)>,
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
    /// A home with `count` machines, `m1` and so on, not started.
    pub fn new(count: usize) -> Lab {
        // The client of this process starts the program, not the test.
        // SAFETY: each test sets the one same value.
        unsafe {
            std::env::set_var("PODSSH_MUX_TEST_PROGRAM", PROGRAM);
            std::env::set_var("PODSSH_MUX_TEST_STUB", "1");
        }
        let dir = std::env::temp_dir().join(format!("pmh-{:08x}", rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let crash = dir.join("crash");
        let lab = Lab { home: Home::open(&dir.join("home"), true).unwrap(), dir, crash, env: vec![("PODSSH_MUX_TEST_STUB".into(), "1".into())] };
        for n in 1..=count {
            lab.good(&["add", &format!("m{n}"), "--host-key", KEY, &format!("user@m{n}.invalid")]);
        }
        lab
    }

    pub fn command(&self, words: &[&str]) -> Command {
        let mut cmd = Command::new(PROGRAM);
        cmd.arg("mux").args(["--json", "--home"]).arg(&self.home.dir).args(words);
        cmd.env("PODSSH_MUX_TEST_CRASH", &self.crash).env("HOME", &self.dir);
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

/// The zombies whose parent is `parent`.
pub fn zombies(parent: i32) -> usize {
    let stats = std::fs::read_dir("/proc").unwrap().flatten();
    let stats = stats.filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok());
    stats.filter(|s| s.rsplit_once(") ").is_some_and(|(_, r)| r.starts_with(&format!("Z {parent} ")))).count()
}

pub fn alive(pid: i32) -> bool {
    let stat = std::fs::read_to_string(Path::new("/proc").join(pid.to_string()).join("stat")).unwrap_or_default();
    stat.rsplit_once(") ").is_some_and(|(_, rest)| !rest.starts_with('Z'))
}
