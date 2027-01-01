//! A mux of a home when something around it fails: a sign-in that ended, a
//! `start` that is given up, a result file that is old or cannot be written, a
//! mux that stands still, a way that moves no byte any more. Processes against
//! OpenSSH's sshd; where a host has none each test says so and passes.
#![cfg(unix)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;
#[allow(dead_code)]
#[path = "mux_engine/way.rs"]
mod way;

use std::process::{Child, Output};
use std::time::{Duration, Instant};

use kit::{kit, lives, object, ran, text, until, waited, Kit};
use way::{pids, row, start, start_words, way};

fn signal(pid: i32, signal: i32) {
    // SAFETY: a signal to a process that this test's own mux started.
    assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
}

fn begun(k: &Kit, way: &str, more: &[&str]) -> Child {
    let words = start_words(k, way, &[&["--mux-key", &k.host][..], more].concat());
    k.mux(&words.iter().map(String::as_str).collect::<Vec<_>>()).spawn().unwrap()
}

fn asked(k: &Kit, words: &[&str]) -> Output {
    ran(k.mux(words), b"")
}

/// The process of the mux, before its start has returned too.
fn mux(k: &Kit) -> i32 {
    until("the mux listens", || row(k)["pid"].is_u64());
    row(k)["pid"].as_u64().unwrap() as i32
}

/// The dial program ends with 77 or 78 while the mux runs: each command and
/// `check` give that code. Once it works again, a command or a `start` that
/// comes over 5 s after the last dial is enough, with no `stop`.
#[test]
fn a_new_sign_in_is_enough_for_a_mux_that_was_refused() {
    let Some(k) = kit("signin", "MaxStartups 100\n") else { return };
    let code = k.dir.join("code");
    let way = way(&k, &format!("[ -e {0} ] && {{ echo 'sign in again' >&2; exit $(cat {0}); }}", code.display()));
    assert_eq!(start(&k, &way, &[]).status.code(), Some(0));
    let pid = k.pid();
    for (gives, by) in [(77, "exec"), (78, "start")] {
        std::fs::write(&code, gives.to_string()).unwrap();
        signal(*pids(&k).last().unwrap(), libc::SIGKILL);
        until("the refusal", || row(&k)["state"] == "refused");
        let dials = pids(&k).len();
        // It comes at once: no dial for it.
        let out = k.exec(&["-n", &k.host, "true"], b"");
        assert_eq!(out.status.code(), Some(gives), "{}", text(&out.stderr));
        assert_eq!(pids(&k).len(), dials);
        let out = asked(&k, &["check", &k.host]);
        assert_eq!(out.status.code(), Some(gives), "{}", text(&out.stderr));
        assert!(text(&out.stdout).starts_with(&format!("refused\t{pid}\t")), "{}", text(&out.stdout));
        assert!(text(&out.stderr).contains("sign in again"), "{}", text(&out.stderr));
        // `start` has a dial of its own, whose end it gives.
        let out = start(&k, &way, &[]);
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(gives), String::new()), "{}", text(&out.stderr));
        assert_eq!(pids(&k).len(), dials + 1);

        std::fs::remove_file(&code).unwrap();
        if by == "exec" {
            std::thread::sleep(Duration::from_millis(5200));
            let out = k.exec(&["-n", &k.host, "echo back"], b"");
            assert_eq!(text(&out.stdout), "back\n", "{}", text(&out.stderr));
        } else {
            let out = start(&k, &way, &[]);
            assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
            assert!(text(&out.stderr).contains("runs already"), "{}", text(&out.stderr));
        }
        assert_eq!((k.pid(), pids(&k).len()), (pid, dials + 2));
    }
}

