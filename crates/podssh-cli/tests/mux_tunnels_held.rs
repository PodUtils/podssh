//! Who has a far port, and who carries it (#460), against OpenSSH's sshd: the
//! port that a dead session of a mux still holds is taken back, nobody else's
//! session is ever ended, and a helper carries the tunnels where sshd forbids
//! forwards. Where a host has no sshd each test says so and passes.
#![cfg(target_os = "linux")]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
#[path = "mux_tunnels/lab.rs"]
#[allow(dead_code)]
mod lab;
mod live_harness;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};
use std::time::{Duration, Instant};

use kit::{kit, noise, text, until, Kit};
use lab::{
    add, alive, away, bound, echo, far, free_port, kill, listens, median, program, remove, row, rows, says, server,
    spec, started, up, Line, NONE, STEADY,
};

/// Every packet of the connection is lost, and neither end is told. The far
/// sshd never notices (`ClientAliveInterval 0`) and keeps the port: it is
/// taken back from that session, which is ended.
#[test]
fn a_port_that_a_dead_session_of_ours_holds_is_taken_back() {
    let Some(mut k) = kit("tun-held", "ClientAliveInterval 0\nTCPKeepAlive no\n") else { return };
    let line = Line::new(k.port, NONE);
    k.port = line.port;
    let (local, ports) = (echo("e"), [free_port(), free_port(), free_port()]);
    let specs = ports.map(|port| spec(port, local));
    started(&k, &["-R", &specs[0], "-R", &specs[1], "-R", &specs[2]]);
    let mut dead = Vec::new();
    let mut took = away(&k, &ports, 3, |k| {
        std::thread::sleep(STEADY);
        dead.push(server(k));
        line.lose();
    });
    let (middle, worst) = median(&mut took);
    eprintln!("back from a dead session, n=3: median {middle:?}, worst {worst:?}");
    assert!(!dead.iter().any(|pid| alive(*pid)), "a dead session was left there");
    assert!(worst < Duration::from_secs(10), "{took:?}");
}

/// With `-R 0` the machine chooses the port, which is taken back as a named one
/// is, and stays the same.
#[test]
fn a_port_that_the_machine_chose_is_taken_back() {
    let Some(mut k) = kit("tun-chosen", "ClientAliveInterval 0\nTCPKeepAlive no\n") else { return };
    let line = Line::new(k.port, NONE);
    k.port = line.port;
    started(&k, &["-R", &spec(0, echo("e"))]);
    until("the tunnel is up", || rows(&k)[0]["up"] == true);
    let chosen = rows(&k)[0]["remote_port"].as_u64().unwrap() as u16;
    std::thread::sleep(STEADY);
    let dead = server(&k);
    line.lose();
    until("the dead session is ended", || !alive(dead));
    until("the tunnel is back", || says(chosen, "x").is_ok_and(|got| got == "ex"));
    assert_eq!(rows(&k)[0]["remote_port"], chosen);
}

/// The connection is lost and the machine cannot be asked: nobody knows whether
/// the port is free, and `remove` does not say that it is.
#[test]
fn a_port_of_a_machine_that_is_away_is_not_said_to_be_free() {
    let Some(mut k) = kit("tun-away", "") else { return };
    let (port, local) = (free_port(), echo("e"));
    started(&k, &["-R", &spec(port, local)]);
    until("the tunnel is up", || up(&k, port));
    let session = server(&k);
    k.stop_server();
    kill(session);
    until("the loss is seen", || !up(&k, port));
    let said = remove(&k, "R", &spec(port, local));
    assert_eq!((&said["ok"], &said["free"]), (&true.into(), &false.into()), "{said}");
}

/// A stock `ssh -N -R` of this user to the sshd of `k`, ended when it drops.
struct Stock(std::process::Child);

impl Stock {
    fn new(k: &Kit, words: &str) -> Stock {
        let config = k.dir.join("config");
        let mut ssh = std::process::Command::new("ssh");
        ssh.arg("-F").arg(config).args(["-N", "-o", "ExitOnForwardFailure=yes", "-R", words, &k.host]);
        Stock(ssh.stderr(std::process::Stdio::null()).spawn().unwrap())
    }
}

