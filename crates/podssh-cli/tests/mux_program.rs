//! A mux of a home whose way to its machine is a program (T-1292, #462), as
//! processes, against OpenSSH's sshd: a command, a handle of another login,
//! and that no program stays when its connection or its mux ends, also by a
//! SIGKILL. Where a host has no sshd each test says so and passes.
#![cfg(unix)]

mod cleanup;
#[allow(dead_code)]
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;

use std::process::Output;

use kit::{kit, ran, text, until, Kit};

/// A script that is the way: `before` runs first, then the bytes are copied.
/// Each run adds its pid to `pids`; the copy has the same pid.
fn way(k: &Kit, before: &str) -> String {
    let (dir, podssh, port) = (k.dir.display(), env!("CARGO_BIN_EXE_podssh"), k.port);
    let script = format!(
        "echo $$ >>{dir}/pids\nprintf %s \"${{PODSSH_MUX_MACHINE-none}}\" >{dir}/machine\n{before}\n\
         exec {podssh} pipe stdio tcp:127.0.0.1:{port}\n"
    );
    let path = k.dir.join("way.sh");
    std::fs::write(&path, script).unwrap();
    format!("ProxyCommand=exec:sh {}", path.display())
}

fn start_words(k: &Kit, way: &str, more: &[&str]) -> Vec<String> {
    let key = std::fs::read_to_string(k.dir.join("sshd_host_key.pub")).unwrap();
    std::fs::write(k.dir.join("pin"), format!("{} {key}", k.host)).unwrap();
    let mut words: Vec<String> = ["start", "-F", "none", "-i"].map(String::from).to_vec();
    words.push(k.dir.join("key").display().to_string());
    for option in [
        "BatchMode=yes".to_string(),
        "StrictHostKeyChecking=yes".into(),
        "GlobalKnownHostsFile=none".into(),
        format!("UserKnownHostsFile={}", k.dir.join("pin").display()),
        format!("HostKeyAlias={}", k.host),
        way.to_string(),
    ] {
        words.extend(["-o".to_string(), option]);
    }
    words.extend(more.iter().map(|w| w.to_string()));
    words.push(format!("{}@machine.example", live_harness::this_user()));
    words
}

/// `start` over `way`, its handle the kit's host.
fn start(k: &Kit, way: &str, more: &[&str]) -> Output {
    let words = start_words(k, way, &[&["--mux-key", &k.host][..], more].concat());
    ran(k.mux(&words.iter().map(String::as_str).collect::<Vec<_>>()), b"")
}

fn pids(k: &Kit) -> Vec<i32> {
    let text = std::fs::read_to_string(k.dir.join("pids")).unwrap_or_default();
    text.lines().map(|pid| pid.parse().unwrap()).collect()
}

fn lives(pid: i32) -> bool {
    // SAFETY: signal 0 asks only whether the pid is there.
    unsafe { libc::kill(pid, 0) == 0 }
}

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
    for words in [&["check"][..], &["stop"], &["exec", "-n"]] {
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