/// A `start` that is killed before its mux is ready leaves no mux and no
/// program, whether the machine answers or not; the one that waited behind it
/// makes a mux of its own and gives 0 only for one that stays.
#[test]
fn a_start_that_is_given_up_leaves_nothing() {
    let Some(k) = kit("givenup", "MaxStartups 100\n") else { return };
    for (before, second) in [("echo later >&2; exit 75", false), ("sleep 600", false), ("sleep 2", true)] {
        let way = way(&k, before);
        let _ = std::fs::remove_file(k.dir.join("pids"));
        let mut first = begun(&k, &way, &[]);
        until("it dials", || !pids(&k).is_empty());
        let given_up = mux(&k);
        let next = second.then(|| begun(&k, &way, &[]));
        first.kill().unwrap();
        first.wait().unwrap();
        let killed = Instant::now();
        until("its mux is gone", || !lives(given_up));
        assert!(killed.elapsed() < Duration::from_secs(3), "{before}: {:?}", killed.elapsed());
        let Some(next) = next else {
            until("no program is left", || pids(&k).iter().all(|pid| !lives(*pid)));
            assert_eq!(asked(&k, &["check", &k.host]).status.code(), Some(69), "{before}");
            continue;
        };
        let out = waited(next, "the second start");
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        std::thread::sleep(Duration::from_secs(2));
        let out = k.exec(&["-n", &k.host, "echo here"], b"");
        assert_eq!(text(&out.stdout), "here\n", "{}", text(&out.stderr));
        assert_ne!(k.pid(), given_up);
        let alive = pids(&k).iter().filter(|pid| lives(**pid)).count();
        assert_eq!(alive, 1, "the program of the first is gone");
    }
}

/// The run in the background is late, and its starter lives and reads nothing:
/// neither its words on stdout nor those on stderr can go, and it ends all the
/// same.
#[test]
fn a_starter_that_reads_nothing_does_not_hold_a_late_run() {
    let Some(k) = kit("unread", "") else { return };
    let words = start_words(&k, &way(&k, "sleep 600"), &["--wait", "1"]);
    let plain = k.mux(&words.iter().map(String::as_str).collect::<Vec<_>>());
    let (_unread, full) = std::io::pipe().unwrap();
    {
        use std::os::fd::AsRawFd;
        // SAFETY: a flag of this test's own pipe, set and taken back.
        let blocks = |on: bool| unsafe {
            let flags = libc::fcntl(full.as_raw_fd(), libc::F_GETFL);
            let flags = if on { flags & !libc::O_NONBLOCK } else { flags | libc::O_NONBLOCK };
            assert_eq!(libc::fcntl(full.as_raw_fd(), libc::F_SETFL, flags), 0);
        };
        blocks(false);
        while std::io::Write::write(&mut &full, b"x").is_ok() {}
        blocks(true);
    }
    let mut run = std::process::Command::new(plain.get_program());
    run.arg("--detach-child").args(plain.get_args()).current_dir(&k.dir);
    for (name, value) in plain.get_envs() {
        match value {
            Some(value) => run.env(name, value),
            None => run.env_remove(name),
        };
    }
    // Also where its first word comes before it dials: a home that cannot be.
    let mut early = std::process::Command::new(plain.get_program());
    early.args(["--detach-child", "mux", "start", "--wait", "1", "--home", "/dev/null/no", "box1"]);
    early.stdin(std::process::Stdio::null()).stdout(full.try_clone().unwrap()).stderr(full.try_clone().unwrap());
    run.stdin(std::process::Stdio::null()).stdout(full.try_clone().unwrap()).stderr(full);
    for (run, what) in [(&mut run, "the late run"), (&mut early, "the run that is refused")] {
        let begun = Instant::now();
        let out = waited(run.spawn().unwrap(), what);
        assert_eq!(out.status.code(), Some(75), "{what}");
        assert!(begun.elapsed() < Duration::from_secs(15), "{what}: {:?}", begun.elapsed());
    }
}

