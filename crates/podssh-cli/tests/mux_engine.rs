//! A mux of a home (`podssh mux --home`, #455, #456) as processes, against
//! OpenSSH's sshd: the engine that Windows runs too, here on a Unix socket.
//! Where a host has no sshd each test says so and passes.
#![cfg(unix)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::Stdio;
use std::time::{Duration, Instant};

use kit::{
    endless, endless_pid, gone_within, group_gone_within, kit, noise, object, ran, read_in_a_second, silent, text,
    unharmed, until, waited,
};

/// Bytes both ways at once, more than each buffer between the ends holds
/// together, and a command that writes much before it reads: equal bytes,
/// within the limit. Each hung for ever where one end stopped reading while
/// it wrote (#455).
#[test]
fn much_goes_both_ways_at_once() {
    let Some(k) = kit("both", "") else { return };
    k.started(&[]);
    for size in [3_000_000, 64 << 20] {
        let data = noise(size);
        let out = k.exec(&[&k.host, "cat"], &data);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert!(out.stdout == data, "{size} bytes went, {} other bytes came", out.stdout.len());
    }
    let data = noise(3_000_000);
    let out = k.exec(&[&k.host, "head -c 5000000 /dev/zero; cat"], &data);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(out.stdout.len(), 8_000_000);
    assert!(out.stdout[..5_000_000].iter().all(|b| *b == 0) && out.stdout[5_000_000..] == data);
}

/// The input ends at once behind its last byte, while the last of the output
/// is still under way: ten copies of 64 MiB, each whole and with its status.
/// A stock sshd of Windows can stand still there (T-1346); this one must not.
#[test]
fn the_end_of_the_input_does_not_stop_the_output() {
    let Some(k) = kit("ends", "") else { return };
    k.started(&[]);
    let data = noise(64 << 20);
    for copy in 1..=10 {
        let begun = Instant::now();
        let out = k.exec(&[&k.host, "cat"], &data);
        assert_eq!(out.status.code(), Some(0), "copy {copy}: {}", text(&out.stderr));
        assert!(out.stdout == data, "copy {copy}: {} bytes went, {} other bytes came", data.len(), out.stdout.len());
        println!("copy {copy}: {:?}", begun.elapsed());
    }
}

/// A program that writes all its input before it reads any output, as many
/// do: the input goes on while nobody takes the output.
#[test]
fn input_goes_on_while_nobody_reads_the_output() {
    let Some(k) = kit("late", "") else { return };
    k.started(&[]);
    let data = noise(1_000_000);
    let much = "head -c 2000000 /dev/zero; cat";
    let mut child = k.mux(&["exec", &k.host, much]).stdin(Stdio::piped()).spawn().unwrap();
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
    let out = waited(child, "exec cat");
    assert!(all.is_ok(), "the input stopped with the output");
    assert!(out.stdout.len() == 3_000_000 && out.stdout[2_000_000..] == data, "{}", text(&out.stderr));
}

