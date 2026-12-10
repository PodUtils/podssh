//! The verbs whose answer on stdout comes from a server say when stdout
//! cannot take it (T-1130), as `output_full.rs` holds it for the verbs of
//! this host: against the test's SSH server on the loopback (`ssh_harness`,
//! with OpenSSH's `sftp-server`), each run with `/dev/full` as its stdout
//! (ENOSPC) gives one line on stderr and exit 74, where it would exit 0;
//! a status of the command's own stays. `job start` and `session start`,
//! whose job or session runs on, name it in that line, so that it can be
//! found. Linux has `/dev/full`. `mux exec` is in `mux.rs`, beside its mux.

#![cfg(target_os = "linux")]

mod cleanup;
mod job_harness;
mod ssh_harness;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(60);

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("podssh-output-far-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir
}

/// The test's server, whose SFTP runs in `home`, on a runtime of its own.
fn server(home: &Path) -> (tokio::runtime::Runtime, u16) {
    let key = home.join("host_key");
    let status = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(status.success());
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let port = runtime.block_on(ssh_harness::start(&key));
    (runtime, port)
}

/// The environment of a run on the loopback: no relay, no road of last
/// resort, nothing of this machine's own; its cache in `home`.
fn clean(cmd: &mut Command, home: &Path) {
    cmd.current_dir(home)
        .env("HOME", home)
        .env("PODSSH_SSH_CONFIG", "none")
        .env("PODSSH_SETTINGS", "none")
        .env("PODSSH_CACHE_DIR", home.join("cache"))
        .env("PODSSH_LAST_RESORT", "no")
        .env("PODSSH_TRANSIT", "no")
        .env("PODSSH_FORWARDER_FALLBACK", "no")
        .env("PODSSH_PROGRESS", "off")
        .stdin(Stdio::null());
    for name in
        ["PODSSH_OFFLINE", "PODSSH_LISTEN", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"]
    {
        cmd.env_remove(name);
    }
}

/// `podssh WORDS...` (a verb, and a subcommand where it has one), then the
/// flags of the test's server, then `args`.
fn podssh(home: &Path, words: &[&str], args: &[&str]) -> Command {
    let known = format!("UserKnownHostsFile={}", home.join("known_hosts").display());
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.args(words).args(["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new", "-o", &known]).args(args);
    clean(&mut cmd, home);
    cmd
}

/// Run with `/dev/full` as stdout, within the limit.
fn to_full(mut cmd: Command) -> Output {
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let mut child = cmd.stdout(full).stderr(Stdio::piped()).spawn().unwrap();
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

/// The lines of `err` that say that the output could not be written.
fn told(err: &str) -> Vec<&str> {
    err.lines().filter(|l| l.contains("could not be written") || l.contains("could not take its")).collect()
}

#[test]
fn each_verb_of_a_server_says_once_that_its_output_could_not_be_written() {
    if ssh_harness::sftp::server_path().is_none() {
        eprintln!("did not run: no sftp-server here; PODSSH_TEST_SFTP_SERVER names one");
        return;
    }
    let home = scratch("verbs");
    let (_runtime, port) = server(&home);
    let p = port.to_string();
    std::fs::write(home.join("a.txt"), b"some bytes\n").unwrap();
    std::fs::create_dir_all(home.join("tree/sub")).unwrap();
    std::fs::write(home.join("tree/sub/f.txt"), b"in a tree\n").unwrap();
    for name in ["m1.txt", "m2.txt"] {
        std::fs::write(home.join(name), b"to move\n").unwrap();
    }
    let host = format!("u@127.0.0.1:{port}");
    let near = |path: &str| format!("u@127.0.0.1:{path}");
    // Each case: the verb, its words, the code, and the start of its line.
    let cases: Vec<(&str, Vec<String>, i32, &str)> = vec![
        ("cp", vec!["--jsonl".into(), "-P".into(), p.clone(), "a.txt".into(), near("up1.txt")], 74, "podssh cp: "),
        (
            "cp",
            vec!["-r".into(), "--dry-run".into(), "-P".into(), p.clone(), "tree".into(), near("up2")],
            74,
            "podssh cp: ",
        ),
        ("scp", vec!["--jsonl".into(), "-P".into(), p.clone(), "a.txt".into(), near("up3.txt")], 74, "podssh scp: "),
        ("mv", vec!["--jsonl".into(), "-P".into(), p.clone(), "m1.txt".into(), near("up4.txt")], 74, "podssh mv: "),
        ("each", vec![host.clone(), "--".into(), "greet".into()], 74, "podssh each: "),
        ("each", vec!["--json".into(), host.clone(), "--".into(), "greet".into()], 74, "podssh each: "),
        // A host's own status stays, as podssh ssh keeps a command's.
        ("each", vec![host.clone(), "--".into(), "exit 3".into()], 3, "podssh each: "),
    ];
    for (verb, words, code, start) in cases {
        let mut words: Vec<&str> = words.iter().map(String::as_str).collect();
        // No relay: --direct, as ssh takes it. cp and mv with no terminal
        // need --timeout; scp and each have no such need.
        words.insert(0, "--direct");
        if verb == "cp" || verb == "mv" {
            words.splice(1..1, ["--timeout", "60s"]);
        }
        let out = to_full(podssh(&home, &[verb], &words));
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{verb} {words:?}: {err}");
        let lines = told(&err);
        assert_eq!(lines.len(), 1, "{verb} {words:?}: said once: {err}");
        assert!(lines[0].starts_with(start) && lines[0].contains("No space left on device"), "{err}");
        assert!(!err.contains("os error"), "{verb} {words:?}: {err}");
    }
    // The work was done: the copy is there, the move removed its source.
    assert_eq!(std::fs::read(home.join("up1.txt")).unwrap(), b"some bytes\n");
    assert!(!home.join("m1.txt").exists() && home.join("up4.txt").exists());
    assert!(!home.join("up2").exists(), "a dry run changes nothing");
}

/// T-1291: `each` with a closed stdout (`>&-`) says so once and exits 74, with
/// or without `--json`; a host's own status stays.
#[test]
fn each_with_a_closed_stdout_says_so_and_exits_74() {
    if ssh_harness::sftp::server_path().is_none() {
        eprintln!("did not run: no sftp-server here; PODSSH_TEST_SFTP_SERVER names one");
        return;
    }
    let home = scratch("each_closed");
    let (_runtime, port) = server(&home);
    let host = format!("u@127.0.0.1:{port}");
    for (extra, code) in [(vec![], 74), (vec!["--json"], 74)] {
        let mut words = vec!["--direct"];
        words.extend(extra);
        words.extend([host.as_str(), "--", "greet"]);
        let inner = podssh(&home, &["each"], &words);
        // The shell closes stdout for the child (`>&-`).
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(r#"exec "$0" "$@" >&-"#).arg(inner.get_program()).args(inner.get_args());
        clean(&mut cmd, &home);
        let out = cmd.stderr(Stdio::piped()).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{words:?}: {err}");
        assert!(err.contains("podssh each: the output could not be written: stdout is closed"), "{err}");
    }
}

#[test]
fn a_job_that_started_is_named_when_stdout_cannot_take_its_id() {
    let far = job_harness::Far::new("full", plain_path(), None);
    let host = far.host();
    let mut cmd = far.command("job", &["start", host.as_str(), "--no-tmux", "--", "sleep 300"]);
    for (name, value) in [("PODSSH_LAST_RESORT", "no"), ("PODSSH_TRANSIT", "no"), ("PODSSH_FORWARDER_FALLBACK", "no")] {
        cmd.env(name, value);
    }
    let out = to_full(cmd);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(74), "{err}");
    let lines = told(&err);
    assert_eq!(lines.len(), 1, "said once: {err}");
    // `podssh job: job ID runs on HOST, but stdout could not take its ID: ...`
    let id = lines[0]
        .strip_prefix("podssh job: job ")
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("the line names no job: {err}"));
    assert!(id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()), "{err}");
    assert!(lines[0].contains(&format!("runs on {host}")), "{err}");
    // The job is there, and runs.
    assert!(far.job_dir(id).is_some(), "no job {id} on the far host");
    let stop = far.job("stop", &[id]);
    assert_eq!(stop.0, 0, "{}", stop.2);
}

/// A PATH of the tools of a job with no tmux.
fn plain_path() -> String {
    let tools = ["sh", "mkdir", "cat", "mv", "rm", "sleep", "nohup"];
    job_harness::bin_of("full-bin", &tools, &[]).display().to_string()
}

#[test]
fn a_session_that_started_is_named_when_stdout_cannot_take_its_socket() {
    let home = scratch("session");
    let (_runtime, port) = server(&home);
    let destination = format!("pty-u@127.0.0.1:{port}");
    let out = to_full(podssh(&home, &["session", "start", "w"], &["--direct", &destination, "cat"]));
    let err = String::from_utf8_lossy(&out.stderr);
    // Stopped also when the test fails.
    let stop = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args(["session", "stop", "w"]);
        clean(&mut cmd, &home);
        cmd.stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.code())
    };
    let lines = told(&err);
    let named = lines.len() == 1 && lines[0].starts_with("podssh session: w started and runs, at ");
    let stopped = stop();
    assert_eq!(out.status.code(), Some(74), "{err}");
    assert!(named && lines[0].contains("podssh session stop w ends it"), "{err}");
    // It ran until the stop that the line names.
    assert_eq!(stopped.ok().flatten(), Some(0), "the session ran: {err}");
}