/// `start --wait` ends with 75 and the reason and leaves nothing; on a mux
/// that runs and has lost its machine it ends too, and leaves that one.
#[test]
fn a_start_has_a_limit_of_its_own() {
    let Some(k) = kit("wait", "MaxStartups 100\n") else { return };
    let shut = k.dir.join("shut");
    let way = way(&k, &format!("echo 'still dialing' >&2; [ -e {} ] && exec sleep 600", shut.display()));
    std::fs::write(&shut, "").unwrap();
    let begin = Instant::now();
    let out = start(&k, &way, &["--wait", "2"]);
    let (took, said) = (begin.elapsed(), text(&out.stderr));
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(75), String::new()), "{said}");
    assert!(took >= Duration::from_secs(2) && took < Duration::from_secs(5), "{took:?}");
    assert!(said.contains("within 2 s") && !said.contains("waits\n"), "{said}");
    until("no program is left", || pids(&k).iter().all(|pid| !lives(*pid)));
    assert_eq!(asked(&k, &["check", &k.host]).status.code(), Some(69));

    std::fs::remove_file(&shut).unwrap();
    assert_eq!(start(&k, &way, &["--wait", "30"]).status.code(), Some(0));
    let pid = k.pid();
    std::fs::write(&shut, "").unwrap();
    signal(*pids(&k).last().unwrap(), libc::SIGKILL);
    until("the loss is seen", || row(&k)["connected"] == false);
    let out = start(&k, &way, &["--wait", "2"]);
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(75), String::new()), "{}", text(&out.stderr));
    let out = asked(&k, &["check", &k.host]);
    assert_eq!(out.status.code(), Some(75), "{}", text(&out.stderr));
    assert!(text(&out.stdout).starts_with(&format!("connecting\t{pid}\t")), "{}", text(&out.stdout));
}

/// A command that waits for its machine when somebody stops the mux: nothing
/// ran, and the end says that no mux runs, not that the command may have.
#[test]
fn a_stop_ends_a_command_that_waits_as_not_sent() {
    let Some(k) = kit("stopwait", "MaxStartups 100\n") else { return };
    let (shut, mark, file) = (k.dir.join("shut"), k.dir.join("ran"), k.dir.join("r.json"));
    let way = way(&k, &format!("[ -e {} ] && exec sleep 600", shut.display()));
    assert_eq!(start(&k, &way, &[]).status.code(), Some(0));
    std::fs::write(&shut, "").unwrap();
    signal(*pids(&k).last().unwrap(), libc::SIGKILL);
    until("the loss is seen", || row(&k)["connected"] == false);
    let command = format!("touch {}", mark.display());
    let mut waits = k.mux(&["exec", "-n", "--result", file.to_str().unwrap(), &k.host, &command]).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(waits.try_wait().unwrap(), None, "it waits");
    assert_eq!(asked(&k, &["stop", &k.host]).status.code(), Some(0));
    let out = waited(waits, "the command that waits");
    let got = object(&file);
    assert_eq!(out.status.code(), Some(69), "{}", text(&out.stderr));
    assert_eq!(
        (&got["sent"], &got["reason_code"], &got["kind"]),
        (&false.into(), &"not_running".into(), &"refused".into()),
        "{got}"
    );
    assert!(!mark.exists());
}

/// The old object goes before anything is sent, a run that is refused writes
/// one, and a place that takes none ends the run before the send.
#[test]
fn a_result_file_is_never_an_old_one() {
    use std::os::unix::fs::PermissionsExt;
    let Some(k) = kit("oldfile", "") else { return };
    k.started(&[]);
    let (file, mark) = (k.dir.join("r.json"), k.dir.join("ran"));
    let path = file.to_str().unwrap();
    assert_eq!(k.exec(&["-n", "--result", path, &k.host, "true"], b"").status.code(), Some(0));
    assert_eq!(object(&file)["ok"], true);
    let slow = format!("touch {}; sleep 30", mark.display());
    let mut killed = k.mux(&["exec", "-n", "--result", path, &k.host, &slow]).spawn().unwrap();
    until("the command runs", || mark.exists());
    assert!(!file.exists(), "the old object, while the new command runs");
    killed.kill().unwrap();
    killed.wait().unwrap();
    assert!(!file.exists());

    // Refused by podssh mux, by the parser, and by the reading of a flag.
    for words in [&[k.host.as_str(), ""][..], &["--no-such", &k.host, "true"], &["--wait", "x", &k.host, "true"], &[]] {
        std::fs::write(&file, "old").unwrap();
        let out = k.exec(&[&["--result", path][..], words].concat(), b"");
        assert_eq!(out.status.code(), Some(64), "{words:?}: {}", text(&out.stderr));
        let got = object(&file);
        assert_eq!((&got["sent"], &got["kind"], &got["ok"]), (&false.into(), &"usage".into(), &false.into()), "{got}");
        assert!(got["error"].as_str().is_some_and(|why| !why.is_empty()), "{got}");
    }

    let shut = k.dir.join("shut");
    std::fs::create_dir_all(&shut).unwrap();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o500)).unwrap();
    std::fs::remove_file(&mark).unwrap();
    // Root writes there all the same.
    // SAFETY: geteuid cannot fail.
    if unsafe { libc::geteuid() } != 0 {
        let inside = shut.join("r.json");
        let command = format!("touch {}", mark.display());
        let out = k.exec(&["-n", "--result", inside.to_str().unwrap(), &k.host, &command], b"");
        assert_eq!(out.status.code(), Some(73), "{}", text(&out.stderr));
        assert!(!mark.exists(), "nothing was sent");
    }
}

