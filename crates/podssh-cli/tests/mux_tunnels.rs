//! The standing tunnels of a mux (#460) as processes, against OpenSSH's
//! sshd. Where a host has no sshd each test says so and passes.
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

use kit::{kit, noise, ran, text, until, Kit};
use lab::{
    add, away, bound, echo, far, free_port, kill, listens, median, program, remove, row, rows, says, server, spec,
    started, status, up, Line, NONE, STEADY,
};

/// Three `-R`, with a stream on the first: the others are added and removed,
/// one is moved, and the stream goes on whole. A removed port is free as
/// soon as `remove` answers, the same tunnel again is no error, and a moved
/// one keeps its open streams.
#[test]
fn tunnels_come_and_go_beside_a_stream() {
    let Some(k) = kit("tun-three", "") else { return };
    let (one, two, three) = (free_port(), free_port(), free_port());
    started(&k, &["-R", &spec(one, echo("a"))]);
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
            let added = add(&k, "R", &spec(port, local));
            assert_eq!(added["tunnel"]["up"], true, "round {round}: {added}");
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

/// The far session is killed after it was steady: all are back without a
/// command. As many muxes at the same time as there are processors, ten at
/// most, twice each: more would measure how their logins share the host. Then
/// the mux itself is killed, and started again.
#[test]
fn tunnels_are_back_after_their_connection_is_killed() {
    let at_once = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 10));
    let measured = |delay: Duration| -> Vec<(Vec<Duration>, Duration)> {
        // Hold every lane's ports while setting up the sshds and echo servers.
        // Dropping each probe at once can give two muxes the same remote port.
        let lanes: Vec<_> = (0..at_once)
            .filter_map(|lane| {
                let name = format!("tun-killed-{}-{lane}", delay.as_millis());
                let mut k = kit(&name, "")?;
                k.port = Line::new(k.port, delay).port;
                let reserved = std::array::from_fn(|_| TcpListener::bind(("127.0.0.1", free_port())).unwrap());
                Some((k, echo("e"), reserved))
            })
            .collect();
        let measure = |(k, local, reserved): (Kit, u16, [TcpListener; 3])| {
            let ports = reserved.each_ref().map(|listener| listener.local_addr().unwrap().port());
            let specs = ports.map(|port| spec(port, local));
            let words = ["-R", &specs[0], "-R", &specs[1], "-R", &specs[2]];
            drop(reserved);
            started(&k, &words);
            let session = away(&k, &ports, 2, |k| {
                std::thread::sleep(STEADY);
                kill(server(k));
            });
            kill(k.pid());
            let begun = Instant::now();
            started(&k, &words);
            while !ports.iter().all(|port| listens(*port)) {
                assert!(begun.elapsed() < kit::LIMIT, "{:?}", rows(&k));
                std::thread::sleep(Duration::from_millis(2));
            }
            (session, begun.elapsed())
        };
        std::thread::scope(|scope| {
            let running: Vec<_> = lanes.into_iter().map(|lane| scope.spawn(move || measure(lane))).collect();
            running.into_iter().map(|lane| lane.join().unwrap()).collect()
        })
    };
    // The usual return, and the slowest that is still a return by itself.
    let slowest = Duration::from_millis(4700);
    for (name, delay, usual) in [("no delay", NONE, 1), ("145 ms each way", Duration::from_millis(145), 3)] {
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
        assert!(middle < Duration::from_secs(usual) && worst < slowest, "{name}: {took:?}");
    }
}

/// Much both ways at once, a half close, many short connections, a target
/// that is down, and a slow one beside a fast one.
#[test]
fn the_streams_of_a_tunnel_are_whole_and_apart() {
    let Some(k) = kit("tun-streams", "") else { return };
    started(&k, &[]);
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
    started(&k, &[]);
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
    started(&k, &["-R", &spec(one, local)]);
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

/// The control master of Unix, with no home: `-R` goes to its server too.
#[test]
fn the_control_master_takes_a_remote_forward() {
    let Some(k) = kit("tun-master", "") else { return };
    // It writes the config.
    started(&k, &[]);
    let config = k.dir.join("config").display().to_string();
    let mux = |words: &[&str]| {
        let mut command = k.mux(&[words, &[&k.host]].concat());
        command.env_remove("PODSSH_MUX_HOME");
        let out = ran(command, b"");
        (out.status.code(), text(&out.stderr))
    };
    let (one, two) = (free_port(), free_port());
    let (first, second) = (spec(one, echo("a")), spec(two, echo("b")));
    let started = mux(&["start", "--control-persist", "10m", "--direct", "-F", &config, "-R", &first]);
    assert_eq!(started.0, Some(0), "{}", started.1);
    assert_eq!(mux(&["forward", "add", "-R", &second]), (Some(0), String::new()));
    assert_eq!((says(one, "x").unwrap(), says(two, "x").unwrap()), ("ax".into(), "bx".into()));
    assert_eq!(mux(&["forward", "rm", "-R", &second]), (Some(0), String::new()));
    assert!(!bound(two) && bound(one));
    assert_eq!(mux(&["stop"]).0, Some(0));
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
            started(&k, &["-R", &spec(port, echo("e"))]);
            Some((k, port))
        })
        .collect();
    std::thread::sleep(Duration::from_secs(180));
    for (k, port) in &kits {
        assert_eq!((&status(k)["drops"], up(k, *port)), (&0.into(), true), "{}", status(k));
        assert_eq!(says(*port, "x").unwrap(), "ex");
    }
}
