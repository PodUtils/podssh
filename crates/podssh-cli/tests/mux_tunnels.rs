//! The standing tunnels of a mux (#460) as processes, against OpenSSH's
//! sshd. Where a host has no sshd each test says so and passes.
#![cfg(target_os = "linux")]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
#[path = "mux_tunnels/lab.rs"]
mod lab;
mod live_harness;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};
use std::time::{Duration, Instant};

use kit::{kit, noise, ran, text, until, Kit};
use lab::{add, bound, echo, far, free_port, listens, program, remove, row, rows, says, status, Line};

const NONE: Duration = Duration::ZERO;
/// The link waits longer after a connection that lived for less than ten
/// seconds, and does not replace two for a silence within ten.
const STEADY: Duration = Duration::from_secs(11);

fn spec(remote: u16, local: u16) -> String {
    format!("{remote}:127.0.0.1:{local}")
}

/// The sshd process of the connection that new commands get now.
fn server(k: &Kit) -> i32 {
    text(&k.exec(&["-n", &k.host, "echo $PPID"], b"").stdout).trim().parse().unwrap()
}

fn kill(pid: i32) {
    // SAFETY: a signal to a process of this test's own sshd, which named it.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only asks.
    unsafe { libc::kill(pid, 0) == 0 }
}

fn up(k: &Kit, port: u16) -> bool {
    row(k, port)["up"] == true
}

fn median(took: &mut [Duration]) -> (Duration, Duration) {
    took.sort();
    (took[took.len() / 2], took[took.len() - 1])
}

/// Three `-R`, with a stream on the first: the others are added and removed,
/// one is moved, and the stream goes on whole. A removed port is free as
/// soon as `remove` answers, the same tunnel again is no error, and a moved
/// one keeps its open streams.
#[test]
fn tunnels_come_and_go_beside_a_stream() {
    let Some(k) = kit("tun-three", "") else { return };
    let (one, two, three) = (free_port(), free_port(), free_port());
    k.started(&["-R", &spec(one, echo("a"))]);
    until("the first tunnel is up", || up(&k, one));
    let data = noise(8 << 20);
    let mut stream = far(one).unwrap();
    let mut read = stream.try_clone().unwrap();
    let reader = std::thread::spawn(move || {
        let mut got = Vec::new();
        read.read_to_end(&mut got).unwrap();
        got
    });
    for (round, piece) in data.chunks(1 << 20).enumerate() {
        stream.write_all(piece).unwrap();
        let (b, c) = (echo("b"), echo("c"));
        for (port, local) in [(two, b), (three, c)] {
            assert_eq!(add(&k, "R", &spec(port, local))["tunnel"]["up"], true, "round {round}");
            assert_eq!(add(&k, "R", &spec(port, local))["ok"], true, "the same one again");
        }
        assert_eq!(says(two, "x").unwrap(), "bx");
        let mut held = far(two).unwrap();
        held.read_exact(&mut [0]).unwrap();
        assert_eq!(add(&k, "R", &spec(two, c))["ok"], true, "moved");
        assert_eq!(says(two, "x").unwrap(), "cx");
        held.write_all(b"y").unwrap();
        held.shutdown(Shutdown::Write).unwrap();
        let mut rest = String::new();
        held.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "y", "the open stream stayed where it was");
        for (port, local) in [(two, c), (three, c)] {
            assert_eq!(remove(&k, "R", &spec(port, local))["free"], true);
            assert!(!bound(port), "round {round}: the port is still held after remove");
        }
        assert_eq!(remove(&k, "R", &spec(two, c))["error"], "no such forward");
    }
    stream.shutdown(Shutdown::Write).unwrap();
    let got = reader.join().unwrap();
    assert!(got[0] == b'a' && got[1..] == data, "{} bytes came back", got.len());
    assert_eq!(rows(&k).len(), 1);
    let row = row(&k, one);
    assert_eq!((&row["connections_total"], &row["kind"], &row["last_error"]), (&1.into(), &"R".into(), &().into()));
}

