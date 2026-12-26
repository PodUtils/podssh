//! `podssh serve --stdio` and its helper (T-1074, GitHub #370) against
//! OpenSSH's client. With the helper (`privsep_mode exec-helper`), a
//! session's command, on pipes and on a pty, reads `NoNewPrivs: 0` in its
//! own `/proc/self/status` while serve's reads 1, and ignores no signal
//! though serve started in the background of a shell (SIGINT and SIGQUIT
//! ignored); its parent is the helper, which leads a session of its own,
//! outlives a SIGHUP, a SIGINT and a SIGTERM and still tells the session's
//! status, and whose descriptors are the null device, unix sockets and
//! pidfds alone: no pipe of the client's connection, no other socket. With
//! `--privsep no` and `--no-shell`, the session keeps `NoNewPrivs` and
//! serve says its mode; with no flag the helper runs, as with `auto`; a serve that started with
//! `NoNewPrivs` (setpriv) under `--privsep auto` serves on, said, and
//! `--privsep require` refuses it (78). Linux's; a host with no OpenSSH
//! client, a test that runs with `NoNewPrivs` already or as root, says
//! that the test did not run.

#![cfg(target_os = "linux")]

mod serve_kit;

use std::process::{Command, Stdio};

use serve_kit::{have_openssh, keygen, number_in, openssh_proxy, run, scratch, serve_command, wrapped_serve_with};

/// serve's flags in each test: the one shell, so that the remote command
/// is read by sh whatever SHELL the test runs with.
const SH: &str = " --shell /bin/sh";

/// The value of `name` in the text, after its colon.
fn value(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| l.trim_start().strip_prefix(name)?.strip_prefix(':')).map(|v| v.trim().to_string())
}

/// The words after `tag ` on the first line that starts with it.
fn tagged<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.trim_end_matches('\r').strip_prefix(tag)?.strip_prefix(' '))
}

/// Why a helper cannot start for this test, or None.
fn why_not() -> Option<&'static str> {
    if !have_openssh() {
        return Some("no OpenSSH client here");
    }
    let Ok(text) = std::fs::read_to_string("/proc/thread-self/status") else { return Some("no /proc here") };
    if value(&text, "NoNewPrivs").as_deref() != Some("0") {
        return Some("this test runs with NoNewPrivs already, which no child of it can lose");
    }
    // SAFETY: geteuid cannot fail.
    if unsafe { libc::geteuid() } == 0 {
        return Some("as root, serve forks no helper");
    }
    None
}

/// The remote command that reports the session's facts: its own and
/// serve's NoNewPrivs, its ignored signals, the process groups and sessions
/// of serve and of its parent, its parent's descriptors, the inodes of the
/// unix sockets of its network namespace, and whether its parent outlives a
/// hangup, a Ctrl-C and a stop; then it ends with 5.
fn report(pid_file: &std::path::Path) -> String {
    let pid = format!("$(cat '{}')", pid_file.display());
    format!(
        "printf 'SELF %s\\n' \"$(grep '^NoNewPrivs' /proc/self/status)\"; \
         printf 'IGNORED %s\\n' \"$(grep '^SigIgn' /proc/self/status)\"; \
         printf 'SERVESTAT %s\\n' \"$(cat /proc/{pid}/stat)\"; \
         printf 'PARENTSTAT %s\\n' \"$(cat /proc/$PPID/stat)\"; \
         printf 'SERVE %s\\n' \"$(grep '^NoNewPrivs' /proc/{pid}/status)\"; \
         printf 'PARENT %s\\n' \"$PPID\"; \
         printf 'PARENTNNP %s\\n' \"$(grep '^NoNewPrivs' /proc/$PPID/status)\"; \
         for f in /proc/$PPID/fd/*; do printf 'FD %s %s\\n' \"${{f##*/}}\" \"$(readlink \"$f\")\"; done; \
         while read -r a b c d e f inode rest; do printf 'UNIX %s\\n' \"$inode\"; done < /proc/$PPID/net/unix; \
         kill -HUP $PPID; kill -INT $PPID; kill -TERM $PPID; sleep 1; \
         kill -0 $PPID && echo HELPER-ALIVE; exit 5"
    )
}

