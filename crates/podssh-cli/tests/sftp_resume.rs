//! An interrupted get or put of `podssh sftp -b` (T-1131), against the
//! test's SSH server, whose subsystem sftp is OpenSSH's `sftp-server` in the
//! far home (`job_harness`). SIGINT in the middle ends the run as it ends
//! `podssh cp`: one line that names the part and its record, and 130 (143 at
//! SIGTERM). Each
//! run keeps the one part, and the same batch run again goes on in it from
//! a byte past 0, to a file equal to its source. A source that changed since
//! starts over, and its old part goes. With no `sftp-server` on this host,
//! each test says so and passes.
#![cfg(unix)]

mod cleanup;
mod job_harness;
mod ssh_harness;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant, SystemTime};

use job_harness::Far;

/// 30 MB: at `-l 40000` (5 MB/s) 6 s, so a run is still in the middle when
/// its part has passed the side file's step of 4 MiB.
const SIZE: u32 = 30_000_000;

/// The far host, or `None` with no `sftp-server` here, said.
fn far(name: &str) -> Option<Far> {
    if ssh_harness::sftp::server_path().is_none() {
        eprintln!("did not run: no sftp-server here; PODSSH_TEST_SFTP_SERVER names one");
        return None;
    }
    Some(Far::new(name, std::env::var("PATH").unwrap_or_default(), None))
}

/// The bytes of the source: no run of them repeats within a block.
fn data() -> Vec<u8> {
    (0..SIZE).map(|i| (i % 253) as u8).collect()
}

/// `podssh sftp -b batch` with `extra` flags, the batch in the local home,
/// the direct road alone.
fn sftp(far: &Far, extra: &[&str]) -> Command {
    let port = far.port.to_string();
    let mut args = vec!["--timeout", "120s", "-P", port.as_str()];
    args.extend_from_slice(extra);
    args.extend_from_slice(&["-b", "batch", "a@127.0.0.1"]);
    let mut cmd = far.command("sftp", &args);
    cmd.env("PODSSH_LAST_RESORT", "no").env("PODSSH_TRANSIT", "no").env("PODSSH_FORWARDER_FALLBACK", "no");
    cmd
}

/// The parts of podssh in `dir`: `.NAME.podssh-HEX.part`.
fn parts(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> =
        std::fs::read_dir(dir).map(|read| read.filter_map(Result::ok).map(|e| e.path()).collect()).unwrap_or_default();
    let ours = |n: &str| n.starts_with('.') && n.contains(".podssh-") && n.ends_with(".part");
    found.retain(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(ours));
    found
}

/// The size of the largest part in `dir`, 0 for none.
fn largest(dir: &Path) -> u64 {
    parts(dir).iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).max().unwrap_or(0)
}

/// A run of the batch at 5 MB/s, sent SIGINT once a part in `dir` holds
/// more than `past` bytes: what this run wrote, never a part that an earlier
/// run left, so its handler is set. And once a side file records progress:
/// a part holds writes in flight that no record names yet, and a loaded host
/// acknowledges them late.
fn interrupted(far: &Far, dir: &Path, past: u64, verbose: bool) -> Output {
    signalled(far, dir, past, verbose, "-INT")
}