/// stdin is not read by the command, stdout and stderr stay apart, and the
/// status is the command's, or 128 and its signal.
#[test]
fn a_command_keeps_its_streams_and_its_status() {
    let Some(k) = kit("status", "") else { return };
    k.started(&[]);
    // The flags, the command, its input; its status, stdout and stderr.
    type Row<'a> = (&'a [&'a str], &'a str, &'a [u8], i32, &'a str, &'a str);
    let rows: &[Row] = &[
        (&[], "echo out; echo err >&2; exit 3", b"", 3, "out\n", "err\n"),
        (&[], "cat", b"in", 0, "in", ""),
        (&["-n"], "cat; echo end", b"never read", 0, "end\n", ""),
        (&[], "true", b"nobody reads this", 0, "", ""),
        (&[], "kill -TERM $$", b"", 143, "", ""),
        (&[], "exit 255", b"", 255, "", ""),
    ];
    for (flags, command, input, code, stdout, stderr) in rows {
        let mut words = flags.to_vec();
        words.extend([k.host.as_str(), command]);
        let out = k.exec(&words, input);
        let got = (out.status.code(), text(&out.stdout), text(&out.stderr));
        assert_eq!(got, (Some(*code), stdout.to_string(), stderr.to_string()), "{command}");
    }
}

/// More commands at once than the server takes sessions: each runs, with
/// those that wait open among them (#456). Before, those past the tenth were
/// refused.
#[test]
fn more_commands_than_sessions_all_run() {
    let Some(k) = kit("many", "MaxSessions 10\nMaxStartups 100\n") else { return };
    k.started(&[]);
    for round in [28, 40] {
        let children: Vec<_> = (0..round)
            .map(|n| k.mux(&["exec", "-n", &k.host, &format!("sleep 0.3; echo {n}")]).spawn().unwrap())
            .collect();
        for (n, child) in children.into_iter().enumerate() {
            let out = waited(child, "exec");
            assert_eq!(text(&out.stdout), format!("{n}\n"), "{round} at once: {}", text(&out.stderr));
            assert_eq!((out.status.code(), text(&out.stderr)), (Some(0), String::new()));
        }
    }
}

/// Far away: a warm command takes one round trip, where one with no session
/// open ahead takes two, whatever the start of the client costs here; and a
/// copy down is not held to the window of the start for each round trip.
#[test]
fn far_away_a_command_takes_one_round_trip_and_a_copy_fills_the_path() {
    let Some(k) = kit("far", "") else { return };
    let round_trip = Duration::from_millis(400);
    let k = k.far(round_trip / 2);
    let warm = |ahead: &str| {
        k.started(&["--ahead", ahead]);
        std::thread::sleep(round_trip * 3);
        let mut times: Vec<_> = (0..11)
            .map(|_| {
                let begun = Instant::now();
                assert_eq!(k.exec(&["-n", &k.host, "true"], b"").status.code(), Some(0));
                begun.elapsed()
            })
            .collect();
        times.sort();
        times[5]
    };
    let two = warm("0");
    assert_eq!(ran(k.mux(&["stop", &k.host]), b"").status.code(), Some(0));
    let one = warm("3");
    eprintln!("a warm true at a round trip of {round_trip:?}: {one:?}, with none open ahead {two:?}");
    assert!(one >= round_trip && two >= round_trip * 2, "{one:?}, {two:?}");
    assert!(one + round_trip * 3 / 4 < two, "{one:?}, {two:?}");
    let begun = Instant::now();
    let out = k.exec(&["-n", &k.host, "head -c 24000000 /dev/zero"], b"");
    let took = begun.elapsed();
    assert_eq!(out.stdout.len(), 24_000_000);
    let fixed = round_trip.mul_f64(24_000_000.0 / 524_288.0);
    eprintln!("24 MB down at that round trip: {took:?}; with the window of the start it would be {fixed:?}");
    assert!(took < fixed.mul_f64(0.7), "{took:?} of {fixed:?}");
}

/// Far away: the first session of a mux opens with its login, so a command
/// right after the start takes one round trip, where one with no session open
/// ahead takes two.
#[test]
fn far_away_the_first_command_of_a_mux_takes_one_round_trip() {
    let Some(k) = kit("first", "") else { return };
    let round_trip = Duration::from_millis(400);
    let k = k.far(round_trip / 2);
    let first = |ahead: &str| {
        let mut times: Vec<_> = (0..5)
            .map(|_| {
                k.started(&["--ahead", ahead]);
                let begun = Instant::now();
                assert_eq!(k.exec(&["-n", &k.host, "true"], b"").status.code(), Some(0));
                let took = begun.elapsed();
                assert_eq!(ran(k.mux(&["stop", &k.host]), b"").status.code(), Some(0));
                took
            })
            .collect();
        times.sort();
        times[2]
    };
    let (two, one) = (first("0"), first("3"));
    eprintln!("the first true at a round trip of {round_trip:?}: {one:?}, with none open ahead {two:?}");
    assert!(one >= round_trip && two >= round_trip * 2, "{one:?}, {two:?}");
    assert!(one + round_trip * 3 / 4 < two, "{one:?}, {two:?}");
}

/// A server that allows no session at all says so at once.
#[test]
fn a_server_that_opens_no_session_is_said_at_once() {
    let Some(k) = kit("none", "MaxSessions 0\n") else { return };
    k.started(&[]);
    let begun = Instant::now();
    let result = k.dir.join("r.json");
    let out = k.exec(&["-n", "--result", result.to_str().unwrap(), &k.host, "true"], b"");
    assert_eq!(out.status.code(), Some(255));
    assert!(text(&out.stderr).contains("the server opened no session: open failed"), "{}", text(&out.stderr));
    assert!(begun.elapsed() < Duration::from_secs(5), "{:?}", begun.elapsed());
    let got = object(&result);
    assert_eq!((&got["sent"], &got["kind"]), (&false.into(), &"refused".into()), "{got}");
}

/// The place: a socket of mode 0600 in a directory of mode 0700, two homes
/// with one host name apart, a dead socket replaced, and nothing left after
/// `stop`.
#[test]
fn a_mux_has_a_private_place_of_its_own_home() {
    let Some(k) = kit("place", "") else { return };
    let none = ran(k.mux(&["check", &k.host]), b"");
    assert_eq!(none.status.code(), Some(69), "nothing runs: {}", text(&none.stderr));
    k.started(&[]);
    let socket = k.socket();
    let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&socket), mode(socket.parent().unwrap())), (0o600, 0o700));
    let pid = k.pid();
    // Another home knows nothing of it.
    let other = k.dir.join("other");
    let out = ran(k.mux(&["check", "--home", other.to_str().unwrap(), &k.host]), b"");
    assert_eq!(out.status.code(), Some(69), "{}", text(&out.stderr));
    // A second start finds the first.
    let out = k.start(&[]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out.stderr).contains("runs already"), "{}", text(&out.stderr));
    assert_eq!(k.pid(), pid);
    let list = ran(k.mux(&["list"]), b"");
    assert_eq!(text(&list.stdout), format!("{}\trunning\t{pid}\t{}\n", k.host, socket.display()));
    // One that was killed leaves its socket, which the next start replaces.
    // SAFETY: a signal to the pid of this test's own mux.
    unsafe { libc::kill(pid, libc::SIGKILL) };
    until("the dead mux answers no more", || ran(k.mux(&["check", &k.host]), b"").status.code() == Some(69));
    assert!(socket.exists(), "a killed mux removes nothing");
    k.started(&[]);
    assert_ne!(k.pid(), pid);
    assert_eq!(ran(k.mux(&["stop", &k.host]), b"").status.code(), Some(0));
    until("the socket is gone", || !socket.exists());
}