#[test]
fn a_command_runs_with_no_new_privs_off_while_serve_keeps_it_on() {
    if let Some(why) = why_not() {
        eprintln!("did not run: {why}");
        return;
    }
    let dir = scratch("privsep");
    keygen(&dir.0, &dir.0.join("id"));
    let proxy = wrapped_serve_with(&dir.0, &format!("{SH} --privsep require"));
    let remote = report(&dir.0.join("serve.pid"));
    let cmd = openssh_proxy(&dir.0, &dir.0.join("id"), "accept-new", &proxy, &[], &[&remote]);
    let (code, out, err) = run(cmd, Some(Vec::new()));
    let out = String::from_utf8_lossy(&out).into_owned();
    // The helper told the status after the signals: it outlived them.
    assert_eq!(code, Some(5), "the session ran, and its status came: {out}\n{err}");
    assert!(out.lines().any(|l| l == "HELPER-ALIVE"), "the helper outlived HUP, INT and TERM: {out}");
    assert!(err.contains("podssh serve: privsep_mode exec-helper: "), "serve says its mode: {err}");
    // Not 32 to 34: those are the C library's own, whose calls refuse to change them. One that the
    // starter of this test ignored stays so.
    let ignored = tagged(&out, "IGNORED").and_then(|line| value(line, "SigIgn")).expect("its signals");
    let ignored = u64::from_str_radix(&ignored, 16).expect("a mask");
    assert_eq!(ignored & !(0b111 << 31), 0, "no signal ignored: {out}");
    // (pgrp, session) of serve and of the helper, after the command's name.
    let ids = |tag: &str| {
        let stat = tagged(&out, tag).unwrap_or_default();
        let fields = stat.rsplit_once(')').map(|(_, r)| r.split_whitespace().map(str::to_string).collect());
        let rest: Vec<String> = fields.unwrap_or_default();
        (rest.get(2).cloned(), rest.get(3).cloned())
    };
    let (serve_group, _) = ids("SERVESTAT");
    let (helper_group, helper_session) = ids("PARENTSTAT");
    let self_line = tagged(&out, "SELF").unwrap_or_default();
    assert_eq!(value(self_line, "NoNewPrivs").as_deref(), Some("0"), "the session's own: {out}");
    let serve_line = tagged(&out, "SERVE").unwrap_or_default();
    assert_eq!(value(serve_line, "NoNewPrivs").as_deref(), Some("1"), "serve's, which listens: {out}");
    let parent = tagged(&out, "PARENT").unwrap_or_default();
    assert_eq!(helper_session.as_deref(), Some(parent), "the helper leads its own session: {out}");
    assert!(serve_group.is_some() && helper_group != serve_group, "a signal of serve's group misses it: {out}");
    assert!(err.contains(&format!("a helper (pid {parent})")), "the session's parent is the helper {parent}: {err}");
    let parent_line = tagged(&out, "PARENTNNP").unwrap_or_default();
    assert_eq!(value(parent_line, "NoNewPrivs").as_deref(), Some("0"), "the helper's own: {out}");
    // The helper's descriptors: the null device on 0 to 2; else unix
    // sockets (its own, and the replies of its children) and pidfds.
    let unix: Vec<String> = out.lines().filter_map(|l| l.strip_prefix("UNIX ")).map(str::to_string).collect();
    let fds: Vec<(&str, &str)> =
        out.lines().filter_map(|l| l.strip_prefix("FD ")).filter_map(|l| l.split_once(' ')).collect();
    assert!(fds.len() >= 4, "the helper's descriptors were read: {out}");
    for (fd, target) in &fds {
        match *fd {
            "0" | "1" | "2" => assert_eq!(*target, "/dev/null", "fd {fd} of the helper: {out}"),
            _ => {
                let inode = target.strip_prefix("socket:[").and_then(|t| t.strip_suffix(']'));
                let a_unix_socket = inode.is_some_and(|i| unix.iter().any(|u| u == i));
                assert!(
                    a_unix_socket || target.contains("pidfd"),
                    "fd {fd} of the helper is {target}: neither a unix socket nor a pidfd: {out}"
                );
            }
        }
    }
}

#[test]
fn a_shell_on_a_pty_runs_with_no_new_privs_off() {
    if let Some(why) = why_not() {
        eprintln!("did not run: {why}");
        return;
    }
    if std::fs::OpenOptions::new().read(true).write(true).open("/dev/ptmx").is_err() {
        eprintln!("did not run: no pty opens here");
        return;
    }
    let dir = scratch("privsep-pty");
    keygen(&dir.0, &dir.0.join("id"));
    let proxy = format!("{}{SH} --privsep require", serve_command(&dir.0, ""));
    let remote = "grep '^NoNewPrivs' /proc/self/status; exit 3";
    let cmd = openssh_proxy(&dir.0, &dir.0.join("id"), "accept-new", &proxy, &["-tt"], &[remote]);
    let (code, out, err) = run(cmd, Some(Vec::new()));
    let out = String::from_utf8_lossy(&out).into_owned();
    assert_eq!(code, Some(3), "the session ran on a pty: {out}\n{err}");
    assert_eq!(value(&out, "NoNewPrivs").as_deref(), Some("0"), "on a pty, by the helper: {out:?}\n{err}");
}

