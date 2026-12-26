//! The machines of a home as their users have them, on a stock sshd: a
//! command, stock `ssh` and a tunnel by the machine's name, a machine that
//! comes back with another key and address, further ways, and the dials.
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use mux_home_kit::{alive, exec, runtime, sshd, wait, Lab, Ran};
use podssh_cli::mux::home::place::Who;
use serde_json::Value;

const SOON: Duration = Duration::from_secs(20);

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Stock `program` with the block of `mux ssh-config` for `name`.
fn stock(lab: &Lab, program: &str, name: &str, words: &[&str]) -> Command {
    let config = lab.dir.join("ssh_config");
    let out = lab.typed(&["ssh-config", name, "box"], b"");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    std::fs::write(&config, &out.stdout).unwrap();
    let mut cmd = Command::new(program);
    cmd.arg("-F").arg(&config).args(words).env("HOME", &lab.dir).current_dir(&lab.dir);
    cmd.env_remove("PODSSH_MUX_HOME").env_remove("SSH_AUTH_SOCK");
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd
}

/// A service that answers with `tag` and what it was sent.
fn echo(tag: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok((mut tcp, _)) = listener.accept() {
            std::thread::spawn(move || {
                let _ = tcp.write_all(tag.as_bytes());
                let mut piece = [0; 4096];
                while let Ok(n @ 1..) = tcp.read(&mut piece) {
                    if tcp.write_all(&piece[..n]).is_err() {
                        return;
                    }
                }
            });
        }
    });
    port
}

fn says(port: u16, words: &str) -> Option<String> {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).ok()?;
    tcp.set_read_timeout(Some(SOON)).unwrap();
    tcp.write_all(words.as_bytes()).ok()?;
    tcp.shutdown(Shutdown::Write).ok()?;
    let mut got = String::new();
    tcp.read_to_string(&mut got).ok()?;
    Some(got)
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn listens(port: u16) -> bool {
    TcpStream::connect(("127.0.0.1", port)).is_ok()
}

/// Ends its ssh with the test.
struct Stays(Child);

impl Drop for Stays {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Each client finds a machine by its name and by its alias, and the words of
/// a mux of one host work for it too.
#[test]
fn every_client_finds_a_machine_by_its_name() {
    let Some(lab) = Lab::new(1) else { return };
    lab.add("M \u{f6} 2", &["--alias", "two"]);
    // A name that no machine has, and no mux of a host.
    assert_eq!(lab.typed(&["exec", "nobody", "true"], b"").status.code(), Some(78));
    let result = lab.dir.join("result");
    let file = result.display().to_string();
    let read = || -> Value { serde_json::from_slice(&std::fs::read(&result).unwrap()).unwrap() };
    // Nothing runs yet, and a command starts the home; a question does not.
    assert_eq!(lab.typed(&["check", "m1"], b"").status.code(), Some(69));
    assert!(lab.processes().is_empty());
    for name in ["m1", "M \u{f6} 2", "two"] {
        let out = lab.typed(&["exec", "--result", &file, name, "cat; echo err >&2; exit 4"], b"in");
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(4), "in".into()), "{name}: {}", text(&out.stderr));
        // A client that waits 2 s for a login says so, as on a busy host.
        let err = text(&out.stderr);
        let err: Vec<&str> = err.lines().filter(|l| !l.starts_with("podssh mux: waiting for ")).collect();
        assert_eq!(err, ["err"], "{name}");
        assert_eq!((&read()["exit_code"], &read()["sent"]), (&4.into(), &true.into()));
    }
    lab.all_up();
    // What the next login saves its round trips by is kept in the home.
    for kept in ["kex-first.txt", "accepted-keys.txt"] {
        assert!(lab.home.file("cache").join(kept).exists(), "{kept} is not kept");
    }
    let out = lab.typed(&["check", "two"], b"");
    let pid = lab.pid(Who::All);
    assert!(text(&out.stdout).starts_with(&format!("running\t{pid}\t")), "{}", text(&out.stdout));
    for name in ["m1", "two"] {
        let out = stock(&lab, "ssh", name, &["box", "echo out; exit 3"]).output().unwrap();
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(3), "out\n".into()), "{name}: {}", text(&out.stderr));
    }
    // The process of the machines is killed: stock ssh waits for the next.
    lab.kill(pid);
    let out = stock(&lab, "ssh", "m1", &["box", "echo again"]).output().unwrap();
    assert_eq!(text(&out.stdout), "again\n", "{}", text(&out.stderr));
    lab.good(&["stop", "m1"]);
    let out = lab.typed(&["exec", "--result", &file, "m1", "true"], b"");
    assert_eq!((out.status.code(), &read()["reason_code"]), (Some(69), &"not_running".into()));
    assert_eq!((&read()["kind"], &read()["sent"]), (&"refused".into(), &false.into()));
    let out = stock(&lab, "ssh", "m1", &["box", "true"]).output().unwrap();
    assert!(text(&out.stderr).contains("was stopped"), "{}", text(&out.stderr));
}

