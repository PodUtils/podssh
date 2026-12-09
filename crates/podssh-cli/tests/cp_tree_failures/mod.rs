//! The second outside pass of 2026-12-04 on the failures of a tree (T-1129),
//! a module of `cp_tree`, whose server (OpenSSH's `sftp-server` behind the
//! test's SSH server) and helpers it takes: an upload into a far directory
//! that is missing makes it, as a download does; a directory that cannot be
//! made is said once; the summary comes before the run's first error on each
//! path; a far name that is not UTF-8 says so; `--delete` notes such a name
//! that it leaves; and no lock file stays in the cache.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{cp, fixture, listing, scratch, server};
// The macro `need_server!` names it.
use crate::ssh_harness;

/// `cp` as `super::cp` runs it, with the cache in `cache`: its code and
/// stderr.
fn cp_cached(home: &Path, port: u16, cache: &Path, args: &[&str]) -> (i32, String) {
    let known = home.join("known_hosts").display().to_string();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.args(["cp", "--timeout", "120s", "--direct", "-P", &port.to_string()])
        .args(["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new", "-o"])
        .arg(format!("UserKnownHostsFile={known}"))
        .args(args)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    cmd.env("PODSSH_SSH_CONFIG", "none").env("HOME", home).env("USERPROFILE", home);
    cmd.env("PODSSH_CACHE_DIR", cache);
    cmd.env("PODSSH_LAST_RESORT", "no").env("PODSSH_TRANSIT", "no").env("PODSSH_FORWARDER_FALLBACK", "no");
    for name in ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"] {
        cmd.env_remove(name);
    }
    let out = cmd.output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Each file under `dir` whose name ends with `suffix`.
fn found(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if entry.file_name().to_string_lossy().ends_with(suffix) {
                out.push(path);
            }
        }
    }
    out
}

#[test]
fn an_upload_makes_a_missing_far_directory_and_says_a_lost_one_once() {
    need_server!();
    let home = scratch("up-missing");
    let (_runtime, port) = server(&home);
    fixture(&home.join("src"));
    // With a trailing /, as without: the destination is the tree's root,
    // as a download makes it.
    for dest in ["made/", "made2"] {
        let (rc, _, err) = cp(&home, port, &["-r", "src", &format!("u@127.0.0.1:{dest}")]);
        assert_eq!(rc, 0, "{dest}: {err}");
        let made = home.join(dest.trim_end_matches('/'));
        assert_eq!(listing(&made), listing(&home.join("src")), "{dest}: the tree, not a directory src in it");
    }
    // A directory above it that is missing: one line, 73, and nothing
    // under the root tried.
    let (rc, _, err) = cp(&home, port, &["-r", "src", "u@127.0.0.1:nothere/x/"]);
    assert_eq!(rc, 73, "{err}");
    let failures: Vec<&str> = err.lines().filter(|l| l.contains("nothere")).collect();
    assert_eq!(failures.len(), 1, "{err}");
    assert!(failures[0].contains("no such directory"), "{err}");
    assert!(err.contains(" 1 failed"), "one failure counted: {err}");
    assert!(!home.join("nothere").exists());
}

/// One table: on each path the summary comes before the run's first error,
/// which is the last line, said once.
#[test]
fn the_summary_comes_before_the_first_error_on_each_path() {
    need_server!();
    let home = scratch("order");
    let (_runtime, port) = server(&home);
    fixture(&home.join("tree"));
    std::fs::write(home.join("b.txt"), b"file").unwrap();
    std::fs::write(home.join("a1"), b"1").unwrap();
    std::fs::write(home.join("a2"), b"2").unwrap();
    for (args, says) in [
        (&["nope", "u@127.0.0.1:x"][..], "nope"),
        (&["u@127.0.0.1:nope", "here"][..], "nope"),
        (&["-r", "tree", "u@127.0.0.1:b.txt"][..], "not a directory, so tree cannot be copied into it"),
        (&["a1", "a2", "u@127.0.0.1:nodir/"][..], "no such directory"),
        (&["u@127.0.0.1:no*match", "here"][..], "no*match"),
        (&["-r", "tree", "u@127.0.0.1:nothere/x"][..], "no such directory"),
    ] {
        let (rc, _, err) = cp(&home, port, args);
        assert_ne!(rc, 0, "{args:?}: {err}");
        let lines: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
        let summary = lines.iter().position(|l| l.contains(" copied") && l.contains(" failed")).expect(&err);
        assert_eq!(summary + 2, lines.len(), "{args:?}: the error is the one line after the summary: {err}");
        assert!(lines[summary + 1].contains(says), "{args:?}: {err}");
        assert_eq!(err.matches(says).count(), 1, "{args:?}: said once: {err}");
    }
}

