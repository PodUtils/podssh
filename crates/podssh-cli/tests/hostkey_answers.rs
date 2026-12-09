//! The question of an unknown host key, answered through SSH_ASKPASS
//! (T-1214): a program that answers at once and says neither yes nor no was
//! asked again for ever, some 700 times a second. Each answer gives one end.

mod cleanup;
mod ssh_harness;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(30);

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-hostkey-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir
}

/// podssh's run within [`LIMIT`], killed past it: a run that asks for ever
/// fails here, not the whole suite.
fn ran(mut cmd: Command) -> Output {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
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

/// An askpass that answers `answer` and counts its calls in `calls`.
#[cfg(unix)]
fn askpass(dir: &Path, answer: &str) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let (script, calls) = (dir.join(format!("ask-{answer}")), dir.join(format!("calls-{answer}")));
    let text = format!("#!/bin/sh\necho x >> '{}'\nprintf '%s\\n' '{answer}'\n", calls.display());
    std::fs::write(&script, text).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    (script, calls)
}

#[cfg(unix)]
#[test]
fn each_answer_to_the_question_of_a_host_key_ends_the_run() {
    let home = scratch("answers");
    let host_key = home.join("host_key");
    let made = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&host_key)
        .status()
        .unwrap();
    assert!(made.success());
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let port = runtime.block_on(ssh_harness::start(&host_key));
    // The answer, the asks it takes, and the words of its refusal.
    for (answer, asks, words) in
        [("maybe", 3, "3 answers were none of yes, no and the fingerprint"), ("no", 1, "host key verification failed.")]
    {
        let (script, calls) = askpass(&home, answer);
        let known = home.join(format!("known_hosts-{answer}"));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args(["ssh", "--direct", "-p", &port.to_string(), "-o", "BatchMode=no", "-o"])
            .arg(format!("UserKnownHostsFile={}", known.display()))
            .args(["someone@127.0.0.1", "greet"])
            .env("HOME", &home)
            .env("PODSSH_SSH_CONFIG", "none")
            .env("SSH_ASKPASS", &script)
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env_remove("SSH_AUTH_SOCK")
            .env_remove("HTTPS_PROXY")
            .env_remove("https_proxy");
        let out = ran(cmd);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(255), "{answer}: {err}");
        assert!(err.contains(words), "{answer}: {err}");
        let asked = std::fs::read_to_string(&calls).unwrap_or_default().lines().count();
        assert_eq!(asked, asks, "{answer}: asked {asked} times");
    }
}
