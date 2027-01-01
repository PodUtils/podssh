//! A terminal through a mux (T-1352): `mux exec -t`, and the login shell of an
//! `exec` with no command, each on a pty of Linux and against OpenSSH's sshd.
//! OpenSSH's own `ssh` runs through the same table: what a user sees of a
//! session is the same. Where a host has no sshd each test says so and passes.
#![cfg(target_os = "linux")]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;
mod pty_harness;

use std::process::{Command, Stdio};
use std::time::Duration;

use kit::{kit, object, ran, text, until, Kit};
use pty_harness::Pty;

const SOON: Duration = Duration::from_secs(20);

/// Who carries the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// A mux of a home: the engine, as on Windows.
    Home,
    /// The control master of `mux` with no home.
    Master,
    /// OpenSSH's client: the oracle.
    Stock,
}

/// The run of `words` (flags, then the command) by `way`.
fn session(k: &Kit, way: Way, flags: &[&str], command: &[&str]) -> Command {
    let words: Vec<&str> = ["exec"].iter().chain(flags).chain(&[k.host.as_str()]).chain(command).copied().collect();
    let mut cmd = match way {
        Way::Home => k.mux(&words),
        Way::Master => k.master(&words),
        Way::Stock => {
            let mut cmd = Command::new("ssh");
            cmd.arg("-F").arg(k.dir.join("config")).args(&words[1..]).env("HOME", &k.dir);
            cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            cmd
        }
    };
    cmd.env("TERM", "xterm-256color");
    cmd
}

/// The ways that this host has, each ready.
fn ways(k: &Kit) -> Vec<Way> {
    k.started(&[]);
    let start = k.start_words(&[]);
    let out = ran(k.master(&start.iter().map(String::as_str).collect::<Vec<_>>()), b"");
    assert_eq!(out.status.code(), Some(0), "start with no home: {}", text(&out.stderr));
    let stock = Command::new("ssh").arg("-V").stderr(Stdio::null()).status().is_ok();
    let mut ways = vec![Way::Home, Way::Master];
    ways.extend(stock.then_some(Way::Stock));
    ways
}

fn stop_master(k: &Kit) {
    assert_eq!(ran(k.master(&["stop", &k.host]), b"").status.code(), Some(0));
}

/// A session on a pty of 30 by 100, once its first command answered.
fn shell(k: &Kit, way: Way, flags: &[&str]) -> Pty {
    let mut pty = Pty::start(session(k, way, flags, &[]), 30, 100);
    ask(&mut pty, "echo up$((40+2))", "up42");
    pty
}

/// Type `line` until the session shows `answer`: a shell that starts may
/// throw away what was typed before its prompt.
fn ask(pty: &mut Pty, line: &str, answer: &str) {
    for _ in 0..4 {
        pty.send(format!("{line}\r").as_bytes());
        if pty.expect(answer, SOON / 4) {
            return;
        }
    }
    panic!("no {answer:?}: {:?}", pty.text());
}

