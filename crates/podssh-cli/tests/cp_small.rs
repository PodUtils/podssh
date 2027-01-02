//! `podssh cp -r` of many small files with no `--parallel` (T-1309), against
//! the test's SSH server, whose subsystem `sftp` is OpenSSH's `sftp-server`:
//! they go over the one SFTP session of the one connection, many at once, and
//! each has its name only once its digest was compared. A copy whose
//! connection is cut goes on over the next one; one that was ended goes on with
//! the same command, sends no file again that is as it left it, and leaves no
//! temporary file. A wait for the way ends after `--retry-for`, with 75.

#![cfg(unix)]

mod cleanup;
mod ssh_harness;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use ssh_harness::watch::Watch;

struct Far {
    home: PathBuf,
    _runtime: tokio::runtime::Runtime,
    port: u16,
    connections: Arc<AtomicUsize>,
    watch: Arc<Watch>,
}

struct Ran {
    code: i32,
    /// Each `done` object.
    done: Vec<serde_json::Value>,
    stderr: String,
}

impl Ran {
    /// The files that this run sent, not those of an earlier one.
    fn sent(&self) -> usize {
        self.done.iter().filter(|done| done["verified_by"] != "an earlier run").count()
    }
}

/// A server, or none where this machine has no sftp-server.
fn far(name: &str) -> Option<Far> {
    if ssh_harness::sftp::server_path().is_none() {
        eprintln!("did not run: no sftp-server here; PODSSH_TEST_SFTP_SERVER names one");
        return None;
    }
    let home = std::env::temp_dir().join(format!("podssh-cp-small-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    cleanup::at_test_end(&home);
    let key = home.join("host_key");
    let made = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .status();
    assert!(made.unwrap().success());
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let (port, connections, watch) = runtime.block_on(ssh_harness::watch::start_watched(&key));
    Some(Far { home, _runtime: runtime, port, connections, watch })
}

impl Far {
    fn cp(&self, args: &[&str]) -> Ran {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args(["cp", "--jsonl", "--timeout", "120s", "--direct", "-v", "-P", &self.port.to_string()])
            .args(["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new", "-o"])
            .arg(format!("UserKnownHostsFile={}", self.home.join("known_hosts").display()))
            .args(args)
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.env("PODSSH_SSH_CONFIG", "none").env("HOME", &self.home).env("PODSSH_CACHE_DIR", self.home.join("cache"));
        for name in ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"] {
            cmd.env_remove(name);
        }
        let out = cmd.output().unwrap();
        let events = String::from_utf8_lossy(&out.stdout).into_owned();
        let events = events.lines().filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok());
        let done = events.filter(|event| event["event"] == "done").collect();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        Ran { code: out.status.code().unwrap_or(-1), done, stderr }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.home.join(path)
    }
}

/// `count` small files under `root`, some of each kind that a name or a size
/// can be wrong with.
fn tree(root: &Path, count: usize) {
    let bytes = |seed: usize, len: usize| -> Vec<u8> { (0..len).map(|i| (i * 31 + seed * 7919) as u8).collect() };
    for i in 0..count {
        let dir = root.join(format!("d{}", i % 7)).join(format!("e{}", i % 3));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("f{i:04}")), bytes(i, 100 + 37 * i)).unwrap();
    }
    for (i, name) in ["a b", "it's", "line\nend", "back\\slash", "-rf", "ünï", "$(x)"].iter().enumerate() {
        std::fs::write(root.join(name), bytes(i, 500)).unwrap();
    }
    std::fs::write(root.join("empty"), b"").unwrap();
    std::fs::write(root.join("run.sh"), b"#!/bin/sh\n").unwrap();
    std::fs::set_permissions(root.join("run.sh"), std::fs::Permissions::from_mode(0o750)).unwrap();
    std::os::unix::fs::symlink("run.sh", root.join("link")).unwrap();
    std::fs::create_dir(root.join("nothing")).unwrap();
}

/// Each path under `root` with its mode, and its bytes or what it names.
fn listed(root: &Path) -> Vec<(String, u32, Vec<u8>)> {
    let (mut out, mut dirs) = (Vec::new(), vec![root.to_path_buf()]);
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let (path, meta) = (entry.path(), entry.metadata().unwrap());
            let rel = path.strip_prefix(root).unwrap().display().to_string();
            let held = match (meta.is_dir(), meta.is_symlink()) {
                (true, _) => Vec::new(),
                (_, true) => std::fs::read_link(&path).unwrap().display().to_string().into_bytes(),
                _ => std::fs::read(&path).unwrap(),
            };
            out.push((rel, meta.permissions().mode(), held));
            if meta.is_dir() {
                dirs.push(path);
            }
        }
    }
    out.sort();
    out
}

fn cache(far: &Far) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(far.at("cache")) else { return Vec::new() };
    let names = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned());
    names.filter(|name| name.starts_with("podssh-cp-")).collect()
}