/// Three starts at once give one mux, and each gives 0.
#[test]
fn starts_at_once_give_one_mux() {
    let Some(k) = kit("race", "MaxStartups 100\n") else { return };
    std::thread::scope(|s| {
        let starts: Vec<_> = (0..3).map(|_| s.spawn(|| k.start(&[]))).collect();
        let outs: Vec<_> = starts.into_iter().map(|t| t.join().unwrap()).collect();
        let made = outs.iter().filter(|out| text(&out.stderr).contains("in the background")).count();
        assert!(outs.iter().all(|out| out.status.code() == Some(0)), "{outs:?}");
        assert_eq!(made, 1, "{outs:?}");
    });
}

/// `--result`: whose end it was, and whether the command was sent.
#[test]
fn the_result_says_what_happened() {
    let Some(k) = kit("result", "") else { return };
    let file = k.dir.join("result.json");
    let path = file.to_str().unwrap();
    let run = |command: &str| {
        let _ = std::fs::remove_file(&file);
        let out = k.exec(&["-n", "--result", path, &k.host, command], b"");
        (out.status.code(), object(&file))
    };
    let (code, got) = run("true");
    assert_eq!((code, &got["sent"], &got["reason_code"]), (Some(69), &false.into(), &"not_running".into()), "{got}");
    k.started(&[]);
    let (code, got) = run("exit 255");
    assert_eq!((code, &got["ok"], &got["exit_code"]), (Some(255), &true.into(), &255.into()), "{got}");
    let (code, got) = run("kill -TERM $$");
    assert_eq!((code, &got["signal"], &got["exit_code"].is_null()), (Some(143), &"TERM".into(), &true), "{got}");
    // The server's process of this session goes: the connection is lost with
    // the command sent.
    let (code, got) = run("kill -9 $PPID; sleep 5");
    assert_eq!(code, Some(255), "{got}");
    assert_eq!(
        (&got["lost"], &got["sent"], &got["reason_code"]),
        (&true.into(), &true.into(), &"connection_lost".into())
    );
    let missing = k.exec(&["--result", "/no/such/dir/r", &k.host, "true"], b"");
    assert_eq!(missing.status.code(), Some(73), "{}", text(&missing.stderr));
}