/// The login shell: its size and each change of it, TERM, colours, Ctrl-C,
/// Ctrl-Z, `~?`, its status, and the terminal as it was before.
#[test]
fn a_login_shell_is_the_one_of_ssh() {
    let Some(k) = kit("shell", "") else { return };
    for way in ways(&k) {
        let mut pty = Pty::start(session(&k, way, &[], &[]), 30, 100);
        let before = pty.first();
        ask(&mut pty, "PS1='$ '; echo up$((40+2))", "up42");
        assert_ne!(pty.settings(), before, "{way:?}: the terminal is raw");
        ask(&mut pty, "echo \"[$(stty size)] $TERM\"", "[30 100] xterm-256color");
        pty.resize(44, 133);
        ask(&mut pty, "echo \"[$(stty size)]\"", "[44 133]");
        ask(&mut pty, "printf '\\033[31mred\\033[0m\\n'", "\u{1b}[31mred\u{1b}[0m");
        // The name of a login shell starts with a dash.
        ask(&mut pty, "echo \"[$0]\"", "[-");
        // The interrupt goes to the program there, and not to this one.
        pty.send(b"sleep 100\r");
        std::thread::sleep(Duration::from_millis(300));
        pty.send(b"\x03");
        ask(&mut pty, "echo ended$?", "ended130");
        pty.send(b"sleep 100\r");
        std::thread::sleep(Duration::from_millis(300));
        pty.send(b"\x1a");
        ask(&mut pty, "jobs; kill -9 %1; echo stopped$((1+1))", "stopped2");
        assert!(pty.text().contains("Stopped"), "{way:?}: {:?}", pty.text());
        // A program that takes the whole screen, where the host has it and not
        // busybox's.
        let less = Command::new("less").arg("--version").output();
        if less.is_ok_and(|out| out.stdout.starts_with(b"less ")) {
            pty.send(b"less /etc/passwd\r");
            assert!(pty.expect("\u{1b}[?1049h", SOON) && pty.expect("root:x:0:", SOON), "{way:?}: {:?}", pty.text());
            pty.send(b"q");
            assert!(pty.expect("\u{1b}[?1049l", SOON), "{way:?}: {:?}", pty.text());
        }
        pty.send(b"\r~?");
        assert!(pty.expect("Supported escape sequences:", SOON), "{way:?}: {:?}", pty.text());
        pty.send(b"\r~~x\r");
        assert!(pty.expect("~x", SOON), "{way:?}");
        pty.send(b"exit 5\r");
        assert_eq!(pty.wait(SOON), Some(5), "{way:?}: {:?}", pty.text());
        assert_eq!(pty.settings(), before, "{way:?}: the terminal as it was");
        let last =
            if way == Way::Stock { "Connection to 127.0.0.1 closed." } else { "Shared connection to box closed." };
        assert!(pty.expect(last, SOON), "{way:?}: {:?}", pty.text());
    }
    stop_master(&k);
}

/// A command on a pty: its status, or its signal; `-q` keeps podssh silent.
#[test]
fn a_command_on_a_pty_gives_its_status() {
    let Some(k) = kit("ptycmd", "") else { return };
    for way in ways(&k) {
        for (command, code) in [("test -t 0 && test -t 1 && test -t 2 && exit 7", 7), ("true", 0), ("exit 255", 255)] {
            let pty = Pty::start(session(&k, way, &["-t", "-q"], &[command]), 30, 100);
            let before = pty.first();
            assert_eq!(pty.wait(SOON), Some(code), "{way:?} {command}: {:?}", pty.text());
            assert_eq!((pty.settings(), pty.text().as_str()), (before, ""), "{way:?} {command}");
        }
    }
    stop_master(&k);
}

/// With no terminal here: `-t` gets none and says so, `-tt` gets one, a shell
/// reads its commands from stdin, and an empty command is refused.
#[test]
fn with_no_terminal_here_it_is_as_ssh_has_it() {
    let Some(k) = kit("noterm", "") else { return };
    let no = "Pseudo-terminal will not be allocated because stdin is not a terminal.";
    for way in ways(&k) {
        let run = |flags: &[&str], command: &[&str], input: &[u8]| {
            let out = ran(session(&k, way, flags, command), input);
            (out.status.code(), text(&out.stdout), text(&out.stderr))
        };
        let (code, out, err) = run(&["-t"], &["test -t 0 || echo none; exit 3"], b"");
        assert_eq!((code, out.as_str()), (Some(3), "none\n"), "{way:?}: {err}");
        assert!(err.contains(no), "{way:?}: {err}");
        let (code, out, _) = run(&["-tt"], &["stty size; exit 4"], b"");
        // A pty of no size breaks full-screen programs: podssh gives it one.
        // BusyBox's stty has no numbers for none.
        let sizes = if way == Way::Stock { &["0 0\r\n", "stty: standard input\r\n"][..] } else { &["24 80\r\n"] };
        assert!(code == Some(4) && sizes.contains(&out.as_str()), "{way:?}: {code:?} {out:?}");
        let (code, out, err) = run(&["-T"], &[], b"echo from$((1+1))\nexit 6\n");
        assert_eq!((code, out.contains("from2")), (Some(6), true), "{way:?}: {out:?} {err}");
        if way != Way::Stock {
            assert_eq!(run(&[], &[""], b"").0, Some(64), "{way:?}: a variable with nothing in it is no shell");
        }
    }
    stop_master(&k);
}