impl Drop for Stock {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A port that somebody else has is never taken: a program there, a stock
/// `ssh -R` of the same user to the same sshd, and the session of another mux
/// of this user. Those two are sessions of sshd as our own dead one is, and
/// only our mark is missing. The tunnel says who has it, and
/// is up by itself once it is free.
#[test]
fn a_port_of_somebody_else_is_waited_for() {
    let Some(k) = kit("tun-foreign", "") else { return };
    let Some(other) = kit("tun-foreign-2", "") else { return };
    started(&k, &[]);
    let (program, theirs) = (TcpListener::bind("127.0.0.1:0").unwrap(), free_port());
    let taken = program.local_addr().unwrap().port();
    started(&other, &["-R", &spec(theirs, echo("other"))]);
    until("the other mux has its tunnel", || up(&other, theirs));
    let session = server(&other);
    let stock = free_port();
    let ssh = Stock::new(&k, &format!("127.0.0.1:{stock}:127.0.0.1:{}", echo("stock")));
    until("the stock ssh has its port", || listens(stock));
    let local = echo("own");
    // The program is this test itself, so it comes last: a fault shows at the
    // sessions before it, and does not end the one who looks.
    for port in [theirs, stock, taken] {
        let said = add(&k, "R", &spec(port, local));
        assert_eq!((&said["ok"], &said["reason_code"]), (&false.into(), &"port_held".into()), "{said}");
        let row = row(&k, port);
        let want = (&"refused".into(), &"foreign".into(), &false.into());
        assert_eq!((&row["state"], &row["held_by"], &row["up"]), want, "{row}");
        let name = row["held_by_name"].as_str().unwrap();
        // A session of an sshd of root does not show its files.
        let program = format!("(pid {}, ", std::process::id());
        let named = if port == taken {
            name.contains(&program)
        } else {
            name.contains("sshd") || name.contains("another session")
        };
        assert!(named, "{name}");
    }
    std::thread::sleep(Duration::from_secs(3));
    assert!(alive(session) && says(theirs, "x").unwrap() == "otherx", "the other mux lost its tunnel");
    assert_eq!(says(stock, "x").unwrap(), "stockx", "the stock ssh lost its forward");
    // The same with a dead session of ours to end: that one only.
    kill(server(&k));
    until("each is asked for again", || rows(&k).iter().all(|row| row["held_by"] == "foreign"));
    assert!(alive(session) && says(theirs, "x").unwrap() == "otherx", "the other mux lost its tunnel");
    assert_eq!(says(stock, "x").unwrap(), "stockx", "the stock ssh lost its forward");
    let spare = TcpListener::bind("127.0.0.1:0").unwrap();
    let held = spec(spare.local_addr().unwrap().port(), local);
    assert_eq!(add(&k, "R", &held)["reason_code"], "port_held");
    assert_eq!(remove(&k, "R", &held)["free"], false, "a program has it");
    drop(ssh);
    until("the tunnel is up once the stock ssh ended", || says(stock, "x").is_ok_and(|got| got == "ownx"));
    drop(program);
    until("the tunnel is up once the program let go", || says(taken, "x").is_ok_and(|got| got == "ownx"));
    assert_eq!(remove(&other, "R", &spec(theirs, 1))["error"], "no such forward", "another target is another one");
    drop(other);
    until("the tunnel is up once the other mux ended", || says(theirs, "x").is_ok_and(|got| got == "ownx"));
}

/// Our own session that only stands still is not dead: a command runs on it.
/// Its port is waited for, and the command ends whole.
#[test]
fn a_session_of_ours_that_stands_still_is_not_ended() {
    let Some(k) = kit("tun-still", "TCPKeepAlive no\n") else { return };
    let port = free_port();
    started(&k, &["-R", &spec(port, echo("e"))]);
    until("the tunnel is up", || up(&k, port));
    let session = server(&k);
    let mark = k.dir.join("runs");
    let command = format!("touch {}; sleep 5; echo whole", mark.display());
    let running = k.mux(&["exec", "-n", &k.host, &command]).spawn().unwrap();
    until("the command runs", || mark.exists());
    // SAFETY: a signal to a process of this test's own sshd, which named it.
    let signal = |signal| assert_eq!(unsafe { libc::kill(session, signal) }, 0);
    signal(libc::SIGSTOP);
    let waits = |row: serde_json::Value| {
        row["last_error"].as_str().is_some_and(|e| e.contains("our connection before this one"))
    };
    until("the new connection finds the port held", || waits(row(&k, port)));
    // Some more tries, each of which looks who has it.
    std::thread::sleep(Duration::from_secs(5));
    assert!(alive(session) && waits(row(&k, port)), "{}", row(&k, port));
    signal(libc::SIGCONT);
    let out = kit::waited(running, "the command");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "whole\n".to_string()), "{}", text(&out.stderr));
    until("the tunnel is back", || says(port, "x").is_ok_and(|got| got == "ex"));
}

