//! What the tests of the ends of a home share: commands that a test lets go,
//! and the outcome of a command as a program reads it.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use serde_json::Value;

use crate::mux_home_kit::{program, wait, Lab};

pub const SOON: Duration = Duration::from_secs(20);

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A command that runs until the test lets it go.
pub struct Held {
    fifo: std::fs::File,
    path: PathBuf,
    /// A line for each time that it began.
    runs: PathBuf,
}

impl Held {
    pub fn new(lab: &Lab, name: &str) -> Held {
        let (path, runs) = (lab.dir.join(format!("{name}.fifo")), lab.dir.join(format!("{name}.runs")));
        assert!(Command::new("mkfifo").arg(&path).status().unwrap().success());
        // Open at both ends, so that no open of it waits.
        let fifo = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
        Held { fifo, path, runs }
    }

    /// The command, which ends with `code`.
    pub fn command(&self, code: i32) -> String {
        format!("echo run >> '{}'; read line < '{}'; exit {code}", self.runs.display(), self.path.display())
    }

    pub fn runs(&self) -> usize {
        lines(&self.runs)
    }

    pub fn has_begun(&self, times: usize) {
        wait("the command began", SOON, || (self.runs() == times).then_some(()));
    }

    pub fn let_go(&mut self) {
        self.fifo.write_all(b"go\n").unwrap();
    }
}

pub fn lines(path: &Path) -> usize {
    std::fs::read_to_string(path).unwrap_or_default().lines().count()
}

/// `mux exec WORDS` with the object of `--result`, and its exit code.
pub fn exec(lab: &Lab, words: &[&str]) -> (i32, Value) {
    let result = lab.dir.join(format!("result-{:08x}", rand::random::<u32>()));
    let out = lab.typed(&[&["exec", "--result", result.to_str().unwrap()], words].concat(), b"");
    let value = std::fs::read(&result).unwrap_or_else(|e| panic!("no result ({e}): {}", text(&out.stderr)));
    (out.status.code().unwrap(), serde_json::from_slice(&value).unwrap())
}

/// The code, `sent` and the reason of a command that podssh did not run.
pub fn why((code, result): &(i32, Value)) -> (i32, bool, &str) {
    (*code, result["sent"] == true, result["reason_code"].as_str().unwrap_or("none"))
}

/// A process that lives until the test drops its stdin.
pub struct Owner(Child);

impl Owner {
    pub fn new() -> Owner {
        Owner(Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap())
    }

    pub fn pid(&self) -> String {
        self.0.id().to_string()
    }

    /// It ends, and stays a zombie until this drops.
    pub fn ends(&mut self) {
        drop(self.0.stdin.take());
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.ends();
        let _ = self.0.wait();
    }
}

/// Let the machine `name` go through a dial program of its own; the file that
/// gets the number of each.
pub fn by_program(lab: &Lab, name: &str) -> PathBuf {
    let pids = lab.dir.join(format!("{name}.dials"));
    let way = format!(
        "echo $$ >> '{}'; exec '{}' pipe stdio tcp:{}:{}",
        pids.display(),
        program(),
        std::net::Ipv4Addr::LOCALHOST,
        lab.port()
    );
    lab.put(&["change", name], &lab.program_way(&format!("{name}.sh"), &way));
    pids
}

pub fn last_pid(pids: &Path) -> i32 {
    std::fs::read_to_string(pids).unwrap().lines().last().unwrap().parse().unwrap()
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}