/// A mux that stands still goes on when this goes, so that a test that fails
/// leaves none behind.
struct Stopped(i32);

impl Drop for Stopped {
    fn drop(&mut self) {
        // SAFETY: a signal to this test's own mux.
        unsafe { libc::kill(self.0, libc::SIGCONT) };
    }
}

/// A mux whose process stands still is waited for and named as such: 75,
/// never "not running", and no second one. What was asked meanwhile never
/// runs.
#[test]
fn a_mux_that_stands_still_is_not_taken_for_none() {
    let Some(k) = kit("frozen", "") else { return };
    k.started(&[]);
    let (pid, mark, file) = (k.pid(), k.dir.join("ran"), k.dir.join("r.json"));
    signal(pid, libc::SIGSTOP);
    let stopped = Stopped(pid);
    let command = format!("touch {}", mark.display());
    let words = k.start_words(&["--wait", "5"]);
    let start: Vec<&str> = words.iter().map(String::as_str).collect();
    let runs = [
        &["exec", "-n", "--wait", "5", "--result", file.to_str().unwrap(), &k.host, &command][..],
        &["check", "--wait", "5", &k.host],
        &["stop", "--wait", "5", &k.host],
        &start,
    ];
    let begin = Instant::now();
    let children: Vec<Child> = runs.iter().map(|words| k.mux(words).spawn().unwrap()).collect();
    for (words, child) in runs.iter().zip(children) {
        let out = waited(child, words[0]);
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(75), "{words:?}: {said}");
        assert!(said.contains("gives no answer for") && said.contains("stopped"), "{words:?}: {said}");
        assert!(!said.contains("mux start"), "{words:?}: {said}");
    }
    assert!(begin.elapsed() < Duration::from_secs(12), "{:?}", begin.elapsed());
    let got = object(&file);
    assert_eq!(
        (&got["reason_code"], &got["sent"], &got["kind"]),
        (&"no_answer".into(), &false.into(), &"retry".into())
    );
    drop(stopped);
    // The stop was heard, or its client had gone: either is the user's wish.
    let _ = asked(&k, &["check", &k.host]);
    std::thread::sleep(Duration::from_millis(500));
    assert!(!mark.exists(), "a command whose client gave up ran");
}

