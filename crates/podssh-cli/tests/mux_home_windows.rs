//! A home of `podssh mux` on Windows with real processes, whose machines are
//! away, as a host of CI has no server for them: named pipes, `LockFileEx`, a pipe that two processes serve in a
//! take-over, the entry of the sign-in, and a job that ends as a whole. The
//! same life is tested in full on Linux (`mux_home.rs`, `mux_takeover.rs`).
#![cfg(windows)]

mod win_job;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use podssh_cli::mux::home::place::{Home, Who};
use serde_json::Value;

const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ";
const SOON: Duration = Duration::from_secs(60);

struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Lab {
        let dir = std::env::temp_dir().join(format!("pmh {name} {:08x}", rand::random::<u32>()));
        Lab(dir)
    }

    fn home(&self) -> Home {
        Home::open(&self.0, true).unwrap()
    }

    fn command(&self, words: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args(["mux", "--json", "--home"])
            .arg(&self.0)
            .args(words)
            .env_remove("PODSSH_LISTEN");
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd
    }

    fn ask(&self, words: &[&str]) -> (i32, Value) {
        let out = self.command(words).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("{words:?}: {e}: {text:?} {}", String::from_utf8_lossy(&out.stderr)));
        (out.status.code().unwrap_or(-1), value)
    }

    fn good(&self, words: &[&str]) -> Value {
        let (code, value) = self.ask(words);
        assert_eq!((code, &value["ok"]), (0, &true.into()), "{words:?}: {value}\n{}", self.log());
        value
    }

    /// Once the process of the machines answers for each.
    fn all_served(&self) -> Value {
        let until = Instant::now() + SOON;
        loop {
            let (_, state) = self.ask(&["status"]);
            let served = |m: &Value| m["reason_code"] != "not_running" && m["state"] != "no_answer";
            if state["machines"].as_array().unwrap().iter().all(served) {
                return state;
            }
            assert!(Instant::now() < until, "{state}\n{}", self.log());
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.0.join("mux.log")).unwrap_or_default()
    }

    fn pid(&self) -> u64 {
        self.home().read_record(Who::All).unwrap()["pid"].as_u64().unwrap()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = self.command(&["stop", "--all"]).output();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Names that differ in the case are one; a process that is ended is started
/// again; `restart` changes each process; nothing runs after `stop`.
#[test]
fn a_home_lives_and_is_taken_over() {
    let lab = Lab::new("life");
    lab.good(&["add", "Box One", "--host-key", KEY, "--", "--direct", "-F", "none", "-p", "9", "u@127.0.0.1"]);
    lab.good(&["add", "two", "--host-key", KEY, "--", "--direct", "-F", "none", "-p", "9", "u@127.0.0.1"]);
    assert_eq!(lab.ask(&["add", "BOX ONE", "--host-key", KEY, "u@other"]).0, 78);
    lab.good(&["start", "--all"]);
    lab.all_served();
    let one = lab.pid();
    let ended = Command::new("taskkill").args(["/F", "/PID", &one.to_string()]).output().unwrap();
    assert!(ended.status.success(), "{}", String::from_utf8_lossy(&ended.stdout));
    let until = Instant::now() + SOON;
    while lab.pid() == one {
        assert!(Instant::now() < until, "{}", lab.log());
        std::thread::sleep(Duration::from_millis(100));
    }
    lab.all_served();
    lab.good(&["tunnel", "add", "two", "-R", "8022:localhost:22"]);
    for _ in 0..5 {
        let old = lab.pid();
        lab.good(&["restart"]);
        assert_ne!(lab.pid(), old);
        lab.all_served();
    }
    assert_eq!(lab.good(&["tunnel", "list"])["tunnels"].as_array().unwrap().len(), 1);
    assert_eq!(lab.good(&["stop", "--all"])["was_running"], true);
    assert_eq!(lab.ask(&["status"]).0, 69);
}

/// The guard and the machines go on when the job of the caller ends as a
/// whole, where the job lets a process leave and where it does not.
#[test]
fn a_home_outlives_the_job_of_its_starter() {
    for breakaway in [true, false] {
        let lab = Lab::new(if breakaway { "leaves" } else { "held" });
        lab.good(&["add", "one", "--host-key", KEY, "--", "--direct", "-F", "none", "-p", "9", "u@127.0.0.1"]);
        let job = win_job::Job::new(breakaway);
        // In a file of its own: each `cmd` reads its quotes.
        let script = std::env::temp_dir().join(format!("pmh-{:08x}.cmd", rand::random::<u32>()));
        let start = [env!("CARGO_BIN_EXE_podssh"), &lab.0.display().to_string()];
        std::fs::write(&script, format!("@\"{}\" mux start --all --home \"{}\"\r\n", start[0], start[1])).unwrap();
        let line = format!("call {}", script.display());
        let mut shell = Command::new("cmd");
        shell.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = job.run(shell, &line);
        let ended = child.wait().unwrap();
        let _ = std::fs::remove_file(&script);
        assert!(ended.success(), "breakaway {breakaway}: {ended} {}", lab.log());
        lab.all_served();
        let pid = lab.pid();
        // Wine has no WMI: there the home ends with the job, and says so.
        if !breakaway && std::env::var_os("PODSSH_TEST_NO_WMI").is_some() {
            assert!(lab.log().contains("the guard ends with that job"), "{}", lab.log());
            continue;
        }
        drop(job);
        std::thread::sleep(Duration::from_secs(1));
        lab.all_served();
        assert_eq!(lab.pid(), pid, "breakaway {breakaway}: {}", lab.log());
    }
}

/// On, shown, off; the entry of another home stays.
#[test]
fn the_entry_of_the_sign_in_is_of_one_home() {
    let (one, two) = (Lab::new("a"), Lab::new("b"));
    for lab in [&one, &two] {
        lab.home();
        assert_eq!(lab.good(&["autostart", "status"])["on"], false);
    }
    // A target directory can be deeper than the 260 characters allow.
    if one.ask(&["autostart", "on"]).0 == 78 {
        return;
    }
    two.good(&["autostart", "on"]);
    let entry = one.good(&["autostart", "status"])["entry"].as_str().unwrap().to_string();
    assert!(entry.contains("conhost.exe --headless") && entry.contains("start --all --home"), "{entry}");
    one.good(&["autostart", "off"]);
    assert_eq!(one.good(&["autostart"])["on"], false);
    assert_eq!(two.good(&["autostart"])["on"], true);
    two.good(&["autostart", "off"]);
}