/// Each end that is not the shell's gives the terminal back, and 255: `~.`,
/// the signals of a terminal that goes, the loss of the connection, and the
/// end of the mux itself. The shell there does not live on.
#[test]
fn each_end_gives_the_terminal_back() {
    let Some(k) = kit("ends", "") else { return };
    k.started(&[]);
    for end in ["escape", "TERM", "HUP", "INT", "QUIT", "server", "mux"] {
        let file = k.dir.join(format!("{end}.json"));
        let mut pty = Pty::start(session(&k, Way::Home, &["--result", file.to_str().unwrap()], &[]), 30, 100);
        let before = pty.first();
        ask(&mut pty, "echo pid=$$, server=$PPID,", "pid=");
        until("the answer", || field(&pty.text(), "server=").is_some());
        assert_ne!(pty.settings(), before);
        let (there, server) = (field(&pty.text(), "pid=").unwrap(), field(&pty.text(), "server=").unwrap());
        let kill = |pid: i32, signal| {
            // SAFETY: a signal to a process that this test started.
            assert_eq!(unsafe { libc::kill(pid, signal) }, 0, "{end}")
        };
        match end {
            "escape" => pty.send(b"\r~."),
            "TERM" => kill(pty.pid(), libc::SIGTERM),
            "HUP" => kill(pty.pid(), libc::SIGHUP),
            "INT" => kill(pty.pid(), libc::SIGINT),
            "QUIT" => kill(pty.pid(), libc::SIGQUIT),
            "server" => kill(server, libc::SIGKILL),
            _ => kill(k.pid(), libc::SIGKILL),
        }
        assert_eq!(pty.wait(SOON), Some(255), "{end}: {:?}", pty.text());
        assert_eq!(pty.settings(), before, "{end}: the terminal as it was");
        let got = object(&file);
        let reason = if matches!(end, "server" | "mux") { "connection_lost" } else { "interrupted" };
        assert_eq!(
            (&got["sent"], &got["kind"], &got["reason_code"]),
            (&true.into(), &"unknown".into(), &reason.into())
        );
        until("the shell there ended", || !std::path::Path::new(&format!("/proc/{there}")).exists());
        let lines = pty.text();
        assert!(lines.contains("Shared connection to box closed."), "{end}: {lines:?}");
        if end == "mux" {
            k.started(&[]);
        }
    }
}

/// The number behind the last `name` that a comma ends: the echo of the line
/// that asked has none.
fn field(text: &str, name: &str) -> Option<i32> {
    text.rsplit(name).find_map(|rest| rest.split_once(',')?.0.parse().ok())
}

/// A terminal whose window reads nothing more does not keep a killed session.
#[test]
fn a_stopped_window_does_not_keep_a_killed_session() {
    let Some(k) = kit("stuck", "") else { return };
    k.started(&[]);
    // stdout is a pipe that nobody reads, stdin the terminal.
    let (reader, writer) = std::io::pipe().unwrap();
    let mut cmd = Command::new("sh");
    let program = session(&k, Way::Home, &["-t"], &["cat /dev/zero"]);
    let words: Vec<_> = program.get_args().map(|w| w.to_str().unwrap().to_string()).collect();
    cmd.arg("-c").arg("exec \"$0\" \"$@\" >&\"$OUT\"").arg(program.get_program()).args(words);
    cmd.envs(program.get_envs().filter_map(|(name, value)| Some((name, value?)))).env("OUT", "9");
    let fd = std::os::fd::AsRawFd::as_raw_fd(&writer);
    // SAFETY: dup2 is safe between fork and exec.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(&mut cmd, move || {
            // By chance it has that number already, and would close at the start.
            let done = if fd == 9 { libc::fcntl(fd, libc::F_SETFD, 0) } else { libc::dup2(fd, 9) };
            if done == -1 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    cmd.current_dir(&k.dir);
    let pty = Pty::start(cmd, 30, 100);
    let before = pty.first();
    until("the terminal is raw", || pty.settings() != before);
    std::thread::sleep(Duration::from_secs(1));
    // SAFETY: a signal to the child of this test.
    unsafe { libc::kill(pty.pid(), libc::SIGTERM) };
    assert_eq!(pty.wait(SOON), Some(255));
    assert_eq!(pty.settings(), before);
    drop((reader, writer));
}