/// How long three tunnels are away after `break_` of the connection, each
/// time the three together.
fn away(k: &Kit, ports: &[u16; 3], rounds: usize, mut break_: impl FnMut(&Kit)) -> Vec<Duration> {
    (0..rounds)
        .map(|round| {
            let begun = Instant::now();
            while !ports.iter().all(|port| up(k, *port)) {
                assert!(begun.elapsed() < kit::LIMIT, "round {round}: {:?} {}", rows(k), status(k));
                std::thread::sleep(Duration::from_millis(20));
            }
            break_(k);
            let begun = Instant::now();
            // The far listeners go with the old session, then come again.
            let all = |up: bool| {
                while !ports.iter().all(|port| listens(*port) == up) {
                    assert!(begun.elapsed() < kit::LIMIT, "round {round}: {:?} {}", rows(k), status(k));
                    std::thread::sleep(Duration::from_millis(2));
                }
            };
            all(false);
            all(true);
            let back = begun.elapsed();
            for port in ports {
                until("the tunnel carries", || says(*port, "x").is_ok_and(|got| got == "ex"));
            }
            back
        })
        .collect()
}

/// The far session is killed after it was steady: all are back without a
/// command. Ten muxes at the same time, twice each. Then the mux itself is
/// killed, and started again.
#[test]
fn tunnels_are_back_after_their_connection_is_killed() {
    let measured = |delay: Duration| -> Vec<(Vec<Duration>, Duration)> {
        let lanes = |lane: usize| {
            let name = format!("tun-killed-{}-{lane}", delay.as_millis());
            let mut k = kit(&name, "")?;
            k.port = Line::new(k.port, delay).port;
            let (local, ports) = (echo("e"), [free_port(), free_port(), free_port()]);
            let specs = ports.map(|port| spec(port, local));
            let words = ["-R", &specs[0], "-R", &specs[1], "-R", &specs[2]];
            k.started(&words);
            let session = away(&k, &ports, 2, |k| {
                std::thread::sleep(STEADY);
                kill(server(k));
            });
            kill(k.pid());
            let begun = Instant::now();
            k.started(&words);
            while !ports.iter().all(|port| listens(*port)) {
                assert!(begun.elapsed() < kit::LIMIT, "{:?}", rows(&k));
                std::thread::sleep(Duration::from_millis(2));
            }
            Some((session, begun.elapsed()))
        };
        std::thread::scope(|scope| {
            let running: Vec<_> = (0..10).map(|lane| scope.spawn(move || lanes(lane))).collect();
            running.into_iter().flat_map(|lane| lane.join().unwrap()).collect()
        })
    };
    for (name, delay, limit) in [("no delay", NONE, 2), ("145 ms each way", Duration::from_millis(145), 4)] {
        let runs = measured(delay);
        if runs.is_empty() {
            return;
        }
        let (sessions, mut starts): (Vec<_>, Vec<_>) = runs.into_iter().unzip();
        let mut took = sessions.concat();
        let (middle, worst) = median(&mut starts);
        eprintln!(
            "back after a kill of the mux and a new start, {name}, n={}: median {middle:?}, worst {worst:?}",
            starts.len()
        );
        let (middle, worst) = median(&mut took);
        eprintln!("back after a kill, {name}, n={}: median {middle:?}, worst {worst:?}", took.len());
        assert!(worst < Duration::from_secs(limit), "{name}: {took:?}");
    }
}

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
    k.started(&["-R", &specs[0], "-R", &specs[1], "-R", &specs[2]]);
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