/// [`interrupted`], with the signal of `kill` (`-INT` or `-TERM`).
fn signalled(far: &Far, dir: &Path, past: u64, verbose: bool, signal: &str) -> Output {
    let flags: &[&str] = if verbose { &["-v", "-l", "40000"] } else { &["-l", "40000"] };
    let mut child = sftp(far, flags).spawn().unwrap();
    let start = Instant::now();
    while largest(dir) <= past || !recorded(&far.local) {
        if let Some(status) = child.try_wait().unwrap() {
            let out = child.wait_with_output().unwrap();
            panic!("ended before its part passed {past} bytes: {status}: {}", String::from_utf8_lossy(&out.stderr));
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "no part past {past} bytes, or no progress recorded, in 60 s"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let killed = Command::new("kill").args([signal, &child.id().to_string()]).status().unwrap();
    assert!(killed.success());
    // The run's own --timeout bounds this wait.
    child.wait_with_output().unwrap()
}

/// Whether a side file under `dir` (`*.resume`, the cache of its HOME)
/// records an offset past 0.
fn recorded(dir: &Path) -> bool {
    let Ok(read) = std::fs::read_dir(dir) else { return false };
    read.filter_map(Result::ok).any(|e| {
        let path = e.path();
        if path.is_dir() {
            return recorded(&path);
        }
        let side = path.extension().is_some_and(|x| x == "resume");
        let text = if side { std::fs::read_to_string(&path).unwrap_or_default() } else { String::new() };
        let offset = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v["offset"].as_u64());
        offset.is_some_and(|n| n > 0)
    })
}

/// The record that the line of an interruption names: `(its record: PATH)`.
fn record_of(err: &str) -> PathBuf {
    let rest = err.split("(its record: ").nth(1).unwrap_or_else(|| panic!("no record named: {err}"));
    PathBuf::from(rest.split(')').next().unwrap())
}

/// The offset that `-v` says a run goes on from: `continuing PART at byte N`.
fn went_on_at(err: &str) -> Option<u64> {
    err.lines().filter(|l| l.contains("continuing")).find_map(|l| l.split(" at byte ").nth(1)?.trim().parse().ok())
}

/// The line, the code and the one part of an interruption.
fn assert_interrupted(out: &Output, dir: &Path) -> String {
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(130), "the code of cp's interruption: {err}");
    assert!(err.contains("podssh sftp: interrupted; the partial copy stays at "), "{err}");
    assert!(err.contains("and the same command goes on from it"), "{err}");
    assert!(record_of(&err).exists(), "the record named is there: {err}");
    assert_eq!(parts(dir).len(), 1, "one part: {:?}", parts(dir));
    err
}

/// A get: interrupted twice, the one part kept under one name and gone on
/// in; then run to its end from a byte past 0, equal to the source, with no
/// part and no record left.
#[test]
fn an_interrupted_get_keeps_one_part_and_goes_on_from_it() {
    let Some(far) = far("sftp-resume-get") else { return };
    let data = data();
    std::fs::write(far.home.join("far.bin"), &data).unwrap();
    let got = far.local.join("got");
    std::fs::create_dir_all(&got).unwrap();
    std::fs::write(far.local.join("batch"), "get far.bin got/\n").unwrap();
    let err = assert_interrupted(&interrupted(&far, &got, 6 << 20, false), &got);
    let (part, record) = (parts(&got)[0].clone(), record_of(&err));
    let was = largest(&got);
    // The second run cuts the part to its record's offset, then writes past
    // where the first one ended.
    let err = assert_interrupted(&interrupted(&far, &got, was + (1 << 20), true), &got);
    assert_eq!(parts(&got), std::slice::from_ref(&part), "the same part: {err}");
    assert!(went_on_at(&err).is_some_and(|at| at > 0), "it went on from a byte past 0: {err}");
    let out = sftp(&far, &["-v"]).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(went_on_at(&err).is_some_and(|at| at > 0), "the bytes kept were not sent again: {err}");
    assert!(std::fs::read(got.join("far.bin")).unwrap() == data, "the copy equals its source");
    assert!(parts(&got).is_empty() && !record.exists(), "no part and no record stay: {err}");
}

/// A put, as a get: interrupted, then run to its end from its part there.
#[test]
fn an_interrupted_put_goes_on_from_its_part_there() {
    let Some(far) = far("sftp-resume-put") else { return };
    let data = data();
    std::fs::write(far.local.join("up.bin"), &data).unwrap();
    let up = far.home.join("up");
    std::fs::create_dir_all(&up).unwrap();
    std::fs::write(far.local.join("batch"), "put up.bin up/\n").unwrap();
    assert_interrupted(&interrupted(&far, &up, 6 << 20, false), &up);
    let out = sftp(&far, &["-v"]).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(went_on_at(&err).is_some_and(|at| at > 0), "it went on from a byte past 0: {err}");
    assert!(std::fs::read(up.join("up.bin")).unwrap() == data, "the copy equals its source");
    assert!(parts(&up).is_empty(), "{:?}", parts(&up));
}