/// A machine that gives no answer: the line of the mux goes into the title of
/// the window and not into the screen, and the user's title comes back.
#[test]
fn a_silent_machine_is_told_in_the_title() {
    let Some(k) = kit("silent", "") else { return };
    k.started(&[]);
    for (stack, titled) in [("yes", true), ("no", false)] {
        let mut cmd = session(&k, Way::Home, &[], &[]);
        cmd.env("PODSSH_TITLE_STACK", stack);
        let mut pty = Pty::start(cmd, 30, 100);
        ask(&mut pty, "echo server=$PPID,", "server=");
        until("the answer", || field(&pty.text(), "server=").is_some());
        let server = field(&pty.text(), "server=").unwrap();
        let before = pty.text().len();
        // SAFETY: a signal to the server's process of this test.
        let kill = |signal| assert_eq!(unsafe { libc::kill(server, signal) }, 0);
        kill(libc::SIGSTOP);
        let title = "\u{1b}[22;2t\u{1b}]2;podssh: no answer from box for";
        let shown = pty.expect(title, SOON);
        kill(libc::SIGCONT);
        assert_eq!(shown, titled, "{stack}: {:?}", &pty.text()[before..]);
        ask(&mut pty, "echo back$((1+1))", "back2");
        let text = pty.text()[before..].to_string();
        assert_eq!(text.contains("\u{1b}[23;2t"), titled, "{stack}: {text:?}");
        assert_eq!(text.matches("no answer from").count() > 0, titled, "{stack}: {text:?}");
        pty.send(b"exit\r");
        assert_eq!(pty.wait(SOON), Some(0), "{stack}: {:?}", pty.text());
    }
}

/// `--wait` bounds the start of a session, and not the session.
#[test]
fn a_wait_does_not_end_a_session() {
    let Some(k) = kit("bound", "") else { return };
    k.started(&[]);
    let mut pty = shell(&k, Way::Home, &["--wait", "2"]);
    std::thread::sleep(Duration::from_secs(4));
    ask(&mut pty, "echo still$((1+1))", "still2");
    pty.send(b"exit 0\r");
    assert_eq!(pty.wait(SOON), Some(0), "{:?}", pty.text());
}

/// `--record` keeps what was shown, and no file stays where nothing ran.
#[test]
fn a_session_is_recorded() {
    let Some(k) = kit("record", "") else { return };
    k.started(&[]);
    let file = k.dir.join("s.cast");
    let flags = ["-t", "--record", file.to_str().unwrap()];
    let pty = Pty::start(session(&k, Way::Home, &flags, &["echo shown$((1+1))"]), 30, 100);
    assert_eq!(pty.wait(SOON), Some(0), "{:?}", pty.text());
    let cast = std::fs::read_to_string(&file).unwrap();
    assert!(cast.starts_with("{\"version\": 2, \"width\": 100, \"height\": 30"), "{cast}");
    assert!(cast.contains("shown2"), "{cast}");
    let again = ran(session(&k, Way::Home, &flags, &["touch ran"]), b"");
    assert_eq!(again.status.code(), Some(73), "over no file: {}", text(&again.stderr));
    let none = k.dir.join("none.cast");
    let out = ran(k.mux(&["exec", "--no-start", "--record", none.to_str().unwrap(), "nobox", "true"]), b"");
    assert_ne!(out.status.code(), Some(0));
    assert!(!none.exists());
}
