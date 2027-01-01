//! A mux of a home whose way to its machine is a program (T-1292, #462), as
//! processes, against OpenSSH's sshd: a command, a handle of another login,
//! and that no program stays when its connection or its mux ends, also by a
//! SIGKILL. Where a host has no sshd each test says so and passes.
#![cfg(unix)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;
#[allow(dead_code)]
#[path = "mux_engine/way.rs"]
mod way;

use kit::{kit, lives, ran, text, until};
use way::{pids, row, start, start_words, way};

#[test]
fn a_command_runs_over_a_program_that_copies_bytes() {
    let Some(k) = kit("way", "") else { return };
    let way = way(&k, "echo 'a word on stderr' >&2");
    let out = start(&k, &way, &[]);
    assert_eq!(out.status.code(), Some(0), "start: {}", text(&out.stderr));
    assert!(text(&out.stderr).contains("a word on stderr"), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(k.dir.join("machine")).unwrap(), k.host);
    for _ in 0..3 {
        let out = k.exec(&[&k.host, "cat; exit 4"], b"in");
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(4), "in".into()), "{}", text(&out.stderr));
    }
    let program = pids(&k);
    assert!(program.len() == 1 && lives(program[0]), "one login for each command: {program:?}");

    // The same start again is no second mux; another login has no use of the
    // handle, and its code never says that a command may have run.
    assert_eq!(start(&k, &way, &[]).status.code(), Some(0));
    for words in [&["check"][..], &["stop"], &["connect"], &["exec", "-n"]] {
        let command: &[&str] = if words[0] == "exec" { &["true"] } else { &[] };
        let words = [words, &["--mux-key", &k.host, "other.example"], command].concat();
        let out = ran(k.mux(&words), b"");
        assert_eq!(out.status.code(), Some(78), "{words:?}: {}", text(&out.stderr));
        assert!(text(&out.stderr).contains("do not match"), "{words:?}: {}", text(&out.stderr));
    }
    let out = start(&k, &way, &["-o", "Port=2222"]);
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(78), String::new()), "{}", text(&out.stderr));
    let out = ran(k.mux(&["list"]), b"");
    assert!(text(&out.stdout).starts_with(&format!("{}\trunning\t", k.host)), "{}", text(&out.stdout));

    let out = ran(k.mux(&["stop", &k.host]), b"");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    until("the program ends with its mux", || !lives(program[0]));
}

/// The system ends the program of a mux that was killed; the program here
/// ignores the end of its input, as one that hangs does.
#[cfg(target_os = "linux")]
#[test]
fn a_killed_mux_leaves_no_program() {
    let Some(k) = kit("killed", "") else { return };
    let way = way(&k, "");
    let out = start(&k, &way, &[]);
    assert_eq!(out.status.code(), Some(0), "start: {}", text(&out.stderr));
    let (mux, program) = (k.pid(), pids(&k)[0]);
    // SAFETY: signals to this test's own two processes. The program is
    // stopped, so that only a SIGKILL ends it.
    unsafe {
        assert_eq!(libc::kill(program, libc::SIGSTOP), 0);
        assert_eq!(libc::kill(mux, libc::SIGKILL), 0);
    }
    until("the program ends with a killed mux", || !lives(program));
}

/// A program that says that something must change first ends the first start
/// with its own code and its last line, and leaves nothing.
#[test]
fn a_refusal_of_the_program_ends_the_start_with_its_code() {
    let Some(k) = kit("refused", "") else { return };
    for (before, code, reason) in [
        (Some("echo one >&2; echo 'sign in again' >&2; exit 77"), 77, "before an SSH server answered: sign in again"),
        (Some("echo 'no such lease' >&2; exit 78"), 78, "before an SSH server answered: no such lease"),
        (None, 78, "helper: the program of ProxyCommand did not start"),
    ] {
        let way = match before {
            Some(before) => way(&k, before),
            None => "ProxyCommand=exec:/no/such/helper --token=x".into(),
        };
        let out = start(&k, &way, &[]);
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{said}");
        assert!(said.contains(reason) && !said.contains("--token"), "{said}");
        assert_eq!(ran(k.mux(&["check", &k.host]), b"").status.code(), Some(69));
    }
    assert!(pids(&k).iter().all(|pid| !lives(*pid)), "{:?}", pids(&k));
}

