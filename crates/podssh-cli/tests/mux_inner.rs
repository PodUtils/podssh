//! More commands at once than the server takes sessions on one connection
//! (#457), against OpenSSH's sshd. Where a host has no sshd each test says so
//! and passes.
#![cfg(unix)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;

use std::io::Write;
use std::process::{Child, Stdio};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use kit::{gone_within, kit, ran, text, until, waited, Kit};

/// One test of this file at a time: some measure time, one fills the processors.
fn alone() -> MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    ALONE.lock().unwrap_or_else(PoisonError::into_inner)
}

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
    let _alone = alone();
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
    let _alone = alone();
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
    let _alone = alone();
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

/// Each request permits one burst. Dropping the sender ends the upload even
/// if the test unwinds while waiting for another connection.
struct Upload {
    child: Child,
    send: SyncSender<()>,
    writer: std::thread::JoinHandle<()>,
}

impl Upload {
    fn start(k: &Kit, command: &str, bytes: usize) -> Self {
        let mut child = k.mux(&["exec", &k.host, command]).stdin(Stdio::piped()).spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        let (send, receive) = sync_channel(1);
        let writer = std::thread::spawn(move || {
            let block = vec![7; bytes];
            while receive.recv().is_ok() && input.write_all(&block).is_ok() {}
        });
        Self { child, send, writer }
    }

    fn burst(&self) {
        let _ = self.send.try_send(());
    }

    fn finish(self) {
        drop(self.send);
        assert!(waited(self.child, "the upload").status.success());
        self.writer.join().unwrap();
    }
}

/// Beside an upload to the `sshd` of Windows a command goes over another
/// connection, which is there soon after the upload began; to any other server
/// over the same one (T-1340).
#[test]
fn a_command_beside_an_upload_to_windows_has_a_connection_of_its_own() {
    let _alone = alone();
    let windows = "VersionAddendum OpenSSH_for_Windows\n";
    for (name, more, ahead, apart) in [
        ("bulk-win", windows, &[][..], true),
        ("bulk-demand", windows, &["--ahead", "0"][..], true),
        ("bulk", "", &[][..], false),
    ] {
        let Some(k) = kit(name, more) else { return };
        k.started(ahead);
        let side = k.dir.join("side");
        let command = format!("head -c 4194304 >/dev/null && echo $SSH_CONNECTION >{}; cat >/dev/null", side.display());
        let upload = Upload::start(&k, &command, 4 << 20);
        until("the server read four MiB", || {
            upload.burst();
            std::fs::metadata(&side).is_ok_and(|m| m.len() > 0)
        });
        if apart {
            until("one more connection", || {
                upload.burst();
                connections(&k) == 2
            });
        }
        let of_upload = std::fs::read_to_string(&side).unwrap();
        for i in 0..12 {
            upload.burst();
            let out = ran(k.mux(&["exec", "-n", &k.host, "echo $SSH_CONNECTION"]), b"");
            assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
            assert_eq!(text(&out.stdout) != of_upload, apart, "{name}, command {i}");
        }
        upload.finish();
        let row = k.row();
        assert_eq!((&row["drops"], connections(&k)), (&0.into(), if apart { 2 } else { 1 }), "{name}: {row}");
        // And with no upload the first connection serves again.
        until("the upload released its session", || k.row()["sessions_open"] == 0);
        let out = ran(k.mux(&["exec", "-n", &k.host, "echo $SSH_CONNECTION"]), b"");
        assert!(out.status.success() && text(&out.stdout) == of_upload, "{name}");
    }
}