/// A port that somebody else has is never taken: a program there, and the
/// session of another mux of the same user. The tunnel says who has it, and
/// is up by itself once it is free.
#[test]
fn a_port_of_somebody_else_is_waited_for() {
    let Some(k) = kit("tun-foreign", "") else { return };
    let Some(other) = kit("tun-foreign-2", "") else { return };
    k.started(&[]);
    let (program, theirs) = (TcpListener::bind("127.0.0.1:0").unwrap(), free_port());
    let taken = program.local_addr().unwrap().port();
    other.started(&["-R", &spec(theirs, echo("other"))]);
    until("the other mux has its tunnel", || up(&other, theirs));
    let session = server(&other);
    let local = echo("own");
    for port in [taken, theirs] {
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
    drop(program);
    until("the tunnel is up once the program let go", || says(taken, "x").is_ok_and(|got| got == "ownx"));
    assert_eq!(remove(&other, "R", &spec(theirs, 1))["error"], "no such forward", "another target is another one");
    drop(other);
    until("the tunnel is up once the other mux ended", || says(theirs, "x").is_ok_and(|got| got == "ownx"));
}

/// Much both ways at once, a half close, many short connections, a target
/// that is down, and a slow one beside a fast one.
#[test]
fn the_streams_of_a_tunnel_are_whole_and_apart() {
    let Some(k) = kit("tun-streams", "") else { return };
    k.started(&[]);
    let echoed = free_port();
    assert_eq!(add(&k, "R", &spec(echoed, echo("")))["ok"], true);

    // 64 MiB each way at once.
    let data = noise(64 << 20);
    let mut stream = far(echoed).unwrap();
    let mut read = stream.try_clone().unwrap();
    let sent = data.clone();
    let writer = std::thread::spawn(move || {
        stream.write_all(&sent).unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
    });
    let mut got = Vec::new();
    read.read_to_end(&mut got).unwrap();
    writer.join().unwrap();
    assert!(got == data, "{} of {} bytes, or other ones", got.len(), data.len());

    // 200 short ones, 20 at a time.
    std::thread::scope(|scope| {
        for lane in 0..20 {
            scope.spawn(move || {
                for n in 0..10 {
                    let word = format!("{lane}/{n}");
                    assert_eq!(says(echoed, &word).unwrap(), word);
                }
            });
        }
    });
    until("each stream is over", || row(&k, echoed)["connections_open"] == 0);
    assert_eq!(row(&k, echoed)["connections_total"], 201);

    // Nothing listens here: the far side sees the end at once.
    let down = free_port();
    let nobody = free_port();
    assert_eq!(add(&k, "R", &spec(down, nobody))["ok"], true);
    let begun = Instant::now();
    let got = far(down).unwrap().read(&mut [0; 8]);
    assert!(matches!(got, Ok(0) | Err(_)) && begun.elapsed() < Duration::from_secs(2), "{got:?} {:?}", begun.elapsed());
    let said = row(&k, down);
    assert_eq!((&said["up"], &said["reason_code"]), (&true.into(), &"forward_target_down".into()));
    assert!(said["last_error"].as_str().unwrap().contains(&nobody.to_string()), "{said}");

    // A program that never reads holds its own stream only.
    let slow = free_port();
    let stuck = program(|stream| {
        std::thread::sleep(Duration::from_secs(60));
        drop(stream);
    });
    assert_eq!(add(&k, "R", &spec(slow, stuck))["ok"], true);
    let mut full = far(slow).unwrap();
    full.set_write_timeout(Some(Duration::from_secs(3))).unwrap();
    let wrote = (0..256).take_while(|_| full.write_all(&data[..1 << 20]).is_ok()).count();
    assert!(wrote < 256, "the slow program was never too slow");
    let begun = Instant::now();
    assert_eq!(says(echoed, "beside").unwrap(), "beside");
    assert_eq!(text(&k.exec(&["-n", &k.host, "echo ok"], b"").stdout), "ok\n");
    assert!(begun.elapsed() < Duration::from_secs(2), "{:?} beside a slow program", begun.elapsed());
}

/// `-L` and `-D` live longer than their connection too, and a port of this
/// host that is taken is waited for.
#[test]
fn local_tunnels_stand_too() {
    let Some(k) = kit("tun-local", "") else { return };
    let (target, listen) = (echo("t"), free_port());
    k.started(&[]);
    let words = format!("{listen}:127.0.0.1:{target}");
    assert_eq!(add(&k, "L", &words)["tunnel"]["up"], true);
    kill(server(&k));
    assert_eq!(says(listen, "x").unwrap(), "tx");
    assert_eq!(remove(&k, "L", &words)["ok"], true);
    assert!(!bound(listen));

    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let said = add(&k, "L", &format!("127.0.0.1:{port}:127.0.0.1:{target}"));
    assert_eq!((&said["ok"], &said["reason_code"]), (&false.into(), &"port_held".into()), "{said}");
    drop(taken);
    until("the port is taken once it is free", || says(port, "x").is_ok_and(|got| got == "tx"));

    let socks = free_port();
    assert_eq!(add(&k, "D", &socks.to_string())["ok"], true);
    let mut stream = far(socks).unwrap();
    let [high, low] = target.to_be_bytes();
    stream.write_all(&[5, 1, 0, 5, 1, 0, 1, 127, 0, 0, 1, high, low]).unwrap();
    let mut answer = [0; 13];
    stream.read_exact(&mut answer).unwrap();
    assert_eq!((answer[1], answer[3], answer[12]), (0, 0, b't'));
}

/// The command line: `start -R`, `forward add`, `list` and `rm`.
#[test]
fn the_command_line_adds_lists_and_removes() {
    let Some(k) = kit("tun-words", "") else { return };
    let (one, two) = (free_port(), free_port());
    let local = echo("e");
    k.started(&["-R", &spec(one, local)]);
    let forward = |words: &[&str]| {
        let out = ran(k.mux(&[&["forward"], words].concat()), b"");
        (out.status.code(), text(&out.stdout), text(&out.stderr))
    };
    assert_eq!(forward(&["add", "-R", &spec(two, local), &k.host]), (Some(0), String::new(), String::new()));
    assert_eq!(says(two, "x").unwrap(), "ex");
    until("both are up", || up(&k, one) && up(&k, two));
    let (code, lines, _) = forward(&["list", &k.host]);
    let want = format!("-R {}\tup\t0\t0\t-\n-R {}\tup\t0\t1\t-\n", spec(one, local), spec(two, local));
    assert_eq!((code, lines), (Some(0), want));
    assert_eq!(forward(&["rm", "-R", &spec(two, local), &k.host]).0, Some(0));
    assert!(!bound(two));
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let (code, _, said) = forward(&["add", "-R", &spec(port, local), &k.host]);
    assert!(code == Some(75) && said.contains("is held by") && said.contains("kept"), "{code:?} {said}");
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
    kit(name, &format!("{rule}\nMaxStartups 100\nTCPKeepAlive no\nSetEnv PATH={}\n", bin.display()))
}

const SYSTEM: [(&str, &str); 6] = [
    ("sh", "/bin/sh"),
    ("id", "/usr/bin/id"),
    ("tr", "/usr/bin/tr"),
    ("ls", "/usr/bin/ls"),
    ("sleep", "/usr/bin/sleep"),
    ("cat", "/usr/bin/cat"),
];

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
    let programs = [&SYSTEM[..], &[(word, path)]].concat();
    let Some(mut k) = forbidding(&format!("tun-{word}"), rule, &programs) else { return };
    let line = Line::new(k.port, NONE);
    k.port = line.port;
    let ports = [free_port(), free_port(), free_port()];
    let [one, two, three] = ports;
    k.started(&["-R", &spec(one, echo("")), "-R", &spec(two, echo("b"))]);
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
    assert_eq!(add(&k, "R", &spec(three, late))["ok"], true);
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
    let Some(k) = forbidding("tun-bare", "AllowTcpForwarding no", &SYSTEM) else { return };
    k.started(&[]);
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
    k.started(&["-R", &specs[0], "-R", &specs[1], "-R", &specs[2]]);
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

/// Three minutes with nothing to carry, on servers that probe their clients
/// often: no connection is lost.
#[test]
#[ignore = "it takes three minutes"]
fn an_idle_tunnel_answers_the_probes_of_its_server() {
    let kits: Vec<(Kit, u16)> = [1, 5, 10]
        .into_iter()
        .filter_map(|every| {
            let settings = format!("ClientAliveInterval {every}\nClientAliveCountMax 2\n");
            let k = kit(&format!("tun-idle-{every}"), &settings)?;
            let port = free_port();
            k.started(&["-R", &spec(port, echo("e"))]);
            Some((k, port))
        })
        .collect();
    std::thread::sleep(Duration::from_secs(180));
    for (k, port) in &kits {
        assert_eq!((&status(k)["drops"], up(k, *port)), (&0.into(), true), "{}", status(k));
        assert_eq!(says(*port, "x").unwrap(), "ex");
    }
}
