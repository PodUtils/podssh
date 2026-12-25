//! A mux of a home whose connection is lost, stands still or is away for a
//! while (#458), as processes against OpenSSH's sshd. Where a host has no
//! sshd each test says so and passes.
#![cfg(unix)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;

use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use kit::{kit, object, ran, text, until, waited, Kit};

fn signal(pid: i32, signal: i32) {
    // SAFETY: a signal to a process of this test's own sshd.
    assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
}

/// The sshd process of the connection that new commands get now.
fn server(k: &Kit) -> i32 {
    text(&k.exec(&["-n", &k.host, "echo $PPID"], b"").stdout).trim().parse().unwrap()
}

/// Whether `pid` ended: gone, or waiting for its parent to read its status.
fn ended(pid: i32) -> bool {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    // SAFETY: signal 0 asks only whether the process is there.
    let gone = unsafe { libc::kill(pid, 0) } != 0;
    gone || stat.rsplit(')').next().is_some_and(|rest| rest.trim_start().starts_with('Z'))
}

/// `command` in the background, once it runs: it says so by a file.
fn running(k: &Kit, name: &str, command: &str) -> Child {
    let mark = k.dir.join(name);
    let command = format!("touch {}; {command}", mark.display());
    let result = k.dir.join(format!("{name}.json"));
    let words = ["exec", "-n", "--result", result.to_str().unwrap(), &k.host, &command];
    let child = k.mux(&words).stdout(Stdio::piped()).spawn().unwrap();
    until("the command runs", || mark.exists());
    child
}

/// The server's process of the connection is killed with a command on it. The
/// command ends with 255 and says that it may still run; the next one, given
/// at once, runs. Twenty times on one mux.
#[test]
fn a_killed_connection_ends_its_command_and_the_next_one_runs() {
    let Some(k) = kit("killed", "MaxStartups 100\n") else { return };
    k.started(&[]);
    let pid = k.pid();
    let mut took = Vec::new();
    for n in 0..20 {
        let name = format!("run{n}");
        let sshd = server(&k);
        let lost = running(&k, &name, "sleep 30");
        signal(sshd, libc::SIGKILL);
        // Until the process let its socket go, a command goes out on it, and
        // nobody can tell that it is lost.
        until("the server's process ended", || ended(sshd));
        let begun = Instant::now();
        let back = k.exec(&["-n", &k.host, "echo back"], b"");
        took.push(begun.elapsed());
        if begun.elapsed() > Duration::from_secs(1) {
            eprintln!("round {n} took {:?}: {:?}, {}", begun.elapsed(), text(&back.stderr), row(&k));
        }
        assert_eq!(text(&back.stdout), "back\n", "round {n}: {}", text(&back.stderr));
        let lost = waited(lost, "the lost command");
        assert_eq!(lost.status.code(), Some(255), "{}", text(&lost.stderr));
        assert!(text(&lost.stderr).contains("may still run there"), "{}", text(&lost.stderr));
        let got = object(&k.dir.join(format!("{name}.json")));
        assert_eq!((&got["lost"], &got["sent"]), (&true.into(), &true.into()), "{got}");
    }
    took.sort();
    eprintln!("the next command after a kill: median {:?}, worst {:?}", took[10], took[19]);
    assert!(took[19] < Duration::from_secs(5), "{took:?}");
    assert_eq!(k.pid(), pid, "the mux itself lived on");
}

