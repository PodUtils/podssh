//! The control master of `podssh mux` on Unix with no home (#455, #456),
//! against OpenSSH's sshd, asked by `podssh mux exec` and by OpenSSH's own
//! `ssh -S`: input that goes on while nobody reads the output, a client that
//! stops or goes, and the sessions that wait open. Where a host has no sshd
//! each test says so and passes.
#![cfg(unix)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use kit::{
    endless, endless_pid, gone_within, group_gone_within, kit, noise, object, ran, read_in_a_second, silent, text,
    unharmed, until, waited, Kit,
};

/// A master that ends with its test.
struct Master<'a> {
    kit: &'a Kit,
    socket: String,
}

impl Drop for Master<'_> {
    fn drop(&mut self) {
        let _ = self.kit.master(&["stop", &self.kit.host]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

fn master<'a>(kit: &'a Kit, more: &[&str]) -> Master<'a> {
    let words = kit.start_words(more);
    let out = ran(kit.master(&words.iter().map(String::as_str).collect::<Vec<_>>()), b"");
    assert_eq!(out.status.code(), Some(0), "start: {}", text(&out.stderr));
    Master { kit, socket: text(&out.stdout).trim().to_string() }
}

impl Master<'_> {
    /// COMMAND through the master, by podssh or by OpenSSH's client.
    fn run(&self, stock: bool, command: &str) -> Command {
        if !stock {
            return self.kit.master(&["exec", &self.kit.host, command]);
        }
        let mut cmd = Command::new("ssh");
        let config = self.kit.dir.join("config");
        cmd.arg("-F").arg(config).args(["-S", &self.socket, "-o", "ControlMaster=no", &self.kit.host, command]);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd
    }
}

fn stock_ssh() -> bool {
    Command::new("ssh").arg("-V").stderr(Stdio::null()).status().is_ok()
}

/// A `-R` added to a master that runs, and removed again: the server, which
/// is on this host, listens for it and carries, then the port is free.
#[test]
fn a_far_port_comes_and_goes_while_the_master_runs() {
    let Some(k) = kit("m-remote", "") else { return };
    let _m = master(&k, &[]);
    let service = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = service.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok((mut tcp, _)) = service.accept() {
            let _ = tcp.write_all(b"near");
        }
    });
    let far = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    for (word, code) in [("add", 0), ("rm", 0), ("rm", 255), ("add", 0)] {
        let out = ran(k.master(&["forward", word, "-R", &format!("{far}:127.0.0.1:{to}"), &k.host]), b"");
        assert_eq!(out.status.code(), Some(code), "forward {word} -R: {}", text(&out.stderr));
        let mut got = Vec::new();
        match (word, TcpStream::connect(("127.0.0.1", far))) {
            ("add", Ok(mut tcp)) => {
                tcp.read_to_end(&mut got).unwrap();
                assert_eq!(got, b"near");
            }
            (word, tcp) => assert!(word == "rm" && tcp.is_err(), "forward {word} -R: {tcp:?}"),
        }
    }
}

