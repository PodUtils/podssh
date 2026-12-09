//! `podssh cp`'s and `podssh mv`'s command line, against the binary and
//! offline: each refusal is a usage error (64) with nothing attempted, and
//! each operand form that names a server goes on to connect, which offline
//! cannot (69).

use std::process::{Command, Stdio};

/// Run the binary offline with no terminal; (exit code, stdout, stderr).
fn podssh(args: &[&str]) -> (i32, Vec<u8>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(args)
        // No test may reach the network: a copy that would connect stops here.
        .env("PODSSH_OFFLINE", "1")
        // Nor any fallback road, should the guard above ever give way.
        .env("PODSSH_LAST_RESORT", "no")
        .env("PODSSH_TRANSIT", "no")
        .env("PODSSH_FORWARDER_FALLBACK", "no")
        .env_remove("PODSSH_TIMEOUT")
        // Nor read the ssh_config of the machine that runs it.
        .env("PODSSH_SSH_CONFIG", "none")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("the podssh binary runs");
    (out.status.code().unwrap_or(-1), out.stdout, String::from_utf8_lossy(&out.stderr).into_owned())
}

/// `cp --timeout 5s` and `words`.
fn cp(words: &[&str]) -> (i32, Vec<u8>, String) {
    let mut args = vec!["cp", "--timeout", "5s"];
    args.extend_from_slice(words);
    podssh(&args)
}

/// `mv --timeout 5s` and `words`.
fn mv(words: &[&str]) -> (i32, Vec<u8>, String) {
    let mut args = vec!["mv", "--timeout", "5s"];
    args.extend_from_slice(words);
    podssh(&args)
}

#[test]
fn each_refusal_is_64_and_nothing_is_attempted() {
    for (words, says) in [
        (&[][..], "give a source and a destination"),
        (&["a"][..], "give a source and a destination"),
        (&["a", "b"][..], "both sides are local paths"),
        (&["./a:b", "dir/c:d"][..], "both sides are local paths"),
        (&["host:a", "./b", "other:c"][..], "from one side"),
        (&["host:a", "other:b", "./dst"][..], "more than one server"),
        (&["host:a", "host:b", "other:c"][..], "one source at a time"),
        (&["@host:a", "b"][..], "empty user"),
        (&["u@:a", "b"][..], "names no host"),
    ] {
        let (rc, out, err) = cp(words);
        assert_eq!(rc, 64, "{words:?}: {err}");
        assert!(out.is_empty(), "{words:?} wrote to stdout");
        assert!(err.contains(says) && err.contains("Nothing has been attempted"), "{words:?}: {err}");
    }
}

#[test]
fn preserve_owner_and_sparse_go_on_to_connect() {
    // -p keeps the times since T-146, --owner the owner, and --sparse makes
    // holes: offline, nothing answers (69).
    for flags in [&["-p"][..], &["--preserve"], &["--owner"], &["--sparse"], &["-p", "--owner", "--sparse", "-r"]] {
        let mut words = flags.to_vec();
        words.extend(["a", "host:b"]);
        let (rc, out, err) = cp(&words);
        assert_eq!(rc, 69, "{flags:?}: {err}");
        assert!(out.is_empty(), "{flags:?} wrote to stdout");
    }
}