/// Each upload keeps its own session while the next starts. A fifth command
/// must get a connection with none of the four uploads, including those
/// whose transport also carries another session's bytes.
#[test]
fn four_uploads_leave_a_connection_for_the_next_command() {
    let _alone = alone();
    let Some(k) = kit("four", "VersionAddendum OpenSSH_for_Windows\n") else { return };
    k.started(&[]);
    let mut uploads = Vec::new();
    let mut sides = Vec::new();
    for i in 0..4 {
        let side = k.dir.join(format!("upload-{i}"));
        let cmd = format!("echo \"$SSH_CONNECTION\" >{}; cat >/dev/null", side.display());
        // A smaller outer upload still counts beside much larger inner ones.
        uploads.push(Upload::start(&k, &cmd, if i == 0 { 2 << 20 } else { 8 << 20 }));
        until("an idle connection beside all uploads", || {
            uploads.iter().for_each(Upload::burst);
            connections(&k) == i + 2
        });
        sides.push(std::fs::read_to_string(side).unwrap());
    }
    let out = k.exec(&["-n", &k.host, "echo \"$SSH_CONNECTION\""], b"");
    uploads.into_iter().for_each(Upload::finish);
    assert!(out.status.success());
    sides.push(text(&out.stdout));
    sides.sort();
    sides.dedup();
    assert_eq!(sides.len(), 5, "a command shared a busy connection");
}

/// When the only session stays busy and an inner login cannot use it, the
/// waiting command gets the released place and executes exactly once.
#[test]
fn the_only_place_is_returned_to_a_waiting_command() {
    let _alone = alone();
    let Some(k) = kit("only", "VersionAddendum OpenSSH_for_Windows\nMaxSessions 1\nAllowTcpForwarding no\n") else {
        return;
    };
    k.started(&["--ahead", "0"]);
    let side = k.dir.join("started");
    let hold = format!("touch {}; cat >/dev/null", side.display());
    let mut first = k.mux(&["exec", &k.host, &hold]).stdin(Stdio::piped()).spawn().unwrap();
    until("the server holds the only session", || side.exists());
    let record = k.dir.join("runs");
    let run = format!("echo once >>{}", record.display());
    let next = k.mux(&["exec", "--wait", "20", "-n", &k.host, &run]).spawn().unwrap();
    until("the second command waits", || k.row()["sessions_waiting"] == 1);
    drop(first.stdin.take());
    assert!(waited(first, "the held session").status.success());
    assert!(waited(next, "the waiting command").status.success());
    assert_eq!(std::fs::read_to_string(record).unwrap(), "once\n");
}

/// A server that has filled its unauthenticated connection allowance still
/// serves the original session. A refused inner login must leave it usable.
#[test]
fn a_refused_login_leaves_the_uploads_connection_usable() {
    use std::io::{BufRead, BufReader};
    use std::net::{Ipv4Addr, TcpStream};

    let _alone = alone();
    let Some(k) = kit("refused", "VersionAddendum OpenSSH_for_Windows\nMaxStartups 1\nLogLevel VERBOSE\n") else {
        return;
    };
    k.started(&[]);
    let first = k.exec(&["-n", &k.host, "echo \"$SSH_CONNECTION\""], b"");
    assert!(first.status.success());
    let pending = TcpStream::connect((Ipv4Addr::LOCALHOST, k.port)).unwrap();
    pending.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut banner = String::new();
    BufReader::new(&pending).read_line(&mut banner).unwrap();
    assert!(banner.starts_with("SSH-"));
    let sshd_log = k.dir.join("sshd.log");
    let before = std::fs::read_to_string(&sshd_log).unwrap().len();
    let upload = Upload::start(&k, "cat >/dev/null", 4 << 20);
    until("sshd refuses the inner login", || {
        upload.burst();
        std::fs::read_to_string(&sshd_log).is_ok_and(|log| log[before..].to_ascii_lowercase().contains("maxstartups"))
    });
    let record = k.dir.join("runs");
    let run = format!("echo once >>{}; echo \"$SSH_CONNECTION\"", record.display());
    let out = k.exec(&["--wait", "5", "-n", &k.host, &run], b"");
    assert!(out.status.success() && out.stdout == first.stdout);
    assert_eq!(std::fs::read_to_string(record).unwrap(), "once\n");
    upload.finish();
}