/// The server's process stands still for 20 s: the command on it says that it
/// waits, then gives all its output, and so does one that was sent before
/// anybody could see the silence; a command given once it is seen runs beside
/// them, on another connection.
#[test]
fn a_connection_that_stands_still_keeps_its_command() {
    let Some(k) = kit("still", "") else { return };
    k.started(&[]);
    let sshd = server(&k);
    let slow = running(&k, "slow", "for i in 1 2 3 4 5; do echo $i; sleep 4; done; echo end");
    signal(sshd, libc::SIGSTOP);
    let stopped = Instant::now();
    // A session waits open there, so this one goes out at once, and is never
    // sent a second time.
    let early = k.mux(&["exec", "-n", &k.host, "echo early"]).spawn().unwrap();
    until("new commands have a connection", || row(&k)["connections"] == 2 && row(&k)["state"] == "up");
    eprintln!("new commands had a connection after {:?}", stopped.elapsed());
    assert!(stopped.elapsed() < Duration::from_secs(8), "{:?}", stopped.elapsed());
    let mut beside = 0;
    while stopped.elapsed() < Duration::from_secs(20) {
        let out = k.exec(&["-n", &k.host, "echo beside"], b"");
        assert_eq!(text(&out.stdout), "beside\n", "{}", text(&out.stderr));
        beside += 1;
        std::thread::sleep(Duration::from_millis(200));
    }
    signal(sshd, libc::SIGCONT);
    let out = waited(slow, "the slow command");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "1\n2\n3\n4\n5\nend\n".into()));
    assert!(text(&out.stderr).contains("no answer from box for"), "{}", text(&out.stderr));
    assert!(beside > 10, "{beside} commands beside it");
    let early = waited(early, "the early command");
    assert_eq!((early.status.code(), text(&early.stdout)), (Some(0), "early\n".into()), "{}", text(&early.stderr));
    until("one connection is left", || row(&k)["connections"] == 1);
    assert_eq!(row(&k)["drops"], 0);
}

/// A command waits for a machine that is away as long as it takes, or for
/// its ConnectTimeout, then gives 75 and was not sent; `start` waits too.
#[test]
fn a_command_waits_for_a_machine_that_is_away() {
    let Some(mut k) = kit("away", "MaxStartups 100\n") else { return };
    k.started(&[]);
    let sshd = server(&k);
    k.stop_server();
    signal(sshd, libc::SIGKILL);
    until("the loss is seen", || row(&k)["state"] != "up");
    let result = k.dir.join("late.json");
    let words = ["-n", "-o", "ConnectTimeout=3", "--result", result.to_str().unwrap(), &k.host, "true"];
    let begun = Instant::now();
    let late = k.exec(&words, b"");
    assert_eq!(late.status.code(), Some(75), "{}", text(&late.stderr));
    assert!((2..6).contains(&begun.elapsed().as_secs()), "{:?}", begun.elapsed());
    let said = text(&late.stderr);
    assert!(said.contains("waiting for box") && said.contains("Connection refused"), "{said}");
    let got = object(&result);
    assert_eq!((&got["sent"], &got["kind"]), (&false.into(), &"retry".into()), "{got}");
    let waits = k.mux(&["exec", "-n", &k.host, "echo here"]).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    k.start_server();
    let out = waited(waits, "the command that waits");
    assert_eq!(text(&out.stdout), "here\n", "{}", text(&out.stderr));
    let row = row(&k);
    assert_eq!((&row["state"], &row["drops"]), (&"up".into(), &1.into()), "{row}");
}

/// Each packet of the server's port is dropped while it lives.
struct Break(String);

impl Break {
    fn begin(port: u16) -> Break {
        let broken = Break(port.to_string());
        broken.rule("-I");
        broken
    }

    fn rule(&self, act: &str) {
        for side in ["--dport", "--sport"] {
            let words = ["-n", "iptables", "-w", act, "INPUT", "-i", "lo", "-p", "tcp", side, &self.0, "-j", "DROP"];
            assert!(std::process::Command::new("sudo").args(words).status().unwrap().success());
        }
    }
}

impl Drop for Break {
    fn drop(&mut self) {
        self.rule("-D");
    }
}