/// `--no-clobber`, `--update` and `--backup` (T-473): the pairs that do not
/// go together are 64 before anything connects, as GNU cp refuses -n with
/// -b; each alone, and -u with -b, go on to connect (offline, 69); `scp`
/// keeps OpenSSH's table, which has no -n.
#[test]
fn no_clobber_update_and_backup_refuse_what_does_not_go_together() {
    for (words, says) in [
        (&["-n", "-b", "a", "host:b"][..], "--no-clobber and --backup do not go together"),
        (&["--no-clobber", "--backup", "a", "host:b"][..], "--no-clobber and --backup do not go together"),
        (&["-b", "--inplace", "a", "host:b"][..], "--backup and --inplace do not go together"),
        (&["--suffix", ".bak", "a", "host:b"][..], "--suffix goes with --backup"),
        (&["-b", "--suffix", "x/y", "a", "host:b"][..], "give a suffix that is not empty"),
    ] {
        let (rc, out, err) = cp(words);
        assert_eq!(rc, 64, "{words:?}: {err}");
        assert!(out.is_empty(), "{words:?} wrote to stdout");
        assert!(err.contains(says) && err.contains("Nothing has been attempted"), "{words:?}: {err}");
    }
    let (rc, _, err) = mv(&["-n", "-b", "a", "host:b"]);
    assert_eq!(rc, 64, "mv: {err}");
    for flags in [&["-n"][..], &["-u"], &["-b"], &["-u", "-b", "--suffix", ".bak"], &["-n", "-u", "--inplace"]] {
        let mut words = flags.to_vec();
        words.extend(["a", "host:b"]);
        let (rc, _, err) = cp(&words);
        assert_eq!(rc, 69, "{flags:?}: {err}");
    }
    let (rc, out, err) = podssh(&["scp", "-n", "a", "host:b"]);
    assert_eq!(rc, 64, "scp -n: {err}");
    assert!(out.is_empty() && err.contains("-n"), "{err}");
}

#[test]
fn a_missing_config_file_is_78_as_ssh_says() {
    let (rc, out, err) = cp(&["-F", "no_such_config", "a", "host:b"]);
    assert_eq!(rc, 78, "{err}");
    assert!(out.is_empty(), "{err}");
    assert!(err.contains("no_such_config") && err.contains("no such file"), "{err}");
}

#[test]
fn each_operand_that_names_a_server_goes_on_to_connect() {
    // Offline, nothing answers: 69, after the plan and the settings passed.
    for words in [
        &["a", "host:b"][..],
        &["a", "user@host:"][..],
        &["host:/srv/a", "."][..],
        &["./a:b", "host:c"][..],
        &["a", "c", "host:dir/"][..],
        &["a", "[2001:db8::1]:b"][..],
        &["user@[::1]:a", "."][..],
        &["host:a", "other:b"][..],
        &["-P", "2222", "-i", "id_test", "-o", "BatchMode=yes", "a", "host:b"][..],
        &["--direct", "a", "host:b"][..],
    ] {
        let (rc, out, err) = cp(words);
        assert_eq!(rc, 69, "{words:?}: {err}");
        assert!(out.is_empty(), "{words:?} wrote to stdout");
    }
}

#[test]
fn a_drive_letter_is_local_on_windows_and_a_host_elsewhere() {
    // `C:\x` and `host:b`: one local file up on Windows; elsewhere two
    // servers, a copy across. Either way it connects, so offline it is 69.
    let (rc, _, err) = cp(&[r"C:\x", "host:b"]);
    assert_eq!(rc, 69, "{err}");
    // Two drive letters are two local paths on Windows, and two servers
    // elsewhere.
    let (rc, _, err) = cp(&[r"C:\x", r"D:\y"]);
    if cfg!(windows) {
        assert_eq!(rc, 64, "{err}");
        assert!(err.contains("both sides are local paths"), "{err}");
    } else {
        assert_eq!(rc, 69, "{err}");
    }
}

/// A failure is one `error` object on stdout, and the summary of the run
/// one `summary` object after it (T-472); in text the summary comes before
/// the error, which stays the last line.
#[test]
fn jsonl_reports_a_failure_as_one_error_object_then_the_summary() {
    let (rc, out, err) = cp(&["--jsonl", "a", "host:b"]);
    assert_eq!(rc, 69, "{err}");
    let text = String::from_utf8(out).expect("UTF-8");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    let event: serde_json::Value = serde_json::from_str(lines[0]).expect("one JSON object");
    assert_eq!(event["event"], "error");
    assert_eq!(event["code"], 69);
    let summary: serde_json::Value = serde_json::from_str(lines[1]).expect("one JSON object");
    assert_eq!(summary["event"], "summary");
    assert_eq!((summary["copied"].as_u64(), summary["failed"].as_u64()), (Some(0), Some(1)), "{text}");
    assert!(!err.contains(" copied"), "the object takes the line's place: {err}");
    let (rc, _, err) = cp(&["a", "host:b"]);
    assert_eq!(rc, 69, "{err}");
    let said: Vec<&str> = err.lines().collect();
    let at = said.iter().position(|l| l.starts_with("podssh: 0 copied, 1 failed, in ")).expect(&err);
    assert!(at + 1 < said.len(), "the error after the summary: {err}");
}

