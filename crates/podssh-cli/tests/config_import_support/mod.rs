//! The helpers of the tests of `podssh config import`, for each of its
//! files: the binary's run, and its blocks read back.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

/// `podssh ARGS` with `stdin`: its exit code, stdout and stderr.
pub fn podssh(args: &[&str], stdin: &str) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(args)
        .env("PODSSH_SSH_CONFIG", "none")
        .env("PODSSH_OFFLINE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("podssh runs");
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into(), String::from_utf8_lossy(&out.stderr).into())
}

/// Each block of `text`: its name, and its keywords lowercased with their
/// values.
pub fn blocks(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut all: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (keyword, value) = line.split_once(' ').unwrap_or((line, ""));
        let value = value.trim().trim_matches('"').to_string();
        if keyword == "Host" {
            all.insert(value.clone(), BTreeMap::new());
            current = Some(value);
        } else {
            let name = current.as_ref().unwrap_or_else(|| panic!("a line before any Host: {line}"));
            all.get_mut(name).unwrap().insert(keyword.to_ascii_lowercase(), value);
        }
    }
    all
}

/// A scratch directory for the copies with made-up values, removed when the
/// test ends, also when it fails: the gate fails a run that leaves one.
pub struct Scratch(pub std::path::PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("podssh-config-import-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    pub fn join(&self, name: &str) -> std::path::PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