fn row(lab: &Lab, port: u16) -> Value {
    let list = lab.ask(&["tunnel", "list"]).1;
    let mut rows = list["tunnels"].as_array().unwrap().iter();
    rows.find(|t| t["remote_port"] == port || t["local_port"] == port).cloned().unwrap_or_default()
}

/// The saved tunnels carry bytes, are back after a kill, and go over to a new
/// process with their open streams whole; the `-R` of a stock ssh stays with
/// its client.
#[test]
fn a_tunnel_carries_and_goes_over_to_a_new_process() {
    let Some(lab) = Lab::new(2) else { return };
    let (far, near, own) = (free_port(), free_port(), free_port());
    let far_spec = format!("{far}:127.0.0.1:{}", echo("r"));
    let near_spec = format!("{near}:127.0.0.1:{}", echo("l"));
    // One before the start, one while it runs, in the words of `forward`.
    assert_eq!(lab.good(&["tunnel", "add", "m1", "-R", &far_spec])["applied"], false);
    lab.start();
    wait("the far port is up", SOON, || (says(far, "x")? == "rx").then_some(()));
    let added = lab.good(&["forward", "add", "m2", "-L", &near_spec]);
    assert_eq!(added["tunnel"]["up"], true, "{added}");
    assert_eq!(says(near, "x").unwrap(), "lx");
    assert_eq!((&row(&lab, far)["up"], &row(&lab, far)["connections_total"]), (&true.into(), &1.into()));

    let mut stream = TcpStream::connect(("127.0.0.1", far)).unwrap();
    stream.set_read_timeout(Some(SOON)).unwrap();
    let mut asked = |word: &[u8]| {
        stream.write_all(word).unwrap();
        let mut got = vec![0; word.len()];
        stream.read_exact(&mut got).unwrap();
        got
    };
    assert_eq!(asked(b"a"), b"r");
    let ssh = ["-v", "-N", "-R", &format!("{own}:127.0.0.1:{}", echo("s")), "box"];
    let mut ssh = Stays(stock(&lab, "ssh", "m1", &ssh).spawn().unwrap());
    let mut lines = BufReader::new(ssh.0.stderr.take().unwrap()).lines().map_while(Result::ok);
    assert!(lines.any(|line| line.contains("remote forward success")), "ssh -R through the home");
    std::thread::spawn(move || lines.for_each(drop));
    assert_eq!(says(own, "x").unwrap(), "sx");

    let old = lab.pid(Who::All);
    for round in 0..3 {
        lab.good(&["restart"]);
        wait("the tunnels are up", SOON, || (says(far, "y")? == "ry" && says(near, "y")? == "ly").then_some(()));
        assert_eq!(says(own, "y").as_deref(), Some("sy"), "round {round}: the -R of the stock client");
        assert_eq!(asked(b"b").len(), 1, "round {round}: the open stream was cut");
    }
    assert!(alive(old), "it serves the stock client and the stream still");
    drop(ssh);
    drop(stream);
    wait("the first process ends with its last client", SOON, || (!alive(old)).then_some(()));

    // A change of another machine leaves the tunnels alone; a kill does not
    // end them.
    // On a busy host an answer can be late, and the row says that alone.
    let since =
        || wait("the row of the tunnel", SOON, || Some(row(&lab, far)["since"].clone()).filter(|s| !s.is_null()));
    let before = since();
    lab.good(&["change", "m2", "--ahead", "1"]);
    assert_eq!(since(), before);
    lab.kill(lab.pid(Who::All));
    wait("the tunnels are back", SOON, || (says(far, "z")? == "rz" && says(near, "z")? == "lz").then_some(()));
    lab.good(&["tunnel", "remove", "m1", "-R", &far.to_string()]);
    assert!(!listens(far), "the port is free once remove answers");
    lab.good(&["forward", "rm", "m2", "-L", &near_spec]);
    assert!(!listens(near));
}

