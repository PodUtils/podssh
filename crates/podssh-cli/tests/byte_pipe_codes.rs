//! The exit codes of a command that carries stdin and stdout for another
//! program, whose caller has another way: the code of the cause while no byte
//! was read from stdin and none written to stdout, and each byte of stdin is
//! then still there for the next way; after the first byte 74, with the cause
//! as one word. `--hold-stdin` reads nothing before the far end said yes. The
//! node runs on a stdio carrier: no relay, and nothing off the loopback.

mod live_harness;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use live_harness::{scratch, LIMIT};

#[cfg(unix)]
const BIN: &str = env!("CARGO_BIN_EXE_podssh");
/// What the caller of the command gives on stdin.
const GIVEN: &str = "SSH-2.0-caller\r\nand the rest";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A refusal while stdin is open and empty: the run ends at once, with the
/// code of the cause, though a read of stdin waits; and that read takes none
/// of the bytes that come after it. On each system.
#[test]
fn a_read_that_waits_ends_with_the_run_and_takes_nothing() {
    let home = scratch("codes-waits");
    let _scratch = Scratch(home.clone());
    let nobody = home.join("nobody");
    std::fs::write(&nobody, "# nobody\n").unwrap();
    let program = live_harness::program();
    assert!(!program.contains('\''), "a path that the words cannot carry");
    let (allow, target) = (nobody.display().to_string().replace('\\', "/"), live_harness::echo_server());
    let carrier = format!("exec:'{program}' node --carrier stdio box 127.0.0.1:{target} --allow '{allow}'");
    let (mut next, mut caller) = std::io::pipe().unwrap();
    let mut child = live_harness::command(&home, &["operator", "--carrier", &carrier, "box"])
        .stdin(Stdio::from(next.try_clone().unwrap()))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the operator runs");
    let mut stderr = child.stderr.take().unwrap();
    let said = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            panic!("no end within {LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    caller.write_all(GIVEN.as_bytes()).unwrap();
    drop(caller);
    let mut left = String::new();
    next.read_to_string(&mut left).unwrap();
    let said = said.join().unwrap();
    assert_eq!((status.code(), &*left), (Some(77), GIVEN), "{said}");
}

/// The next way of a caller, as a shell has it.
#[cfg(unix)]
mod next_way {
    use std::net::TcpListener;
    use std::path::Path;

    use super::*;

    /// A target that writes `first`, then gives back what it reads.
    fn echo(first: &'static [u8]) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().map_while(Result::ok) {
                std::thread::spawn(move || {
                    let _ = stream.write_all(first);
                    let mut read = stream.try_clone().unwrap();
                    let _ = std::io::copy(&mut read, &mut stream);
                    let _ = stream.shutdown(std::net::Shutdown::Write);
                });
            }
        });
        port
    }

    fn closed_port() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    /// A target that is there for the look of a node that starts, and gone after.
    fn gone() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let looked = listener.accept();
            drop(listener);
            drop(looked);
        });
        port
    }

    /// The words of `operator` to a node of `flags` with `target`, in the shell.
    fn operator(before: &str, flags: &str, target: u16) -> String {
        assert!(!BIN.contains('\''), "a path that the words cannot carry");
        let node = format!("exec:{BIN} node --carrier stdio {flags} box 127.0.0.1:{target}");
        format!("'{BIN}' operator {before} --carrier '{node}' box")
    }

    /// A run of `command` whose stdin has [`GIVEN`] and then, where `open`, stays
    /// open until it ended; then what `cat` still finds there.
    struct Ran {
        code: i32,
        out: String,
        left: String,
        err: String,
        took: Duration,
    }

    fn run(home: &Path, command: &str, given: &str, envs: &[(&str, &str)]) -> Ran {
        let script = format!("{command} >\"$OUT\"; echo \"code $?\"; cat");
        let out = home.join("out");
        let mut shell = live_harness::command(home, &[]);
        // The environment of a podssh of the harness, with a shell in its place.
        let vars: Vec<_> = shell.get_envs().map(|(k, v)| (k.to_owned(), v.map(ToOwned::to_owned))).collect();
        shell = std::process::Command::new("sh");
        for (name, value) in vars {
            match value {
                Some(value) => shell.env(name, value),
                None => shell.env_remove(name),
            };
        }
        shell.args(["-c", &script]).env("OUT", &out).envs(envs.iter().copied());
        let started = Instant::now();
        let mut child =
            shell.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("the shell runs");
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(given.as_bytes()).unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let said = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        });
        // The code comes while stdin is open still: no run waits for its end.
        let mut stdout = child.stdout.take().unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut text, mut byte) = (Vec::new(), [0]);
            while !text.ends_with(b"\n") && stdout.read_exact(&mut byte).is_ok() {
                text.push(byte[0]);
            }
            let _ = tell.send((String::from_utf8_lossy(&text).into_owned(), stdout));
        });
        let Ok((code, mut stdout)) = told.recv_timeout(LIMIT) else {
            let _ = child.kill();
            panic!("{command}: no end within {LIMIT:?}");
        };
        let took = started.elapsed();
        drop(stdin);
        let mut left = String::new();
        stdout.read_to_string(&mut left).unwrap();
        child.wait().unwrap();
        let code =
            code.trim().strip_prefix("code ").and_then(|code| code.parse().ok()).unwrap_or_else(|| panic!("{code}"));
        let out = std::fs::read_to_string(out).unwrap_or_default();
        Ran { code, out, left, err: said.join().unwrap(), took }
    }

    /// A node that refuses this operator's key, one whose target is gone, and one
    /// that does not start. Held, the code is the cause's, and stdin is whole for the next way.
    #[test]
    fn a_failure_before_the_yes_keeps_its_code_and_the_bytes_with_hold_stdin() {
        let home = scratch("codes-held");
        let _scratch = Scratch(home.clone());
        let nobody = home.join("nobody");
        std::fs::write(&nobody, "# nobody\n").unwrap();
        let allow = format!("--allow {}", nobody.display());
        for (flags, port, code) in [(&*allow, echo(b""), 77), ("", gone(), 70), ("", closed_port(), 69)] {
            let held = run(&home, &operator("--hold-stdin", flags, port), GIVEN, &[]);
            assert_eq!((held.code, &*held.left), (code, GIVEN), "{}", held.err);
            assert!(!held.err.contains("[cause:"), "the code says it: {}", held.err);
        }
    }

    /// The same with no flag: the first line of stdin went with the opening, so
    /// each failure is 74, and its line and the report name the cause.
    #[test]
    fn a_failure_after_the_first_byte_is_74_and_names_its_cause() {
        let home = scratch("codes-moved");
        let _scratch = Scratch(home.clone());
        let nobody = home.join("nobody");
        std::fs::write(&nobody, "# nobody\n").unwrap();
        let report = home.join("report.json");
        let program = home.join("program");
        std::fs::write(&program, format!("#!/bin/sh\ncat >'{}'\n", report.display())).unwrap();
        std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        let allow = format!("--allow {}", nobody.display());
        for (flags, port, word) in [(&*allow, echo(b""), "refused"), ("", gone(), "session")] {
            let envs = [("PODSSH_ERROR_PROGRAM", program.to_str().unwrap())];
            let moved = run(&home, &operator("", flags, port), GIVEN, &envs);
            assert_eq!(moved.code, 74, "{}", moved.err);
            assert!(moved.err.contains(&format!("[cause: {word}]")), "{}", moved.err);
            let report: serde_json::Value = serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap();
            assert_eq!((&report["exit"], &report["cause"]), (&74.into(), &word.into()), "{report}");
        }
    }

    /// A stdout that takes no more is a failure, and a reader that left is none.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_stdout_that_takes_no_more_is_74() {
        let home = scratch("codes-full");
        let _scratch = Scratch(home.clone());
        let node =
            format!("'{BIN}' pipe --carrier 'exec:{BIN} node --carrier stdio box 127.0.0.1:{}'", echo(b"hello\n"));
        for command in [operator("", "", echo(b"hello\n")), format!("{node} - node:box")] {
            let full = run(&home, &format!("{{ {command} >/dev/full; }}"), GIVEN, &[]);
            assert_eq!(full.code, 74, "{command}: {}", full.err);
            assert!(
                full.err.contains("No space left on device") && full.err.contains("[cause: output]"),
                "{}",
                full.err
            );
        }
        let left = format!("{{ {{ {}; echo $? >&3; }} | true; }} 3>\"$OUT\"; true", operator("", "", echo(b"hello\n")));
        let left = run(&home, &left, "", &[]);
        assert!(!left.err.contains("stdout could not"), "{}", left.err);
    }

    /// With nothing on stdin no byte moved, so the code is the cause's without the
    /// flag too; and what comes on stdin after the end is not taken.
    #[test]
    fn a_failure_with_nothing_on_stdin_keeps_its_code() {
        let home = scratch("codes-empty");
        let _scratch = Scratch(home.clone());
        let nobody = home.join("nobody");
        std::fs::write(&nobody, "# nobody\n").unwrap();
        let allow = format!("--allow {}", nobody.display());
        let none = run(&home, &operator("", &allow, echo(b"")), "", &[]);
        assert_eq!(none.code, 77, "{}", none.err);
        for verb in ["operator nobody", "proxy node://nobody", "pipe - node:nobody"] {
            let ran = run(&home, &format!("'{BIN}' {verb}"), GIVEN, &[]);
            assert_eq!((ran.code, &*ran.left), (78, GIVEN), "{verb}: {}", ran.err);
        }
        let dead =
            format!("'{BIN}' proxy --relay-host 127.0.0.1:{} --relay-failover serial host.example 22", closed_port());
        let ran = run(&home, &dead, GIVEN, &[]);
        assert_eq!((ran.code, &*ran.left), (69, GIVEN), "{}", ran.err);
    }

    /// A held session that the node takes carries each byte, and soon: also where
    /// the target waits for its client, as the yes is the node's verdict.
    #[test]
    fn a_held_session_goes_on_at_the_yes() {
        let home = scratch("codes-yes");
        let _scratch = Scratch(home.clone());
        for (first, before) in [(&b"hello\n"[..], "--hold-stdin"), (b"", "--hold-stdin"), (b"", "")] {
            let command = operator(before, "", echo(first));
            // The end of stdin ends the session.
            let ran = run(&home, &format!("printf 'a question' | {command}"), "", &[]);
            let want = format!("{}a question", String::from_utf8_lossy(first));
            assert_eq!((ran.code, &*ran.out), (0, &*want), "{before}: {}", ran.err);
            assert!(
                ran.took < Duration::from_secs(5),
                "{before}: the yes of the node, not its silence: {:?}",
                ran.took
            );
        }
        // With no channel the node says no yes: its silence of 5 s is one. And
        // the end of stdin ends the whole session there, so it comes late.
        let command = operator("--hold-stdin --no-e2e", "--no-e2e", echo(b""));
        let ran = run(&home, &format!("(printf 'a question'; sleep 8) | {command}"), "", &[]);
        assert_eq!((ran.code, &*ran.out), (0, "a question"), "{}", ran.err);
        // pipe has the same yes.
        for (flags, late) in [("", 0), ("--no-e2e", 8)] {
            let node = format!("exec:{BIN} node --carrier stdio {flags} box 127.0.0.1:{}", echo(b""));
            let command = format!("'{BIN}' pipe --hold-stdin {flags} --carrier '{node}' - node:box");
            let ran = run(&home, &format!("(printf 'a question'; sleep {late}) | {command}"), "", &[]);
            assert_eq!((ran.code, &*ran.out), (0, "a question"), "pipe {flags}: {}", ran.err);
        }
    }
}
