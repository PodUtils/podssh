//! More commands at once than the server takes sessions on one connection
//! (#457), against OpenSSH's sshd. Where a host has no sshd each test says so
//! and passes.
#![cfg(unix)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;

use std::time::{Duration, Instant};

use kit::{gone_within, kit, ran, text, until, waited, Kit};

/// `n` commands of `seconds` at once: each runs, and says its own number;
/// how long all took.
fn at_once(k: &Kit, n: usize, seconds: f64) -> Duration {
    let begun = Instant::now();
    let commands: Vec<_> = (0..n)
        .map(|i| k.mux(&["exec", "-n", &k.host, &format!("sleep {seconds}; echo {i}")]).spawn().unwrap())
        .collect();
    for (i, command) in commands.into_iter().enumerate() {
        let out = waited(command, "exec");
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), format!("{i}\n")), "{}", text(&out.stderr));
        if !out.stderr.is_empty() {
            eprintln!("command {i}: {}", text(&out.stderr));
        }
    }
    begun.elapsed()
}

/// The server's processes of this test's connections, by what `status` says.
fn connections(k: &Kit) -> u64 {
    k.row()["connections"].as_u64().unwrap()
}

/// A server that takes few sessions, one with the default, and one that
/// forwards nothing: the commands run beside each other, not in turns of
/// what one connection takes, and the first connection stays the only one of
/// the link.
#[test]
fn more_commands_than_sessions_run_beside_each_other() {
    #[rustfmt::skip]
    let rows = [
        ("few", "MaxSessions 3\n", 8, 2.0, 5.0),
        ("default", "", 40, 5.0, 9.5),
        ("copied", "AllowTcpForwarding no\n", 20, 3.0, 5.9),
    ];
    for (name, more, n, seconds, most) in rows {
        let Some(k) = kit(name, &format!("{more}MaxStartups 100\n")) else { return };
        k.started(&[]);
        let took = at_once(&k, n, seconds);
        let row = k.row();
        eprintln!("{name}: {n} commands of {seconds} s in {took:?}, connections {}", row["connections"]);
        assert!(took.as_secs_f64() < most, "{name}: {took:?}");
        assert!((2..=5).contains(&connections(&k)) && row["drops"] == 0, "{row}");
        // Warm now: as many again wait for no login.
        let again = at_once(&k, n, 0.0);
        eprintln!("{name}: {n} short ones again in {again:?}");
        assert_eq!((&k.row()["drops"], &k.row()["sessions_open"]), (&0.into(), &0.into()));
    }
}

/// Twenty callers of silent commands are killed together: each command ends
/// and each place is free at once, also those of the connections inside.
#[test]
fn many_killed_callers_give_their_places_back_at_once() {
    let Some(k) = kit("killed", "MaxStartups 100\n") else { return };
    k.started(&[]);
    let pids = k.dir.join("pids");
    let far = || -> Vec<i32> {
        let text = std::fs::read_to_string(&pids).unwrap_or_default();
        text.lines().map(|pid| pid.parse().unwrap()).collect()
    };
    for time in ["45", "infinity"] {
        let _ = std::fs::remove_file(&pids);
        let command = format!("echo $$ >>{}; exec sleep {time}", pids.display());
        let callers = (0..20).map(|_| k.mux(&["exec", "-n", &k.host, &command]).spawn().unwrap());
        let mut callers: Vec<_> = callers.collect();
        until("each command runs", || far().len() == 20);
        callers.iter_mut().for_each(|caller| caller.kill().unwrap());
        let begun = Instant::now();
        callers.iter_mut().for_each(|caller| assert!(!caller.wait().unwrap().success()));
        until("each place is free", || k.row()["sessions_open"] == 0);
        let free = begun.elapsed();
        assert!(far().into_iter().all(|pid| gone_within(pid, Duration::from_secs(5))), "sleep {time} runs on");
        eprintln!("sleep {time}: the places were free after {free:?}, the commands gone after {:?}", begun.elapsed());
        assert!(free < Duration::from_secs(5), "{free:?}");
        let out = ran(k.mux(&["exec", "-n", &k.host, "echo next"]), b"");
        assert_eq!(text(&out.stdout), "next\n", "{}", text(&out.stderr));
    }
}

/// Two quiet minutes end the connections inside, and the mux works on.
#[test]
#[ignore = "takes more than two minutes"]
fn a_quiet_time_ends_the_connections_inside() {
    let Some(k) = kit("quiet", "MaxStartups 100\n") else { return };
    k.started(&[]);
    at_once(&k, 30, 1.0);
    assert!(connections(&k) > 1);
    std::thread::sleep(Duration::from_secs(90));
    assert!(connections(&k) > 1, "they stay for a while");
    std::thread::sleep(Duration::from_secs(20));
    until("one connection is left", || connections(&k) == 1);
    at_once(&k, 3, 0.0);
    assert_eq!(k.row()["drops"], 0);
}