/// A machine comes back under its name with another key and another address:
/// the command that waits runs on it, the old connection ends at once with
/// its command, and the old key is taken no more.
#[test]
fn a_new_key_and_address_are_used_at_once() {
    let Some(lab) = Lab::new(1) else { return };
    let away: Vec<String> = lab.words(1);
    lab.good(&["start", "--all"]);
    lab.all_up();
    let dir = lab.dir.join("second");
    std::fs::create_dir(&dir).unwrap();
    let second = sshd::start_with(&dir, &lab.dir.join("id.pub"), "SetEnv WHO=second\n").unwrap();
    let (runtime, home) = (runtime(), lab.home.clone());
    let run = |command: &'static str| {
        let home = home.clone();
        runtime.spawn(async move { exec(&home, "m1", command).await })
    };
    let marks = lab.dir.join("mark");
    let long: &'static str = Box::leak(format!("echo x >>{}; sleep 60", marks.display()).into_boxed_str());
    let old = run(long);
    wait("the old command runs", SOON, || marks.exists().then_some(()));
    // The address alone: nothing is there, so the next command waits.
    let began = Instant::now();
    lab.put(&["change", "m1"], &away);
    assert!(runtime.block_on(old).unwrap().is_err(), "the old connection was kept");
    assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
    let waits = run("echo $WHO");
    wait("it fails", SOON, || (lab.machine("m1")["failed_tries"].as_u64()? > 0).then_some(()));
    // The new address with the old key is refused, and never taken.
    lab.put(&["change", "m1"], &lab.words(second.port));
    let ended = runtime.block_on(waits).unwrap();
    assert!(ended.unwrap_err().contains("key"), "the old pin took a new key");
    let refused = lab.machine("m1");
    assert_eq!((&refused["state"], &refused["reason_code"]), (&"refused".into(), &"host_key_changed".into()));
    lab.put(&["change", "m1"], &away);
    let waits = run("echo $WHO");
    std::thread::sleep(Duration::from_millis(500));
    lab.put(&["change", "m1", "--host-key", &lab.key(&dir)], &lab.words(second.port));
    assert_eq!(runtime.block_on(waits).unwrap().unwrap(), Ran { code: 0, out: "second".into() });
}

/// Three failures of the first way, then the second; the status names it.
#[test]
fn a_further_way_is_taken_after_three_failures() {
    let Some(lab) = Lab::new(1) else { return };
    let tries = lab.dir.join("tries");
    let first = lab.program_way("first", &format!("echo x >>{}; echo 'no lease' >&2; exit 75\n", tries.display()));
    let quoted = lab.words(lab.port()).join(" ");
    lab.put(&["add", "two", "--host-key", &lab.key(&lab.dir), "--fallback", &quoted], &first);
    lab.good(&["start", "--all"]);
    lab.all_up();
    let row = lab.machine("two");
    assert_eq!((&row["way"], &row["way_name"]), (&"fallback".into(), &"fallback 1".into()), "{row}");
    assert_eq!(std::fs::read_to_string(&tries).unwrap().lines().count(), 3);
    assert_eq!(lab.machine("m1")["way"], "first");
    assert_eq!(runtime().block_on(exec(&lab.home, "two", "echo here")).unwrap().out, "here");
}