#[cfg(unix)]
#[test]
fn a_far_name_that_is_not_utf8_says_so_and_delete_notes_it() {
    use std::os::unix::ffi::OsStrExt;
    need_server!();
    let home = scratch("not-utf8");
    let (_runtime, port) = server(&home);
    let bad = std::ffi::OsStr::from_bytes(b"bad\xffname.txt");
    std::fs::create_dir_all(home.join("nu")).unwrap();
    // APFS keeps names as UTF-8 and refuses one that is not (macOS CI).
    match std::fs::write(home.join("nu").join(bad), b"x") {
        Err(e) if e.raw_os_error() == Some(libc::EILSEQ) => {
            eprintln!("did not run: this file system takes no name that is not UTF-8");
            return;
        }
        made => made.unwrap(),
    }
    std::fs::write(home.join("nu/good.txt"), b"g").unwrap();
    // Down: the upload's words, 66, and the rest of the tree came.
    let (rc, _, err) = cp(&home, port, &["-r", "u@127.0.0.1:nu", "dlnu"]);
    assert_eq!(rc, 66, "{err}");
    assert!(err.contains("not copied: the name is not UTF-8, and SFTP names are text here"), "{err}");
    assert!(!err.contains("lstat"), "no request for a name that is not the far one: {err}");
    assert_eq!(std::fs::read(home.join("dlnu/good.txt")).unwrap(), b"g");
    // Up with --delete into a far tree that holds such a name: it stays,
    // with a note, and the run succeeds.
    std::fs::create_dir_all(home.join("src")).unwrap();
    std::fs::write(home.join("src/good.txt"), b"g").unwrap();
    std::fs::create_dir_all(home.join("mir/src")).unwrap();
    std::fs::write(home.join("mir/src").join(bad), b"x").unwrap();
    let (rc, _, err) = cp(&home, port, &["-r", "--delete", "src", "u@127.0.0.1:mir"]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("not deleted: the name is not UTF-8"), "{err}");
    assert!(home.join("mir/src").join(bad).exists(), "left as it was");
}

#[test]
fn no_lock_file_stays_in_the_cache_after_the_copies() {
    need_server!();
    let home = scratch("locks");
    let (_runtime, port) = server(&home);
    let cache = home.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    fixture(&home.join("src"));
    std::fs::create_dir_all(home.join("dest")).unwrap();
    // A file up, the same again (a skip under -n), a tree up and down, and
    // a copy that fails before its first byte.
    for args in [
        &["src/top.txt", "u@127.0.0.1:dest/top.txt"][..],
        &["-n", "src/top.txt", "u@127.0.0.1:dest/top.txt"][..],
        &["-r", "src", "u@127.0.0.1:dest"][..],
        &["-r", "u@127.0.0.1:dest/src", "back"][..],
        &["src/top.txt", "u@127.0.0.1:nothere/top.txt"][..],
    ] {
        let (rc, err) = cp_cached(&home, port, &cache, args);
        assert!(rc == 0 || rc == 73, "{args:?}: {err}");
    }
    assert_eq!(found(&cache, ".resume.lock"), Vec::<PathBuf>::new(), "no lock file stays");
}