/// The settings of an sshd that forbids forwards, in a session that finds
/// `programs` and nothing else.
fn forbidding(name: &str, rule: &str, programs: &[(&str, &str)]) -> Option<Kit> {
    let bin = std::env::temp_dir().join(format!("podssh-me-bin-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin).unwrap();
    cleanup::at_test_end(&bin);
    for (word, path) in programs {
        std::os::unix::fs::symlink(path, bin.join(word)).unwrap();
    }
    let mut kit = kit(name, &format!("{rule}\nMaxStartups 100\nTCPKeepAlive no\nSetEnv PATH={}\n", bin.display()))?;
    kit.also.push(bin);
    Some(kit)
}

/// What a helper needs of the system, each where this system has it.
fn system() -> Vec<(&'static str, &'static str)> {
    let places = [
        ("sh", ["/bin/sh", "/usr/bin/sh"]),
        ("id", ["/usr/bin/id", "/bin/id"]),
        ("tr", ["/usr/bin/tr", "/bin/tr"]),
        ("ls", ["/usr/bin/ls", "/bin/ls"]),
        ("sleep", ["/usr/bin/sleep", "/bin/sleep"]),
        ("cat", ["/usr/bin/cat", "/bin/cat"]),
    ];
    let there = |path: &&str| std::path::Path::new(path).exists();
    places.into_iter().map(|(word, at)| (word, at.into_iter().find(there).expect(word))).collect()
}

/// An sshd that forbids forwards: the helper carries them, podssh itself or
/// python3, with each promise of a tunnel kept.
#[test]
fn a_helper_carries_the_tunnels_where_sshd_forbids_them() {
    let helpers = [("podssh", env!("CARGO_BIN_EXE_podssh")), ("python3", "/usr/bin/python3")];
    let rules = ["DisableForwarding yes", "AllowTcpForwarding no"];
    std::thread::scope(|scope| {
        for (helper, rule) in helpers.into_iter().zip(rules) {
            scope.spawn(move || by_helper(helper, rule));
        }
    });
}

fn by_helper((word, path): (&str, &str), rule: &str) {
    let programs = [system(), vec![(word, path)]].concat();
    let Some(mut k) = forbidding(&format!("tun-{word}"), rule, &programs) else { return };
    let line = Line::new(k.port, NONE);
    k.port = line.port;
    let (one, two) = (free_port(), free_port());
    started(&k, &["-R", &spec(one, echo("")), "-R", &spec(two, echo("b"))]);
    until("both are up", || up(&k, one) && up(&k, two));
    let running = text(&k.exec(&["-n", &k.host, "cat /proc/[0-9]*/cmdline"], b"").stdout);
    assert!(running.contains(if word == "podssh" { "mux\0helper" } else { "b64decode" }), "{word}");

    // Whole, both ways at once, 32 MiB each.
    let data = noise(32 << 20);
    let mut stream = far(one).unwrap();
    let mut read = stream.try_clone().unwrap();
    let sent = data.clone();
    let writer = std::thread::spawn(move || {
        stream.write_all(&sent).unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
    });
    let mut got = Vec::new();
    read.read_to_end(&mut got).unwrap();
    writer.join().unwrap();
    assert!(got == data, "{word}: {} of {} bytes, or other ones", got.len(), data.len());

    // Many short ones; a program that never reads for longer than fastssh
    // waited before it dropped bytes; then each byte is still there.
    std::thread::scope(|scope| {
        for lane in 0..10 {
            scope.spawn(move || {
                (0..10).for_each(|n| assert_eq!(says(two, &format!("{lane}/{n}")).unwrap(), format!("b{lane}/{n}")))
            });
        }
    });
    let whole = data[..24 << 20].to_vec();
    let want = whole.clone();
    let (tell, told) = std::sync::mpsc::channel();
    let tell = std::sync::Mutex::new(tell);
    let late = program(move |mut stream| {
        std::thread::sleep(Duration::from_secs(35));
        let mut got = Vec::new();
        stream.read_to_end(&mut got).unwrap();
        tell.lock().unwrap().send(got == want).unwrap();
    });
    // Free now: one of the many connections before could hold a port that was
    // free at the beginning.
    let three = free_port();
    let added = add(&k, "R", &spec(three, late));
    assert_eq!(added["ok"], true, "{word}: {added}");
    let mut slow = far(three).unwrap();
    let writing = std::thread::spawn(move || {
        slow.write_all(&whole).unwrap();
        slow.shutdown(Shutdown::Write).unwrap();
        slow
    });
    std::thread::sleep(Duration::from_secs(1));
    let begun = Instant::now();
    assert_eq!(says(two, "beside").unwrap(), "bbeside");
    assert!(begun.elapsed() < Duration::from_secs(5), "{word}: {:?} beside a slow program", begun.elapsed());
    assert_eq!(told.recv_timeout(Duration::from_secs(60)), Ok(true), "{word}: bytes were lost on a slow stream");
    drop(writing.join().unwrap());

    // A port that is taken, a target that is down, a free port at once.
    let program = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = program.local_addr().unwrap().port();
    let nobody = free_port();
    assert_eq!(add(&k, "R", &spec(taken, nobody))["reason_code"], "port_held");
    assert_eq!(row(&k, taken)["held_by"], "foreign", "{}", row(&k, taken));
    drop(program);
    until("it is up once it is free", || up(&k, taken));
    assert!(matches!(far(taken).unwrap().read(&mut [0; 8]), Ok(0) | Err(_)));
    assert_eq!(row(&k, taken)["reason_code"], "forward_target_down");
    assert_eq!(remove(&k, "R", &spec(taken, nobody))["free"], true);
    assert!(!bound(taken), "{word}: still held after remove");

    // A connection to the machine's loopback, and to nowhere else.
    let listen = free_port();
    assert_eq!(add(&k, "L", &format!("{listen}:127.0.0.1:{two}"))["ok"], true);
    assert_eq!(says(listen, "x").unwrap(), "bx");

    // Back after a kill, and after a loss that the far side never sees: the
    // helper of the dead session has the port then.
    kill(server(&k));
    until("back after a kill", || says(two, "x").is_ok_and(|got| got == "bx"));
    let dead = server(&k);
    until("each is up", || up(&k, one) && up(&k, two) && up(&k, three));
    line.lose();
    let begun = Instant::now();
    until("back from a dead session", || says(two, "x").is_ok_and(|got| got == "bx"));
    eprintln!("{word}: back from a dead session after {:?}", begun.elapsed());
    assert!(!alive(dead), "{word}: the dead session was left there");
}

/// A machine that forbids forwards and has no program that could carry them:
/// the tunnel says what is missing.
#[test]
fn a_machine_with_no_helper_says_what_is_missing() {
    let Some(k) = forbidding("tun-bare", "AllowTcpForwarding no", &system()) else { return };
    started(&k, &[]);
    let said = add(&k, "R", &spec(free_port(), 1));
    assert_eq!((&said["reason_code"], &said["kind"]), (&"forward_refused".into(), &"refused".into()), "{said}");
    assert!(said["error"].as_str().unwrap().contains("neither podssh nor python3"), "{said}");
    assert_eq!(rows(&k)[0]["state"], "refused");
}

/// For 45 s each packet is lost, those of new connections too. The tunnels
/// are back a moment after the end of it.
#[test]
#[ignore = "it takes a minute"]
fn tunnels_are_back_after_a_long_break() {
    let Some(mut k) = kit("tun-break", "ClientAliveInterval 0\nTCPKeepAlive no\n") else { return };
    let line = Line::new(k.port, NONE);
    k.port = line.port;
    let (local, ports) = (echo("e"), [free_port(), free_port(), free_port()]);
    let specs = ports.map(|port| spec(port, local));
    started(&k, &["-R", &specs[0], "-R", &specs[1], "-R", &specs[2]]);
    until("each tunnel is up", || ports.iter().all(|port| up(&k, *port)));
    std::thread::sleep(STEADY);
    let dead = server(&k);
    line.close();
    std::thread::sleep(Duration::from_secs(45));
    assert!(ports.iter().all(|port| listens(*port)) && alive(dead), "the far side noticed the break");
    line.lose();
    let begun = Instant::now();
    for port in ports {
        until("the tunnel is back", || says(port, "x").is_ok_and(|got| got == "ex"));
    }
    eprintln!("back after a break of 45 s: {:?} after its end", begun.elapsed());
    assert!(!alive(dead), "the dead session was left there");
}