#[test]
fn small_files_go_many_at_once_over_one_session_up_and_down() {
    let Some(far) = far("both") else { return };
    tree(&far.at("src"), 200);
    let up = far.cp(&["-r", "src", "u@127.0.0.1:there"]);
    assert_eq!(up.code, 0, "{}", up.stderr);
    assert_eq!(listed(&far.at("there")), listed(&far.at("src")));
    assert_eq!(up.done.len(), 209, "{}", up.stderr);
    assert!(up.done.iter().all(|done| done["verified_by"] == "read again"), "each was read back: {:?}", up.done[0]);
    // Two on a quick host; one that answers slowly gets up to four.
    assert!(far.watch.most.load(Ordering::SeqCst) <= 4, "{:?} sessions for 209 files", far.watch.most);
    let down = far.cp(&["-r", "u@127.0.0.1:there", "back"]);
    assert_eq!(down.code, 0, "{}", down.stderr);
    assert_eq!(listed(&far.at("back")), listed(&far.at("src")));
    assert!(far.watch.most.load(Ordering::SeqCst) <= 4, "{:?} sessions, down", far.watch.most);
    assert_eq!(far.connections.load(Ordering::SeqCst), 2, "one connection for each copy");
    assert_eq!(cache(&far), Vec::<String>::new());
    // Over what is there: each file is replaced, and a second copy is whole.
    std::fs::write(far.at("there/d0/e0/f0000"), b"older").unwrap();
    let over = far.cp(&["-r", "src/.", "u@127.0.0.1:there"]);
    assert_eq!((over.code, over.sent()), (0, 209), "{}", over.stderr);
    assert_eq!(listed(&far.at("there")), listed(&far.at("src")));
}

#[test]
fn what_is_no_plain_small_file_goes_the_other_road_and_is_said() {
    let Some(far) = far("odd") else { return };
    tree(&far.at("src"), 20);
    std::fs::write(far.at("src/middle"), vec![7u8; 900_000]).unwrap();
    // A directory has the name of one file, and one file cannot be read.
    std::fs::create_dir_all(far.at("there/empty")).unwrap();
    let ran = far.cp(&["-r", "src/.", "u@127.0.0.1:there"]);
    assert_eq!(ran.code, 73, "a directory in the place of a file: {}", ran.stderr);
    assert_eq!(ran.done.len(), 20 + 9, "each other file is there: {}", ran.stderr);
    assert_eq!(std::fs::read(far.at("there/middle")).unwrap(), vec![7u8; 900_000]);
    let parts = listed(&far.at("there")).into_iter().filter(|(name, ..)| name.ends_with(".part")).count();
    assert_eq!(parts, 0, "no temporary file stays");
}

#[test]
fn a_tree_goes_on_after_its_connection_was_cut() {
    let Some(far) = far("cut") else { return };
    tree(&far.at("src"), 300);
    let ran = far.cp(&["-r", "src", "cut-400000-u@127.0.0.1:there"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(far.connections.load(Ordering::SeqCst) >= 2, "a new connection after the cut");
    assert_eq!(ran.done.len(), 309, "{}", ran.stderr);
    // The names of the first connection's temporary files are taken again.
    assert_eq!(listed(&far.at("there")), listed(&far.at("src")), "and no temporary file");
}

#[test]
fn a_tree_that_was_ended_goes_on_with_the_same_command() {
    let Some(far) = far("again") else { return };
    tree(&far.at("src"), 300);
    let args = ["-r", "--retry-for", "1s", "src", "cut-400000-u@127.0.0.1:there"];
    far.watch.refuse.store(true, Ordering::SeqCst);
    let first = far.cp(&args);
    assert_eq!(first.code, 77, "the login was refused: {}", first.stderr);
    let sent = first.sent();
    assert!((1..300).contains(&sent), "{sent} files before the cut");
    far.watch.refuse.store(false, Ordering::SeqCst);
    // One that changed here, and one that changed there, go again.
    let of = |ran: &Ran, n: usize| -> String {
        ran.done.iter().filter(|f| f["bytes"].as_u64().unwrap() > 0).nth(n).unwrap()["source"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (here, there) = (of(&first, 0), of(&first, 1));
    // Leave both the size and the timestamp unchanged.
    for path in [far.at(&here), far.at(&there.replacen("src", "there", 1))] {
        let mut bytes = std::fs::read(&path).unwrap();
        let modified = path.metadata().unwrap().modified().unwrap();
        bytes[0] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        std::fs::File::open(path).unwrap().set_modified(modified).unwrap();
    }
    let second = far.cp(&args);
    assert_eq!(second.code, 0, "{}", second.stderr);
    assert_eq!(second.sent(), 309 - sent + 2, "only what was not there goes: {}", second.stderr);
    assert!(second.stderr.contains(&format!("{} files are there from an earlier run", sent - 2)), "{}", second.stderr);
    assert_eq!(listed(&far.at("there")), listed(&far.at("src")), "and no temporary file");
    assert_eq!(cache(&far), Vec::<String>::new(), "a copy that ended leaves no record");
}

/// The way does not come back: the copy waits for the time that was asked, not
/// for a count of tries, and ends with 75, as the same command goes on.
#[test]
fn a_wait_for_the_way_ends_with_75_after_its_time() {
    let Some(far) = far("patience") else { return };
    std::fs::write(far.at("big"), vec![3u8; 30 << 20]).unwrap();
    let Far { home, _runtime, port, connections, watch } = far;
    let gone = Far {
        home,
        _runtime: tokio::runtime::Builder::new_current_thread().build().unwrap(),
        port,
        connections,
        watch,
    };
    let started = std::time::Instant::now();
    // The server goes once the first bytes are there.
    let ended = std::thread::scope(|scope| {
        let ran = scope.spawn(|| gone.cp(&["--retry-for", "3s", "-l", "80000", "big", "u@127.0.0.1:there"]));
        let part = || {
            std::fs::read_dir(&gone.home).unwrap().flatten().any(|entry| {
                entry.file_name().to_string_lossy().ends_with(".part")
                    && entry.metadata().is_ok_and(|m| m.len() > 5 << 20)
            })
        };
        while !part() && started.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        _runtime.shutdown_background();
        ran.join().unwrap()
    });
    assert_eq!(ended.code, 75, "{}", ended.stderr);
    assert!(ended.stderr.contains("no new byte in 3 s") && ended.stderr.contains("try 1, for 0:0"), "{}", ended.stderr);
}