/// Twelve machines are dialed four at a time, and a program that says "sign
/// in again" is asked again by a start, whose wait gives its words.
#[test]
fn four_dials_at_once_and_a_start_asks_again_who_refused() {
    let Some(lab) = Lab::new(1) else { return };
    let log = lab.dir.join("dials");
    let script = format!("echo + >>{0}; sleep 0.4; echo - >>{0}; exit 75\n", log.display());
    let way = lab.program_way("slow", &script);
    for n in 0..12 {
        lab.put(&["add", &format!("away{n}"), "--host-key", &lab.key(&lab.dir)], &way);
    }
    let signed = lab.dir.join("signed-in");
    let program = mux_home_kit::program();
    let door = format!(
        "[ -e {} ] || {{ echo 'sign in again' >&2; exit 77; }}\nexec {program} pipe stdio tcp:127.0.0.1:{}\n",
        signed.display(),
        lab.port()
    );
    lab.put(&["add", "door", "--host-key", &lab.key(&lab.dir)], &lab.program_way("door", &door));
    lab.good(&["start", "--all"]);
    wait("each was dialed twice", SOON, || {
        (std::fs::read_to_string(&log).unwrap_or_default().matches('+').count() >= 24).then_some(())
    });
    let (mut now, mut most) = (0i32, 0);
    for line in std::fs::read_to_string(&log).unwrap().lines() {
        now += if line == "+" { 1 } else { -1 };
        most = most.max(now);
    }
    assert!((2..=4).contains(&most), "{most} dials at once");

    let refused = wait("it refuses", SOON, || Some(lab.machine("door")).filter(|m| m["state"] == "refused"));
    assert_eq!((&refused["reason_code"], &refused["dial_exit_code"]), (&"dial_refused".into(), &77.into()));
    let (code, said) = lab.ask(&["start", "door", "--wait", "20"]);
    assert_eq!((code, &said["reason_code"], &said["kind"]), (77, &"dial_refused".into(), &"refused".into()), "{said}");
    assert!(said["error"].as_str().unwrap().contains("sign in again"), "{said}");
    std::fs::write(&signed, "").unwrap();
    // With no wait too, long before its next try of its own, in a minute.
    lab.good(&["start", "door"]);
    wait("it is asked again", Duration::from_secs(12), || (lab.machine("door")["state"] == "up").then_some(()));
    lab.good(&["start", "door", "--wait", "20"]);
    let (code, said) = lab.ask(&["start", "away1", "--wait", "1"]);
    assert_eq!((code, &said["kind"]), (75, &"retry".into()), "{said}");
}

/// Stock clients come and go while the process changes: each command runs,
/// once.
#[test]
fn stock_clients_miss_no_change_of_the_process() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let ran = lab.dir.join("ran");
    let config = stock(&lab, "true", "m1", &[]);
    drop(config);
    let clients: Vec<_> = (0..4)
        .map(|who| {
            let (dir, ran) = (lab.dir.clone(), ran.clone());
            std::thread::spawn(move || -> Vec<(String, Output)> {
                let one = |n: usize| {
                    let word = format!("{who}-{n}");
                    let mut ssh = Command::new("ssh");
                    ssh.arg("-F").arg(dir.join("ssh_config")).args(["-n", "box"]);
                    ssh.arg(format!("echo {word} >>{}; echo {word}", ran.display())).env("HOME", &dir);
                    (word, ssh.output().unwrap())
                };
                (0..40).map(one).collect()
            })
        })
        .collect();
    for _ in 0..6 {
        lab.good(&["restart"]);
        std::thread::sleep(Duration::from_millis(300));
    }
    for client in clients {
        for (word, out) in client.join().unwrap() {
            assert_eq!(text(&out.stdout), format!("{word}\n"), "{}\n{}", text(&out.stderr), lab.log());
        }
    }
    let mut lines: Vec<String> = std::fs::read_to_string(&ran).unwrap().lines().map(String::from).collect();
    lines.sort();
    lines.dedup();
    assert_eq!(lines.len(), 160);
    assert_eq!(std::fs::read_to_string(&ran).unwrap().lines().count(), 160, "a command ran twice");
}