/// 75 is a machine that is away: the mux tries again until the program
/// works, says the reason once, and has its words in the status. A program
/// that is lost is replaced, and a dial that is given up ends its program at
/// once, with what it started; there is never more than one.
#[test]
fn a_program_that_says_later_is_tried_again() {
    let Some(k) = kit("later", "MaxStartups 100\n") else { return };
    let (open, hang) = (k.dir.join("open"), k.dir.join("hang"));
    let way = way(
        &k,
        &format!(
            "[ -e {} ] || {{ echo 'the pool is full' >&2; exit 75; }}\n\
             [ -e {} ] && {{ echo 'still dialing' >&2; sleep 600 & echo $! >>{}/pids; wait; }}",
            open.display(),
            hang.display(),
            k.dir.display()
        ),
    );
    let words = start_words(&k, &way, &["--mux-key", &k.host]);
    let first = k.mux(&words.iter().map(String::as_str).collect::<Vec<_>>()).spawn().unwrap();
    until("three tries failed", || row(&k)["failed_tries"].as_u64() >= Some(3));
    let now = row(&k);
    assert_eq!((&now["waiting_reason"], &now["dial_exit_code"]), (&"the pool is full".into(), &75.into()), "{now}");
    assert_eq!((&now["reason_code"], &now["connected"]), (&"dial_failed".into(), &false.into()), "{now}");
    std::fs::write(&open, "").unwrap();
    let out = kit::waited(first, "start");
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{said}");
    // As it came, and in the one line of the failure.
    assert_eq!(said.matches("the pool is full").count(), 2, "{said}");

    // The program dies: the next command runs over another one.
    let lost = *pids(&k).last().unwrap();
    // SAFETY: a signal to this test's own program.
    assert_eq!(unsafe { libc::kill(lost, libc::SIGKILL) }, 0);
    let out = k.exec(&["-n", &k.host, "echo back"], b"");
    assert_eq!(text(&out.stdout), "back\n", "{}", text(&out.stderr));
    let alive = || pids(&k).into_iter().filter(|pid| lives(*pid)).collect::<Vec<_>>();
    let second = alive();
    assert!(second.len() == 1 && second[0] != lost, "{second:?}");

    // Away again: a command that waits says why, in the program's words.
    std::fs::remove_file(&open).unwrap();
    // SAFETY: as above.
    assert_eq!(unsafe { libc::kill(second[0], libc::SIGKILL) }, 0);
    until("the loss is seen", || row(&k)["dial_exit_code"] == 75);
    let out = k.exec(&["-n", "-o", "ConnectTimeout=3", &k.host, "true"], b"");
    assert_eq!(out.status.code(), Some(75), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("the pool is full"), "{}", text(&out.stderr));

    // A dial that hangs is one program and its child; the end of the mux ends
    // both.
    std::fs::write(&hang, "").unwrap();
    std::fs::write(&open, "").unwrap();
    until("the program dials", || alive().len() == 2);
    assert_eq!(ran(k.mux(&["stop", &k.host]), b"").status.code(), Some(0));
    until("a dial that is given up leaves nothing", || alive().is_empty());
}

/// The server ends the connection behind the program, which itself lives on
/// while its input is open: the end reaches the mux, and the next command
/// runs over another program.
#[test]
fn an_end_behind_the_program_is_seen() {
    let Some(k) = kit("behind", "MaxStartups 100\n") else { return };
    let way = way(&k, "");
    let out = start(&k, &way, &[]);
    assert_eq!(out.status.code(), Some(0), "start: {}", text(&out.stderr));
    for round in 1..=3 {
        let sshd: i32 = text(&k.exec(&["-n", &k.host, "echo $PPID"], b"").stdout).trim().parse().unwrap();
        // SAFETY: a signal to a process of this test's own sshd.
        assert_eq!(unsafe { libc::kill(sshd, libc::SIGKILL) }, 0);
        until("the loss is seen", || row(&k)["drops"] == round);
        let out = k.exec(&["-n", &k.host, "echo back"], b"");
        assert_eq!(text(&out.stdout), "back\n", "round {round}: {}", text(&out.stderr));
    }
    until("one program is left", || pids(&k).iter().filter(|pid| lives(**pid)).count() == 1);
}

/// A program that never answers ends at the limit of a dial, and is tried
/// again: its last words are the reason.
#[test]
fn a_program_that_never_answers_ends_at_the_limit() {
    let Some(k) = kit("never", "") else { return };
    let way = way(&k, "echo 'still dialing' >&2; exec sleep 600");
    let words = start_words(&k, &way, &["--mux-key", &k.host, "-o", "ConnectTimeout=1"]);
    let first = k.mux(&words.iter().map(String::as_str).collect::<Vec<_>>()).spawn().unwrap();
    until("two tries failed", || row(&k)["failed_tries"].as_u64() >= Some(2));
    let now = row(&k);
    let why = now["waiting_reason"].as_str().unwrap_or_default();
    assert!(why.contains("no SSH server answered") && why.ends_with("within 1 s: still dialing"), "{now}");
    assert_eq!(now["reason_code"], "dial_timeout", "{now}");
    assert_eq!(now["dial_exit_code"], serde_json::Value::Null, "{now}");
    let all = pids(&k);
    assert!(all.iter().filter(|pid| lives(**pid)).count() <= 1, "one dial at a time: {all:?}");
    assert_eq!(ran(k.mux(&["stop", &k.host]), b"").status.code(), Some(0));
    let _ = kit::waited(first, "start");
    until("no program stays", || pids(&k).iter().all(|pid| !lives(*pid)));
}