/// The network is away for 45 s: the command that runs gives all its output,
/// and one that is given meanwhile waits, says why, and runs. By hand, where
/// sudo asks for no password: `-- --ignored break_of_45_s`.
#[test]
#[ignore = "needs sudo and iptables"]
fn a_break_of_45_s_loses_no_command() {
    let Some(k) = kit("break", "MaxStartups 100\n") else { return };
    k.started(&[]);
    let slow = running(&k, "slow", "for i in 1 2 3 4 5 6; do echo $i; sleep 10; done; echo end");
    let broken = Break::begin(k.port);
    let begun = Instant::now();
    until("the silence is seen", || row(&k)["state"] == "silent");
    let seen = begun.elapsed();
    let waits = k.mux(&["exec", "-n", &k.host, "echo meanwhile"]).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(45).saturating_sub(begun.elapsed()));
    let before = row(&k);
    drop(broken);
    let back = Instant::now();
    let out = waited(waits, "the command that waits");
    let back = back.elapsed();
    assert_eq!(text(&out.stdout), "meanwhile\n", "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("waiting for box"), "{}", text(&out.stderr));
    let slow = waited(slow, "the slow command");
    assert_eq!(text(&slow.stdout), "1\n2\n3\n4\n5\n6\nend\n", "{}", text(&slow.stderr));
    assert_eq!((slow.status.code(), &row(&k)["drops"]), (Some(0), &0.into()));
    eprintln!("silent after {seen:?}; the waiting command ran {back:?} after the end of the break; before it: {before}");
}

/// The machine's row, as `status` gives it on the local stream.
fn row(k: &Kit) -> serde_json::Value {
    use std::io::{Read, Write};
    let mut stream = std::os::unix::net::UnixStream::connect(k.socket()).unwrap();
    let body = br#"{"schema":1,"op":"status"}"#;
    let mut frame = vec![1];
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.extend_from_slice(body);
    stream.write_all(&frame).unwrap();
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).unwrap();
    serde_json::from_slice(&reply[5..]).unwrap()
}

/// `-L` of `start` and of `forward add` serve over the next connection, a
/// stream that is open is work, and `--no-reconnect` ends with the first.
#[test]
fn forwards_live_longer_than_their_connection() {
    let Some(k) = kit("forwards", "MaxStartups 100\n") else { return };
    let free = || std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let (one, two) = (free(), free());
    let spec = |port: u16| format!("127.0.0.1:{port}:127.0.0.1:{}", k.port);
    k.started(&["-L", &spec(one)]);
    let add = ran(k.mux(&["forward", "add", "-L", &spec(two), &k.host]), b"");
    assert_eq!(add.status.code(), Some(0), "{}", text(&add.stderr));
    // sshd's own line comes back through the forward.
    let line = |port: u16| {
        use std::io::Read;
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut got = [0; 8];
        stream.read_exact(&mut got).unwrap();
        assert_eq!(&got, b"SSH-2.0-");
    };
    for _ in 0..3 {
        line(one);
        line(two);
        signal(server(&k), libc::SIGKILL);
    }
    line(one);
    assert_eq!(ran(k.mux(&["stop", &k.host]), b"").status.code(), Some(0));
    until("the mux ended", || ran(k.mux(&["check", &k.host]), b"").status.code() == Some(69));

    k.started(&["--no-reconnect"]);
    signal(server(&k), libc::SIGKILL);
    until("the mux ended with its connection", || ran(k.mux(&["check", &k.host]), b"").status.code() == Some(69));
}

/// A machine that refuses for good ends `start` with its reason and the
/// code of the contract, and no mux stays.
#[test]
fn a_refusal_ends_the_start_with_its_reason() {
    let Some(k) = kit("refused", "") else { return };
    std::fs::write(k.dir.join("key.pub"), "").unwrap();
    let begun = Instant::now();
    let out = k.start(&[]);
    assert_eq!(out.status.code(), Some(77), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("Permission denied"), "{}", text(&out.stderr));
    assert!(begun.elapsed() < Duration::from_secs(5), "{:?}", begun.elapsed());
    assert_eq!(ran(k.mux(&["check", &k.host]), b"").status.code(), Some(69));
}