/// A reader of `yes` that stops holds its own command and no other: 60 runs
/// of `true` beside it take what they take alone. Before, its bytes filled
/// the queue of the one connection and each command stopped with it.
#[test]
fn a_reader_that_stops_slows_no_other_command() {
    let Some(k) = kit("stopped", "") else { return };
    k.started(&[]);
    let sixty = || {
        let mut times: Vec<_> = (0..60)
            .map(|_| {
                let begun = Instant::now();
                let out = k.exec(&["-n", &k.host, "true"], b"");
                assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
                begun.elapsed()
            })
            .collect();
        times.sort();
        times[30]
    };
    let alone = sixty();
    // Nobody reads its stdout.
    let mut stopped = k.mux(&["exec", "-n", &k.host, "yes"]).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(2));
    let beside = sixty();
    let still = stopped.try_wait().unwrap().is_none();
    stopped.kill().unwrap();
    stopped.wait().unwrap();
    assert!(still, "yes ended");
    assert!(beside < alone * 2 + Duration::from_millis(20), "{alone:?} alone, {beside:?} beside it");
}

/// A client that is killed takes its command with it, and its session's
/// place comes back, also after the end of its input.
#[test]
fn a_client_that_goes_gives_its_session_back() {
    let Some(k) = kit("gone", "MaxSessions 1\n") else { return };
    k.started(&[]);
    for _ in 0..3 {
        let mark = k.dir.join("runs");
        let _ = std::fs::remove_file(&mark);
        let mut child = k.mux(&["exec", "-n", &k.host, &format!("touch {}; exec cat /dev/zero", mark.display())]);
        let mut child = child.stdout(Stdio::piped()).spawn().unwrap();
        until("the command runs", || mark.exists());
        child.kill().unwrap();
        child.wait().unwrap();
        let out = k.exec(&["-n", &k.host, "echo next"], b"");
        assert_eq!(text(&out.stdout), "next\n", "{}", text(&out.stderr));
    }
}

/// A client that is killed, and one whose reader of stdout went as `head`
/// goes: the far command ends within 2 s, or once its time to end is over,
/// and the connection is quiet.
#[test]
fn a_command_that_nobody_reads_ends() {
    let Some(k) = kit("unread", "") else { return };
    k.started(&[]);
    let file = k.dir.join("pid");
    let mut child = k.mux(&["exec", "-n", &k.host, &endless(&file)]).spawn().unwrap();
    let far = endless_pid(&file);
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(gone_within(far, Duration::from_secs(2)), "the far command outlived its client");
    assert!(read_in_a_second(k.pid()) < 100_000, "the connection still carries it");
    std::fs::remove_file(&file).unwrap();
    let mut child = k.mux(&["exec", "-n", &k.host, &endless(&file)]).spawn().unwrap();
    let far = endless_pid(&file);
    drop(child.stdout.take());
    let out = waited(child, "exec with no reader");
    assert!(text(&out.stderr).contains("stdout was closed"), "{}", text(&out.stderr));
    assert!(gone_within(far, Duration::from_secs(2)), "the far command outlived its reader");
    assert!(read_in_a_second(k.pid()) < 100_000, "the connection still carries it");
    // One that ends by itself keeps its status.
    let mut child = k.mux(&["exec", "-n", &k.host, "seq 100000; exit 4"]).spawn().unwrap();
    drop(child.stdout.take());
    assert_eq!(waited(child, "seq").status.code(), Some(4));
}

