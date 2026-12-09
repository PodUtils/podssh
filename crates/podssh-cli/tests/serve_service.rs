//! `podssh serve NAME` as a service (T-1076, GitHub #371), as processes:
//! the unit that `--install` writes names its file of variables, and a
//! system unit names USER's runtime directory by the number; the flags of a
//! service that go with no other are refused with 64; `serve reload NAME`
//! with no serve that runs is 69. Through OpenSSH's client, serve under
//! `--reap` keeps each session's own code, and an orphan of a session comes
//! to the reaper and is reaped; as PID 1 of a namespace (`unshare`), the
//! same with no flag. Through the stand-in relay, `--detach --restart`
//! starts serve NAME again after a kill, `serve reload NAME` reaches each
//! run, and `podssh detached stop` ends the loop. Unix's; a test whose
//! tools are not here says that it did not run.

#![cfg(unix)]

mod serve_kit;
mod ssh_harness;
mod throughput_harness;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serve_kit::{keygen, podssh_env, scratch, BIN};

/// `podssh ARGS` in the scratch `home`: its code, stdout and stderr.
fn podssh(home: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let mut cmd = Command::new(BIN);
    cmd.args(args).stdin(Stdio::null());
    podssh_env(&mut cmd, home);
    cmd.env("PODSSH_OFFLINE", "1");
    let out = cmd.output().expect("podssh runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The number after `word` in `text`.
fn number_after(text: &str, word: &str) -> Option<i32> {
    let at = text.find(word)? + word.len();
    text[at..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

#[test]
fn the_flags_of_a_service_that_go_with_no_other_are_refused_and_a_reload_finds_no_run() {
    let home = scratch("t1076-flags");
    let refused: &[(&[&str], i32, &str)] = &[
        (&["serve", "lab", "--restart"], 64, "give --detach too"),
        (&["serve", "lab", "--detach-name", "x"], 64, "give --detach too"),
        (&["serve", "--stdio", "--detach"], 64, "--stdio runs in the foreground"),
        (&["serve", "lab", "--detach", "--reap"], 64, "--detach and --reap"),
        (&["serve", "lab", "--detach", "--install"], 64, "--detach sends"),
        (&["serve", "lab", "--install", "--uninstall"], 64, "give one"),
        (&["serve", "lab", "--install", "--env-file", "x"], 64, "--env-file is the file"),
        (&["serve", "lab", "--system"], 64, "--system goes with"),
        (&["serve", "--stdio", "--install"], 64, "--install with --stdio"),
        (&["serve", "lab", "--print-unit", "--detach"], 64, "--print-unit with --detach"),
        (&["serve", "lab", "--print-unit", "--install"], 64, "--print-unit"),
        (&["serve", "lab", "extra"], 64, "after NAME"),
        (&["serve", "reload"], 64, "needs NAME"),
        (&["serve", "reload", "lab"], 69, "no serve lab runs"),
    ];
    for (args, code, says) in refused {
        let (rc, out, err) = podssh(&home.0, args);
        assert_eq!(rc, Some(*code), "{args:?}: {err}");
        assert!(err.contains(says), "{args:?}: {err}");
        assert!(out.is_empty(), "{args:?}: {out}");
    }
}

#[test]
fn the_unit_of_serve_names_its_file_of_variables_and_a_system_unit_the_runtime_directory() {
    let home = scratch("t1076-unit");
    // A unit of this user's is printed where its install would be (T-1107):
    // a pair named by --pair-file is one road, which the unit names alone.
    let args = ["serve", "lab", "--authorized-keys", "keys", "--privsep", "auto", "--pair-file", "p", "--print-unit"];
    let (rc, out, err) = podssh(&home.0, &args);
    assert_eq!(rc, Some(0), "{err}");
    let exec = out.lines().find(|l| l.starts_with("ExecStart=")).unwrap_or_else(|| panic!("{out}"));
    assert!(exec.contains(" serve lab --authorized-keys /") && exec.contains(" --privsep auto"), "{exec}");
    assert!(exec.contains(" --env-file ") && exec.ends_with("serve-lab.env"), "{exec}");
    // T-1074's flag goes in only when given.
    let (_, plain, _) = podssh(&home.0, &["serve", "lab", "--pair-file", "p", "--print-unit"]);
    assert!(plain.contains("ExecStart="), "{plain}");
    assert!(!plain.contains("--privsep"), "{plain}");

    // A system unit of a user of /etc/passwd other than root.
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let found = passwd.lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|f| {
        f.len() >= 7
            && f[0] == "nobody"
            && f[2] != "0"
            && f[5].bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
    });
    let Some(fields) = found else {
        eprintln!("did not run: /etc/passwd has no nobody whose home a unit holds");
        return;
    };
    let args = ["serve", "lab", "--print-unit", "--system", "--run-as", "nobody"];
    let (rc, out, err) = podssh(&home.0, &args);
    assert_eq!(rc, Some(0), "{err}");
    // macOS writes its nobody as -2, which the C library reads as 4294967294.
    let uid: i64 = fields[2].parse().expect("a uid");
    let uid = if uid < 0 { uid as i32 as u32 } else { uid as u32 };
    let runtime = format!("Environment=\"XDG_RUNTIME_DIR=/run/user/{uid}\"");
    assert!(out.lines().any(|l| l == runtime), "{runtime}: {out}");
    assert!(!out.contains("%U") && !out.contains("%u"), "no specifier names the user: {out}");
    assert!(out.contains(" --env-file /var/lib/pod-agent-serve-lab/serve-lab.env"), "{out}");
}

/// The ProxyCommand of serve under its reaper (`--reap`), with the reaper's
/// pid in `serve.pid` and its code in `serve.status`.
fn reaped_serve(home: &Path) -> String {
    serve_kit::wrapped_serve_with(home, " --reap")
}

/// A session that starts an orphan, says the orphan's parent, waits until
/// the orphan ended, says whether it is still there (a zombie that nobody
/// reaped), and exits 7.
fn orphan_command(home: &Path) -> String {
    let file = home.join("orphan.pid").display().to_string();
    format!(
        "(sleep 1 </dev/null >/dev/null 2>&1 & echo $! > '{file}'); P=$(cat '{file}'); \
         sed -n 's/^PPid:[[:space:]]*//p' /proc/$P/status; sleep 4; \
         if [ -e /proc/$P/stat ]; then echo LEFT; else echo GONE; fi; exit 7"
    )
}

#[cfg(target_os = "linux")]
#[test]
fn under_reap_a_session_keeps_its_code_and_its_orphan_is_reaped() {
    if !serve_kit::have_openssh() {
        eprintln!("did not run: no OpenSSH client here");
        return;
    }
    let home = scratch("t1076-reap");
    keygen(&home.0, &home.0.join("id"));
    let proxy = reaped_serve(&home.0);
    let cmd =
        serve_kit::openssh_proxy(&home.0, &home.0.join("id"), "accept-new", &proxy, &[], &[&orphan_command(&home.0)]);
    let (code, out, err) = serve_kit::run(cmd, Some(Vec::new()));
    let out = String::from_utf8_lossy(&out).into_owned();
    // serve read its session's code itself: the reaper took no status of it.
    assert_eq!(code, Some(7), "{err}\n{out}");
    let reaper = serve_kit::number_in(&home.0.join("serve.pid"));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.first().copied(), Some(reaper.to_string().as_str()), "the orphan's parent is the reaper: {out}");
    assert_eq!(lines.last().copied(), Some("GONE"), "the reaper reaped the orphan: {out}");
    // The reaper exits with serve's code: 0, the client left.
    assert_eq!(serve_kit::number_in(&home.0.join("serve.status")), 0, "{err}");
}

#[cfg(target_os = "linux")]
#[test]
fn as_pid_1_serve_reaps_with_no_flag() {
    let unshare = ["--user", "--map-root-user", "--pid", "--fork", "--mount-proc"];
    let probe = Command::new("unshare").args(unshare).arg("true").stdin(Stdio::null()).output();
    if !probe.is_ok_and(|o| o.status.success()) || !serve_kit::have_openssh() {
        eprintln!("did not run: no unshare of a user and a PID namespace, or no OpenSSH client, here");
        return;
    }
    let home = scratch("t1076-pid1");
    keygen(&home.0, &home.0.join("id"));
    let proxy = format!("unshare {} {}", unshare.join(" "), serve_kit::serve_command(&home.0, ""));
    let cmd =
        serve_kit::openssh_proxy(&home.0, &home.0.join("id"), "accept-new", &proxy, &[], &[&orphan_command(&home.0)]);
    let (code, out, err) = serve_kit::run(cmd, Some(Vec::new()));
    let out = String::from_utf8_lossy(&out).into_owned();
    assert_eq!(code, Some(7), "{err}\n{out}");
    let lines: Vec<&str> = out.lines().collect();
    // In the namespace, the orphan's parent is PID 1: serve's reaper.
    assert_eq!(lines.first().copied(), Some("1"), "{out}");
    assert_eq!(lines.last().copied(), Some("GONE"), "{out}");
    assert!(err.contains("the reaper, PID 1"), "{err}");
}

/// The parent's run of `--detach` to its end, within a minute.
fn within(cmd: &mut Command) -> std::process::Output {
    let mut child = cmd.spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the parent of --detach did not return within 60 s");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

/// Whether a process of this pid lives (a zombie counts until it is reaped).
fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 checks for the process and sends nothing.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// The text of `log` once it holds `needle` after `after`, within `limit`.
fn log_with(log: &Path, after: &str, needle: &str, limit: Duration) -> String {
    let deadline = Instant::now() + limit;
    loop {
        let text = std::fs::read_to_string(log).unwrap_or_default();
        if text.find(after).is_some_and(|at| text[at..].contains(needle)) {
            return text;
        }
        assert!(Instant::now() < deadline, "no {needle:?} after {after:?} in the log: {text}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_detached_serve_comes_back_after_a_kill_takes_each_reload_and_stops() {
    use throughput_harness::{Cell, Session};
    let s = Session::start("t1076-detach");
    let cell = match Cell::fake_relay_mode(&s, "normal", "the stand-in relay") {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return;
        }
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (relay, ca) = (at("--relay-host"), at("--ca-file"));
    let command = |args: &[&str]| {
        let words: Vec<String> = args.iter().map(|w| w.to_string()).collect();
        let mut cmd = s.stand_in(&words, &ca);
        cmd.env("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1").env("PODSSH_LAST_RESORT", "no");
        cmd.stdin(Stdio::null());
        cmd
    };
    let out = command(&["relay", "pair", "lab", "--relay-host", &relay]).output().unwrap();
    assert!(out.status.success(), "podssh relay pair: {}", String::from_utf8_lossy(&out.stderr));
    s.revoke_later("lab");
    let public = std::fs::read_to_string(s.home.join("host_key.pub")).unwrap();
    let file = s.home.join("authorized_keys");
    std::fs::write(&file, public).unwrap();
    let shown = file.display().to_string();

    let serve = ["serve", "lab", "--authorized-keys", &shown, "--shell", "/bin/sh"];
    let mut args = serve.to_vec();
    args.extend(["--detach", "--restart", "--detach-name", "t1076"]);
    let out = within(command(&args).stdout(Stdio::piped()).stderr(Stdio::piped()));
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(0), "{err}");
    let supervisor = number_after(&err, "in the background, pid ").expect("the parent names the supervisor");
    let first = number_after(&err, "which restarts the run of pid ").expect("and the run");
    let log = err.split("its log ").nth(1).and_then(|l| l.lines().next()).map(|l| std::path::PathBuf::from(l.trim()));
    let log = log.expect("the parent names the log");
    struct Ends(Vec<i32>);
    impl Drop for Ends {
        fn drop(&mut self) {
            for pid in &self.0 {
                // SAFETY: a signal to the test's own detached processes.
                unsafe { libc::kill(*pid, libc::SIGKILL) };
            }
        }
    }
    let mut ends = Ends(vec![supervisor, first]);

    // A reload reaches the run that serves, by its lock.
    let reload = |pid: i32, after: &str| {
        let out = command(&["serve", "reload", "lab"]).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(0), "{said}");
        assert!(said.contains(&format!("SIGHUP sent to serve lab, pid {pid}")), "{said}");
        log_with(&log, after, "SIGHUP: the authorized keys read again", Duration::from_secs(20));
    };
    reload(first, "podssh");

    // A run that ends with no code of a refusal is started again.
    // SAFETY: a signal to the test's own detached serve.
    unsafe { libc::kill(first, libc::SIGKILL) };
    let text = log_with(&log, "run 2 started, pid ", "online", Duration::from_secs(60));
    assert!(text.contains("the run ended (signal 9); starting it again in "), "{text}");
    let second = number_after(&text, "run 2 started, pid ").expect("the log names the new run");
    ends.0.push(second);
    reload(second, "run 2 started");
    assert!(alive(supervisor), "the supervisor goes on");

    // A stop ends the loop: the supervisor and its run.
    let out = command(&["detached", "stop", "t1076"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let deadline = Instant::now() + Duration::from_secs(20);
    while alive(second) || alive(supervisor) {
        assert!(Instant::now() < deadline, "a stop ends serve and its supervisor within 20 s");
        std::thread::sleep(Duration::from_millis(100));
    }
    let out = command(&["serve", "reload", "lab"]).output().unwrap();
    assert_eq!(out.status.code(), Some(69), "no serve lab runs after the stop");
}