/// The way moves no byte any more, its program lives, and a new one works. New
/// commands go over that one. The command on the old one waits, longer than
/// any other connection would be kept, and has its whole output once the way
/// moves again. ServerAliveInterval and ServerAliveCountMax end it instead,
/// with 255 and `lost`.
#[test]
fn a_command_waits_for_a_way_that_stands_still_or_for_its_limit() {
    std::thread::scope(|scope| {
        for (name, more, limited) in [
            ("still", &[][..], false),
            ("deadsoon", &["-o", "ServerAliveInterval=3", "-o", "ServerAliveCountMax=2"], true),
        ] {
            scope.spawn(move || {
                let Some(k) = kit(name, "MaxStartups 100\n") else { return };
                let way = way(&k, "");
                assert_eq!(start(&k, &way, more).status.code(), Some(0));
                let (mark, file) = (k.dir.join("ran"), k.dir.join("r.json"));
                let command = format!("touch {}; sleep 3; echo done", mark.display());
                let words = ["exec", "-n", "--result", file.to_str().unwrap(), &k.host, &command];
                let sent = k.mux(&words).stdout(std::process::Stdio::piped()).spawn().unwrap();
                until("the command runs", || mark.exists());
                let old = pids(&k)[0];
                signal(old, libc::SIGSTOP);
                let begin = Instant::now();
                until("a second connection", || row(&k)["connections"] == 2 && row(&k)["state"] == "up");
                let out = k.exec(&["-n", &k.host, "echo beside"], b"");
                assert_eq!(text(&out.stdout), "beside\n", "{name}: {}", text(&out.stderr));
                if !limited {
                    // The rule for a connection that is gone takes 30 s and more.
                    std::thread::sleep(Duration::from_secs(60));
                    assert!(lives(old) && !file.exists(), "{}", row(&k));
                    signal(old, libc::SIGCONT);
                }
                let out = waited(sent, "the command on the way that stood still");
                let (took, got) = (begin.elapsed().as_secs(), object(&file));
                if limited {
                    assert_eq!(out.status.code(), Some(255), "{name}: {}", text(&out.stderr));
                    assert!((5..15).contains(&took), "{name}: {took} s");
                    let want = (&true.into(), &true.into(), &"unknown".into(), &"connection_lost".into());
                    assert_eq!((&got["lost"], &got["sent"], &got["kind"], &got["reason_code"]), want, "{name}: {got}");
                    until("the dead program is ended", || !lives(old));
                } else {
                    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "done\n".into()), "{got}");
                }
            });
        }
    });
}

/// What a mux keeps is in its home, and the shared cache has none of it; a
/// second start for the port that the mux has says nothing of the port.
#[test]
fn a_home_holds_what_its_muxes_keep() {
    let Some(k) = kit("inhome", "") else { return };
    let port = k.port.to_string();
    k.started(&["-p", &port]);
    let names = |dir: &str| -> Vec<String> {
        let entries = std::fs::read_dir(k.home().join(dir)).unwrap().flatten();
        entries.map(|entry| entry.file_name().into_string().unwrap()).collect()
    };
    until("the login is kept", || k.home().join("cache").exists() && names("cache").len() == 2);
    let mut kept = names("cache");
    kept.sort();
    assert_eq!(kept, ["accepted-keys.txt", "kex-first.txt"]);
    assert_eq!(names("log"), [format!("mux-{}.log", k.pid())]);
    let shared = k.dir.join("cache");
    for name in ["accepted-keys.txt", "kex-first.txt"] {
        assert!(!shared.join(name).exists(), "{name} is in the shared cache too");
    }
    let logs = std::fs::read_dir(shared.join("detached")).map_or(0, |entries| entries.count());
    assert_eq!(logs, 0, "a log in the shared cache");

    let out = k.start(&["-p", &port]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out.stderr).contains("runs already") && !text(&out.stderr).contains("port"), "{}", text(&out.stderr));
    let out = k.start(&["-p", "9"]);
    assert!(text(&out.stderr).contains(&format!("it runs for port {port}, not for port 9")), "{}", text(&out.stderr));
}

/// The home of a mux of one host is deleted: nobody reaches that mux any
/// more, so it ends once the command that runs there ended.
#[test]
fn a_mux_ends_with_its_deleted_home() {
    let Some(k) = kit("gone", "") else { return };
    k.started(&[]);
    let pid = k.pid();
    let mark = k.dir.join("ran");
    let command = format!("touch {}; sleep 35; exit 7", mark.display());
    let runs = k.mux(&["exec", "-n", &k.host, &command]).spawn().unwrap();
    until("it runs", || mark.exists());
    std::fs::remove_dir_all(k.home()).unwrap();
    let began = Instant::now();
    assert_eq!(waited(runs, "the command that runs").status.code(), Some(7));
    // A detached mux can wait for init to reap it. Signal zero still
    // succeeds during that wait, though the process has already exited.
    until("the mux ends", || !lives(pid));
    assert!(began.elapsed() < Duration::from_secs(40), "{:?}", began.elapsed());
    assert!(!k.home().exists(), "nobody made the home again");
}