/// Bytes both ways at once, and a program that writes all its input before
/// it reads any output: with podssh's client and with OpenSSH's. The second
/// stopped for ever while the master wrote to the client's stdout.
#[test]
fn input_goes_on_while_nobody_reads_the_output() {
    let Some(k) = kit("m-late", "") else { return };
    let m = master(&k, &[]);
    for stock in [false, true] {
        if stock && !stock_ssh() {
            continue;
        }
        let data = noise(3_000_000);
        let out = ran(m.run(stock, "cat"), &data);
        assert!(out.stdout == data, "stock {stock}: {}", text(&out.stderr));
        let data = noise(1_000_000);
        let much = "head -c 2000000 /dev/zero; cat";
        let mut child = m.run(stock, much).stdin(Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        // By now the output fills each buffer on its way, and stands.
        std::thread::sleep(Duration::from_secs(1));
        let (done, wrote) = std::sync::mpsc::channel();
        let sent = data.clone();
        std::thread::spawn(move || {
            stdin.write_all(&sent).unwrap();
            drop(stdin);
            done.send(()).unwrap();
        });
        let all = wrote.recv_timeout(Duration::from_secs(20));
        let out = waited(child, "cat");
        assert!(all.is_ok(), "stock {stock}: the input stopped with the output");
        assert!(
            out.stdout.len() == 3_000_000 && out.stdout[2_000_000..] == data,
            "stock {stock}: {}",
            text(&out.stderr)
        );
    }
}

/// A client that stops reading stops its own command and no other, and one
/// that is killed ends its command, so its session's place comes back.
#[test]
fn a_client_that_stops_or_goes_holds_no_other() {
    let Some(k) = kit("m-stop", "MaxSessions 2\n") else { return };
    let m = master(&k, &["--ahead", "0"]);
    let ten = || {
        let begun = Instant::now();
        for _ in 0..10 {
            let out = ran(m.run(false, "echo beside"), b"");
            assert_eq!(text(&out.stdout), "beside\n", "{}", text(&out.stderr));
        }
        begun.elapsed()
    };
    // Alone and beside it by turns, so that the load of the machine is in both.
    let (mut alone, mut beside) = (Vec::new(), Vec::new());
    for _ in 0..3 {
        alone.push(ten());
        let mut stopped = m.run(false, "yes").spawn().unwrap();
        std::thread::sleep(Duration::from_secs(1));
        beside.push(ten());
        stopped.kill().unwrap();
        stopped.wait().unwrap();
    }
    eprintln!("ten commands: {alone:?} alone, {beside:?} beside a client that stopped");
    let (alone, beside) = (alone.iter().min().unwrap(), beside.iter().min().unwrap());
    assert!(*beside < *alone * 2 + Duration::from_millis(500), "{alone:?} alone, {beside:?} beside it");
    // Both places are free again.
    until("two at once", || {
        let two = [m.run(false, "sleep 1; echo a"), m.run(false, "sleep 1; echo b")].map(|mut c| c.spawn().unwrap());
        two.map(|child| waited(child, "one of two").status.success()) == [true, true]
    });
}

/// A client that is killed, and one whose reader of stdout went, by podssh's
/// client and by OpenSSH's: the far command ends, and the connection is
/// quiet. The master went on reading the channel for nobody.
#[test]
fn a_command_that_nobody_reads_ends() {
    let Some(k) = kit("m-unread", "") else { return };
    let m = master(&k, &[]);
    let check = ran(k.master(&["check", &k.host]), b"");
    let pid = text(&check.stdout).split('\t').nth(1).unwrap().parse().unwrap();
    let file = k.dir.join("pid");
    for (stock, killed) in [(false, true), (true, true), (false, false), (true, false)] {
        if stock && !stock_ssh() {
            continue;
        }
        let _ = std::fs::remove_file(&file);
        let mut child = m.run(stock, &endless(&file)).spawn().unwrap();
        let far = endless_pid(&file);
        if killed {
            child.kill().unwrap();
        } else {
            drop(child.stdout.take());
        }
        waited(child, "a client that nobody reads");
        assert!(gone_within(far, Duration::from_secs(2)), "stock {stock}, killed {killed}: the far command goes on");
        assert!(read_in_a_second(pid) < 100_000, "stock {stock}, killed {killed}: the connection still carries it");
    }
}

/// A command that writes nothing ends with its client too: alone, in a
/// pipeline, with a child in the background, and where it heeds no HUP. Its
/// session's place comes back. No signal reaches a command whose stdin ended,
/// or what a command left behind.
#[test]
fn a_silent_command_ends_with_its_client() {
    let Some(k) = kit("m-silent", "MaxSessions 1\n") else { return };
    let m = master(&k, &["--ahead", "0"]);
    let (file, after) = (k.dir.join("pid"), k.dir.join("after"));
    for (command, limit) in silent(&file) {
        let _ = std::fs::remove_file(&file);
        let mut child = m.run(false, &command).spawn().unwrap();
        let group = endless_pid(&file);
        child.kill().unwrap();
        child.wait().unwrap();
        let begun = Instant::now();
        assert!(group_gone_within(group, limit), "{command}: it outlived its client by {limit:?}");
        eprintln!("gone after {:?}: {command}", begun.elapsed());
        until("its place is free", || ran(m.run(false, "true"), b"").status.success());
    }
    let _ = std::fs::remove_file(&file);
    for command in unharmed(&file, &after) {
        let out = ran(m.run(false, &command), b"in");
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "done\n".into()), "{command}");
    }
    until("what the command left goes on", || after.exists());
    assert!(!file.exists(), "a signal reached a command whose client was there");
}

/// The sessions that wait open make no refusal: as many clients at once as
/// the server takes sessions, OpenSSH's among them; the next gets the
/// server's refusal at once.
#[test]
fn the_open_sessions_take_no_place_from_a_client() {
    let Some(k) = kit("m-full", "MaxSessions 4\n") else { return };
    let m = master(&k, &["--ahead", "3"]);
    let mark = |n: usize| k.dir.join(format!("go{n}"));
    let four: Vec<_> = (0..4)
        .map(|n| {
            let command =
                format!("touch {}; while [ ! -e {} ]; do sleep 0.05; done", mark(n).display(), mark(9).display());
            m.run(n % 2 == 1 && stock_ssh(), &command).spawn().unwrap()
        })
        .collect();
    until("four run at once", || (0..4).all(|n| mark(n).exists()));
    let begun = Instant::now();
    let result = k.dir.join("r.json");
    let fifth = ran(k.master(&["exec", "-n", "--result", result.to_str().unwrap(), &k.host, "true"]), b"");
    assert_eq!(fifth.status.code(), Some(255));
    assert!(text(&fifth.stderr).contains("Session open refused by peer"), "{}", text(&fifth.stderr));
    assert!(begun.elapsed() < Duration::from_secs(5), "{:?}", begun.elapsed());
    assert_eq!(object(&result)["sent"], false);
    std::fs::write(mark(9), "").unwrap();
    for child in four {
        let out = waited(child, "one of four");
        assert!(out.status.success(), "{}", text(&out.stderr));
    }
    until("a place is free", || ran(m.run(false, "true"), b"").status.success());
}

/// `--result` of the control master: whose end it was.
#[test]
fn the_result_says_what_happened() {
    let Some(k) = kit("m-result", "") else { return };
    let file = k.dir.join("r.json");
    let run = |command: &str| {
        let _ = std::fs::remove_file(&file);
        let out = ran(k.master(&["exec", "-n", "--result", file.to_str().unwrap(), &k.host, command]), b"");
        (out.status.code(), object(&file))
    };
    let (code, got) = run("true");
    assert_eq!((code, &got["sent"], &got["reason_code"]), (Some(255), &false.into(), &"not_running".into()), "{got}");
    let _m = master(&k, &[]);
    let (code, got) = run("exit 255");
    assert_eq!((code, &got["ok"], &got["exit_code"]), (Some(255), &true.into(), &255.into()), "{got}");
    let (code, got) = run("kill -9 $PPID; sleep 5");
    assert_eq!((code, &got["lost"], &got["sent"]), (Some(255), &true.into(), &true.into()), "{got}");
}