/// A source that changed since the interruption: the copy starts over, the
/// old part goes, and the file is the new source.
#[test]
fn a_get_of_a_changed_source_starts_over() {
    let Some(far) = far("sftp-resume-changed") else { return };
    let mut data = data();
    let source = far.home.join("far.bin");
    std::fs::write(&source, &data).unwrap();
    let got = far.local.join("got");
    std::fs::create_dir_all(&got).unwrap();
    std::fs::write(far.local.join("batch"), "get far.bin got/\n").unwrap();
    assert_interrupted(&interrupted(&far, &got, 6 << 20, false), &got);
    // Other bytes, and another time of change, a day back.
    data[0] ^= 0xff;
    std::fs::write(&source, &data).unwrap();
    let day_back = SystemTime::now() - Duration::from_secs(86_400);
    std::fs::File::options().write(true).open(&source).unwrap().set_modified(day_back).unwrap();
    let out = sftp(&far, &["-v"]).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert_eq!(went_on_at(&err), None, "a changed source starts over: {err}");
    assert!(std::fs::read(got.join("far.bin")).unwrap() == data, "the copy is the new source");
    assert!(parts(&got).is_empty(), "the old part went: {:?}", parts(&got));
}

/// SIGTERM ends a get as SIGINT does, its part kept, but with 143, 128 + 15,
/// and the line names the signal, as cp's does.
#[test]
fn a_terminated_get_exits_143_and_keeps_its_part() {
    let Some(far) = far("sftp-resume-term") else { return };
    std::fs::write(far.home.join("far.bin"), data()).unwrap();
    let got = far.local.join("got");
    std::fs::create_dir_all(&got).unwrap();
    std::fs::write(far.local.join("batch"), "get far.bin got/\n").unwrap();
    let out = signalled(&far, &got, 6 << 20, false, "-TERM");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(143), "{err}");
    assert!(err.contains("podssh sftp: interrupted by SIGTERM; the partial copy stays at "), "{err}");
    assert!(record_of(&err).exists() && parts(&got).len() == 1, "{err}");
}

/// A session cut in the middle of a put (T-1223): `sftp` holds one session
/// for its batch and takes no new connection, where `cp` does. Its line says
/// so, with the part and its record, and 70; the same batch run again, with
/// `reput`, goes on from that part to a file equal to its source.
#[test]
fn a_put_whose_session_breaks_names_its_part_and_reput_goes_on() {
    use std::sync::atomic::Ordering;
    if ssh_harness::sftp::server_path().is_none() {
        eprintln!("did not run: no sftp-server here; PODSSH_TEST_SFTP_SERVER names one");
        return;
    }
    let home = job_harness::scratch("sftp-resume-cut");
    let key = home.join("host_key");
    let made = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(made.success());
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    // The first login of the user `cut-N-...` ends after N bytes of SFTP input.
    let (port, connections, _watch) = runtime.block_on(ssh_harness::watch::start_watched(&key));
    let data = data();
    std::fs::write(home.join("big"), &data).unwrap();
    std::fs::write(home.join("batch"), "reput big bigk\n").unwrap();
    let run = |verbose: bool| {
        let known = format!("UserKnownHostsFile={}", home.join("known_hosts").display());
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args(["sftp", "--timeout", "120s", "--direct", "-P", &port.to_string(), "-o", "BatchMode=yes"])
            .args(["-o", "StrictHostKeyChecking=accept-new", "-o", known.as_str()])
            .args(if verbose { &["-v"][..] } else { &[][..] })
            .args(["-b", "batch", "cut-12000000-u@127.0.0.1"])
            .current_dir(&home)
            .env("PODSSH_SSH_CONFIG", "none")
            .env("PODSSH_CACHE_DIR", home.join("cache"))
            .env("HOME", &home)
            .stdin(std::process::Stdio::null());
        for name in ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"] {
            cmd.env_remove(name);
        }
        cmd.output().unwrap()
    };
    let out = run(false);
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(70), "{err}");
    assert_eq!(connections.load(Ordering::SeqCst), 1, "no new connection: {err}");
    assert!(err.contains("podssh sftp takes no new connection; the partial copy stays at "), "{err}");
    assert!(err.contains("reput goes on from it too"), "{err}");
    assert!(record_of(&err).exists() && parts(&home).len() == 1, "{err}");
    // The same user again, whose later logins are not cut.
    let out = run(true);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(went_on_at(&err).is_some_and(|at| at > 0), "reput went on from its part: {err}");
    assert!(std::fs::read(home.join("bigk")).unwrap() == data, "the copy equals its source");
    assert!(parts(&home).is_empty(), "no part stays: {:?}", parts(&home));
}