/// A command that writes nothing ends with its client too: alone, in a
/// pipeline, with a child in the background, and where it heeds no HUP. Its
/// session's place comes back. No signal reaches a command whose stdin ended,
/// or what a command left behind.
#[test]
fn a_silent_command_ends_with_its_client() {
    let Some(k) = kit("silent", "MaxSessions 1\n") else { return };
    k.started(&[]);
    let (file, after) = (k.dir.join("pid"), k.dir.join("after"));
    for (command, limit) in silent(&file) {
        let _ = std::fs::remove_file(&file);
        let mut child = k.mux(&["exec", "-n", &k.host, &command]).spawn().unwrap();
        let group = endless_pid(&file);
        child.kill().unwrap();
        child.wait().unwrap();
        let begun = Instant::now();
        assert!(group_gone_within(group, limit), "{command}: it outlived its client by {limit:?}");
        eprintln!("gone after {:?}: {command}", begun.elapsed());
        until("its place is free", || ran(k.mux(&["exec", "-n", &k.host, "true"]), b"").status.success());
    }
    let _ = std::fs::remove_file(&file);
    for command in unharmed(&file, &after) {
        let out = ran(k.mux(&["exec", &k.host, &command]), b"in");
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "done\n".into()), "{command}");
    }
    until("what the command left goes on", || after.exists());
    assert!(!file.exists(), "a signal reached a command whose client was there");
}

/// A command that heeds no signal at all is let go: its session counts as
/// open no longer than the signals take, however long it runs.
#[test]
fn a_command_that_heeds_no_signal_keeps_no_place() {
    let Some(k) = kit("deaf", "") else { return };
    k.started(&[]);
    let file = k.dir.join("pid");
    for _ in 0..3 {
        let _ = std::fs::remove_file(&file);
        let deaf = format!("trap '' HUP TERM; echo $$ >{}; exec sleep 30", file.display());
        let mut child = k.mux(&["exec", "-n", &k.host, &deaf]).spawn().unwrap();
        let far = endless_pid(&file);
        assert_eq!(k.row()["sessions_open"], 1);
        child.kill().unwrap();
        child.wait().unwrap();
        let begun = Instant::now();
        until("no session is open", || k.row()["sessions_open"] == 0);
        assert!(begun.elapsed() < Duration::from_secs(10), "{:?}", begun.elapsed());
        // SAFETY: a signal to the command that this test left behind.
        unsafe { libc::kill(far, libc::SIGKILL) };
    }
}

/// sshd's own probe of an idle client (`ClientAliveInterval`) goes out on an
/// open channel, one that waits for a command too: it is answered, so an idle
/// mux keeps its connection and its open sessions work afterwards.
#[test]
fn an_idle_mux_answers_the_probe_of_its_server() {
    let Some(k) = kit("alive", "ClientAliveInterval 1\nClientAliveCountMax 2\n") else { return };
    k.started(&["--ahead", "3"]);
    let pid = k.pid();
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(k.pid(), pid, "after {:?}", begun.elapsed());
    }
    for n in 0..5 {
        let out = k.exec(&["-n", &k.host, &format!("echo {n}")], b"");
        assert_eq!(text(&out.stdout), format!("{n}\n"), "{}", text(&out.stderr));
    }
    assert_eq!(k.pid(), pid);
    // A connection that was cut and made again would pass all of the above.
    assert_eq!(k.row()["drops"], 0, "{}", k.row());
}