// One table: each mode that keeps NoNewPrivs on the session says so, and
// forks no helper; with no flag the helper runs, as `auto` (T-1227).
#[test]
fn each_confined_mode_keeps_no_new_privs_and_says_its_mode() {
    if !have_openssh() {
        eprintln!("did not run: no OpenSSH client here");
        return;
    }
    #[rustfmt::skip]
    let cases: [(&str, Option<i32>, Option<&str>, &str); 2] = [
        (" --privsep no", Some(0), Some("1"), "podssh serve: privsep_mode confined: each session keeps NoNewPrivs"),
        (" --no-shell", None, None, "podssh serve: privsep_mode confined-no-shell: "),
    ];
    for (flags, code, nnp, says) in cases {
        let dir = scratch("privsep-confined");
        keygen(&dir.0, &dir.0.join("id"));
        let serve = if flags == " --no-shell" { flags.to_string() } else { format!("{SH}{flags}") };
        let proxy = serve_command(&dir.0, &serve);
        let remote = "grep '^NoNewPrivs' /proc/self/status";
        let cmd = openssh_proxy(&dir.0, &dir.0.join("id"), "accept-new", &proxy, &[], &[remote]);
        let (got, out, err) = run(cmd, Some(Vec::new()));
        let out = String::from_utf8_lossy(&out).into_owned();
        assert!(err.contains(says), "{flags}: {err}");
        assert!(!err.contains("exec-helper"), "{flags}: no helper: {err}");
        match code {
            Some(code) => assert_eq!(got, Some(code), "{flags}: {out}\n{err}"),
            None => assert_ne!(got, Some(0), "{flags}: the command is refused: {err}"),
        }
        assert_eq!(value(&out, "NoNewPrivs").as_deref(), nnp, "{flags}: {out}");
    }
}

/// With no `--privsep`, the default is `auto`: the session reads
/// `NoNewPrivs: 0` where a helper can start, and `1` with the mode said
/// where none can (root, or NoNewPrivs already).
#[test]
fn no_flag_runs_the_helper_as_auto_does() {
    if !have_openssh() {
        eprintln!("did not run: no OpenSSH client here");
        return;
    }
    let dir = scratch("privsep-default");
    keygen(&dir.0, &dir.0.join("id"));
    let proxy = serve_command(&dir.0, SH);
    let remote = "grep '^NoNewPrivs' /proc/self/status";
    let cmd = openssh_proxy(&dir.0, &dir.0.join("id"), "accept-new", &proxy, &[], &[remote]);
    let (code, out, err) = run(cmd, Some(Vec::new()));
    let out = String::from_utf8_lossy(&out).into_owned();
    assert_eq!(code, Some(0), "{out}\n{err}");
    let (mode, nnp) = match why_not() {
        None => ("privsep_mode exec-helper: ", "0"),
        Some(_) => ("privsep_mode confined: no helper (", "1"),
    };
    assert!(err.contains(mode), "{err}");
    assert_eq!(value(&out, "NoNewPrivs").as_deref(), Some(nnp), "{out}");
}

/// A serve that starts with NoNewPrivs (as under a unit's
/// NoNewPrivileges=yes) cannot give a child less: under `--privsep auto`
/// it serves on with each session confined, said; `--privsep require`
/// refuses that start (78).
#[test]
fn a_serve_that_starts_with_no_new_privs_serves_on_confined_unless_required() {
    if !have_openssh() {
        eprintln!("did not run: no OpenSSH client here");
        return;
    }
    // SAFETY: geteuid cannot fail.
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("did not run: as root, serve forks no helper for another reason first");
        return;
    }
    let setpriv = Command::new("setpriv").arg("--version").stdin(Stdio::null()).output();
    if !setpriv.is_ok_and(|o| o.status.success()) {
        eprintln!("did not run: no setpriv here");
        return;
    }
    let dir = scratch("privsep-nnp");
    keygen(&dir.0, &dir.0.join("id"));
    let remote = "grep '^NoNewPrivs' /proc/self/status";
    let proxy = format!("setpriv --no-new-privs {}", serve_command(&dir.0, &format!("{SH} --privsep auto")));
    let cmd = openssh_proxy(&dir.0, &dir.0.join("id"), "accept-new", &proxy, &[], &[remote]);
    let (code, out, err) = run(cmd, Some(Vec::new()));
    let out = String::from_utf8_lossy(&out).into_owned();
    assert_eq!(code, Some(0), "serve served on: {out}\n{err}");
    let says = "podssh serve: privsep_mode confined: no helper (this process started with NoNewPrivs";
    assert!(err.contains(says), "{err}");
    assert_eq!(value(&out, "NoNewPrivs").as_deref(), Some("1"), "{out}");

    let proxy = format!("setpriv --no-new-privs {}", serve_command(&dir.0, &format!("{SH} --privsep require")));
    let wrapper = dir.0.join("serve.sh");
    // The shell outlives OpenSSH's SIGHUP at its end, to write the status.
    let script = format!("#!/bin/sh\ntrap '' HUP\n{proxy}\necho $? > '{}'\n", dir.0.join("serve.status").display());
    std::fs::write(&wrapper, script).unwrap();
    let proxy = format!("sh '{}'", wrapper.display());
    let cmd = openssh_proxy(&dir.0, &dir.0.join("id"), "accept-new", &proxy, &[], &[remote]);
    let (code, _, err) = run(cmd, Some(Vec::new()));
    assert_ne!(code, Some(0), "no session: {err}");
    assert!(err.contains("podssh serve: --privsep require: no helper: this process started with NoNewPrivs"), "{err}");
    assert_eq!(number_in(&dir.0.join("serve.status")), 78, "serve's own exit code: {err}");
}