#[test]
fn mv_refuses_as_cp_does_and_refuses_one_file_named_twice() {
    for (words, says) in [
        (&["a"][..], "podssh mv: give a source and a destination"),
        (&["a", "b"][..], "podssh mv: both sides are local paths"),
        (&["host:a", "host:a"][..], "name one file"),
        (&["host:a", "host:./a"][..], "name one file"),
    ] {
        let (rc, out, err) = mv(words);
        assert_eq!(rc, 64, "{words:?}: {err}");
        assert!(out.is_empty(), "{words:?} wrote to stdout");
        assert!(err.contains(says) && err.contains("Nothing has been attempted"), "{words:?}: {err}");
    }
}

/// One local file named twice, in any spelling or by a hard link, is 64
/// before anything connects, and the file stays (T-1221): the first move
/// would remove what the second copies.
#[test]
fn mv_refuses_one_local_file_named_twice_before_it_connects() {
    let dir = std::env::temp_dir().join(format!("podssh-cp-args-twice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("m2"), b"m2\n").unwrap();
    let linked = std::fs::hard_link(dir.join("m2"), dir.join("hl")).is_ok() && cfg!(unix);
    let mut cases = vec![&["m2", "m2"][..], &["m2", "./m2"][..], &["m2", "sub/../m2"][..]];
    if linked {
        cases.push(&["m2", "hl"][..]);
    }
    for sources in cases {
        let mut args = vec!["mv", "--timeout", "5s"];
        args.extend_from_slice(sources);
        args.push("host:dir/");
        let out = Command::new(env!("CARGO_BIN_EXE_podssh"))
            .args(&args)
            .current_dir(&dir)
            .env("PODSSH_OFFLINE", "1")
            .env("PODSSH_SSH_CONFIG", "none")
            .env_remove("PODSSH_TIMEOUT")
            .stdin(Stdio::null())
            .output()
            .expect("the podssh binary runs");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(64), "{sources:?}: {err}");
        assert!(err.contains("name one file") && err.contains("Nothing has been attempted"), "{sources:?}: {err}");
        assert!(!err.contains("different hosts"), "refused before the notice: {err}");
        assert!(dir.join("m2").exists(), "{sources:?}: the file stays");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mv_between_hosts_says_first_that_it_is_not_atomic() {
    // A source here that is there: a missing one gets no notice (T-1224).
    let file = std::env::temp_dir().join(format!("podssh-cp-args-notice-{}", std::process::id()));
    std::fs::write(&file, b"a").unwrap();
    let here = file.display().to_string();
    // Offline it reaches nothing (69), and the notice came first.
    for words in [&[here.as_str(), "host:b"][..], &["host:a", "."][..], &["host:a", "other:b"][..]] {
        let (rc, _, err) = mv(words);
        assert_eq!(rc, 69, "{words:?}: {err}");
        let first = err.lines().next().unwrap_or_default();
        assert!(first.contains("are on different hosts") && first.ends_with("it is not atomic"), "{words:?}: {err}");
    }
    let _ = std::fs::remove_file(&file);
    let (rc, _, err) = mv(&["no-such-source-here", "host:b"]);
    assert_eq!(rc, 69, "{err}");
    assert!(!err.contains("different hosts"), "nothing here to move: {err}");
    // Within one server the server renames: no notice.
    let (rc, _, err) = mv(&["host:a", "host:b"]);
    assert_eq!(rc, 69, "{err}");
    assert!(!err.contains("different hosts"), "{err}");
    // -q: no notice either.
    let (rc, _, err) = mv(&["-q", "host:a", "."]);
    assert_eq!(rc, 69, "{err}");
    assert!(!err.contains("different hosts"), "{err}");
}

#[test]
fn inplace_refuses_a_link_or_a_directory_here_before_it_connects() {
    let dir = std::env::temp_dir().join(format!("podssh-cp-args-inplace-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("into/x")).unwrap();
    let into = dir.join("into").display().to_string();
    // The far file x would land on into/x, a directory (T-147).
    let (rc, out, err) = cp(&["--inplace", "host:x", &into]);
    assert_eq!(rc, 64, "{err}");
    assert!(out.is_empty());
    assert!(err.contains("a directory") && err.contains("Nothing has been attempted"), "{err}");
    #[cfg(unix)]
    {
        std::fs::write(dir.join("real"), b"real").unwrap();
        std::os::unix::fs::symlink(dir.join("real"), dir.join("into/link")).unwrap();
        let (rc, _, err) = cp(&["--inplace", "host:link", &into]);
        assert_eq!(rc, 64, "{err}");
        assert!(err.contains("a symbolic link"), "{err}");
    }
    // A file that is neither goes on to connect: offline, 69.
    let (rc, _, err) = cp(&["--inplace", "host:y", &into]);
    assert_eq!(rc, 69, "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The words of the second outside pass of 2026-12-04 (T-1128), offline: a
/// `-P` that is no port names `-P` in each copy verb, as `-p` is
/// `--preserve` there; the login directory never moves; `--dry-run` of a
/// single file goes on to connect (69), and only the flags of a tree need
/// `-r`.
#[test]
fn the_port_the_login_directory_and_the_dry_run_of_one_file() {
    for (verb, words, code, says) in [
        ("cp", &["-P", "0", "a", "host:b"][..], 64, "-P 0: not a port"),
        ("cp", &["-P", "70000", "host:a", "."][..], 64, "-P 70000: not a port"),
        ("mv", &["-P", "0", "a", "host:b"][..], 64, "-P 0: not a port"),
        ("scp", &["-P", "70000", "a", "host:b"][..], 64, "-P 70000: not a port"),
        ("mv", &["host:", "dl"][..], 64, "host: the login directory does not move; podssh cp -r copies it"),
        ("mv", &["-r", "u@host:.", "other:x"][..], 64, "u@host: the login directory does not move"),
        ("cp", &["--delete", "a", "host:b"][..], 64, "--delete, --exclude and --exclude-from go with -r"),
        ("cp", &["--exclude", "*.x", "a", "host:b"][..], 64, "go with -r"),
        ("cp", &["--dry-run", "a", "host:b"][..], 69, ""),
        ("mv", &["--dry-run", "host:a", "."][..], 69, ""),
        ("cp", &["host:", "dl"][..], 69, ""),
    ] {
        let (rc, out, err) = match verb {
            "cp" => cp(words),
            "mv" => mv(words),
            _ => podssh(&[&["scp"][..], words].concat()),
        };
        assert_eq!(rc, code, "{verb} {words:?}: {err}");
        assert!(out.is_empty(), "{verb} {words:?} wrote to stdout");
        if code == 64 {
            assert!(err.contains(says) && err.contains("Nothing has been attempted"), "{verb} {words:?}: {err}");
            assert!(!err.contains("-p "), "{verb} {words:?} names -p: {err}");
        } else {
            assert!(!err.contains("go with -r"), "{verb} {words:?}: {err}");
        }
    }
}

/// `--exclude-from FILE` whose bytes are not UTF-8 text is 65 in plain
/// words, as each verb's file (T-1129); a FILE that is missing stays a
/// usage error (64). Both before anything connects.
#[test]
fn an_exclude_file_that_is_no_text_is_65() {
    let dir = std::env::temp_dir().join(format!("podssh-cp-args-ex-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("exbad");
    std::fs::write(&bad, b"*.log\n\xff\xfe\n").unwrap();
    let bad = bad.display().to_string();
    let missing = dir.join("missing").display().to_string();
    for (file, code, says) in [(&bad, 65, "not UTF-8 text"), (&missing, 64, "--exclude-from")] {
        let (rc, out, err) = cp(&["-r", "--exclude-from", file, "a", "host:b"]);
        assert_eq!(rc, code, "{file}: {err}");
        assert!(out.is_empty(), "{file} wrote to stdout");
        assert!(err.contains(says) && err.contains("Nothing has been attempted"), "{file}: {err}");
        assert!(!err.contains("stream did not contain"), "no words of the library: {err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
