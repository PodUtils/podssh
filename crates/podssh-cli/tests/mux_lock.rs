//! `--lock-file FILE` of a mux of a home and of a machine: while FILE is there
//! each new command, forward, stream and stock `ssh` is refused with its first
//! line, and nothing goes out. Processes against OpenSSH's sshd; where a host
//! has none each test says so and passes.
#![cfg(target_os = "linux")]
// The kit of one mux and that of a home have the same sshd.
#![allow(clippy::duplicate_mod)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;
mod mux_home_kit;
#[allow(dead_code)]
#[path = "mux_engine/way.rs"]
mod way;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use podssh_cli::mux::home::place::Who;
use serde_json::Value;

use kit::{kit, object, ran, text, until, waited, Kit};
use mux_home_kit::{children, exec, runtime, wait, Lab};
use way::{pids, row, start, way};

const SOON: Duration = Duration::from_secs(20);
const WHY: &str = "held by bob until noon";

fn asked(k: &Kit, words: &[&str]) -> Output {
    ran(k.mux(words), b"")
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Lock with the reason [`WHY`], whole from its first moment.
fn lock(file: &Path) {
    let aside = file.with_extension("new");
    std::fs::write(&aside, format!("{WHY}\nby the lab's calendar\n")).unwrap();
    std::fs::rename(&aside, file).unwrap();
}

/// A command that must be refused: 77, the reason, and nothing ran.
fn refused(k: &Kit, words: &[&str]) {
    let (file, mark) = (k.dir.join("r.json"), k.dir.join("ran"));
    let command = format!("touch {}", mark.display());
    let mut all = vec!["exec", "-n", "--result", file.to_str().unwrap()];
    all.extend_from_slice(words);
    let out = asked(k, &[&all[..], &[&*k.host, &command]].concat());
    is_refused(k, &out);
    assert!(!mark.exists(), "it ran");
}

fn is_refused(k: &Kit, out: &Output) {
    assert_eq!(out.status.code(), Some(77), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains(WHY) && !text(&out.stderr).contains("calendar"), "{}", text(&out.stderr));
    let got = object(&k.dir.join("r.json"));
    assert_eq!(
        (&got["sent"], &got["kind"], &got["reason_code"], &got["error"], &got["exit_code"]),
        (&false.into(), &"refused".into(), &"locked".into(), &format!("locked: {WHY}").into(), &Value::Null),
        "{got}"
    );
}

/// Stock `ssh` through the mux, by the block that `ssh-config` writes.
fn stock(k: &Kit, words: &[&str]) -> Command {
    let out = asked(k, &["ssh-config", &k.host, "mybox"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let config = k.dir.join("stock");
    std::fs::write(&config, &out.stdout).unwrap();
    let mut cmd = Command::new("ssh");
    cmd.arg("-F").arg(config).args(words).env("HOME", &k.dir);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd
}

/// What the client of the port `at` gets until its stream ends.
fn through(at: u16) -> Vec<u8> {
    let mut got = Vec::new();
    if let Ok(stream) = TcpStream::connect(("127.0.0.1", at)) {
        stream.set_read_timeout(Some(SOON)).unwrap();
        let _ = stream.take(4).read_to_end(&mut got);
    }
    got
}

/// Each kind of new work is refused while the file is there, and works again
/// once it is gone, over the same connection; what ran goes on. The path was
/// relative to the directory of the start.
#[test]
fn a_locked_mux_refuses_each_new_work_and_keeps_what_runs() {
    let Some(k) = kit("l-all", "") else { return };
    let (near, far, added) = (free_port(), free_port(), free_port());
    let to_sshd = |port: u16| format!("127.0.0.1:{port}:127.0.0.1:{}", k.port);
    let (local, remote) = (to_sshd(near), to_sshd(far));
    k.started(&["--lock-file", "sub/lock", "-L", &local, "-R", &remote]);
    std::fs::create_dir(k.dir.join("sub")).unwrap();
    let file = k.dir.join("sub/lock");
    let pid = k.pid();
    until("both forwards serve", || through(near) == b"SSH-" && through(far) == b"SSH-");
    let mark = k.dir.join("runs");
    let long = format!("touch {}; sleep 6; echo whole", mark.display());
    let runs = k.mux(&["exec", "-n", &k.host, &long]).spawn().unwrap();
    let stock_mark = k.dir.join("stock-runs");
    let stock_command = format!("touch {}; echo in; sleep 6; echo whole", stock_mark.display());
    let stock_runs = stock(&k, &["mybox", &stock_command]).spawn().unwrap();
    // An open session can still be waiting for its command's final lock check.
    until("both commands started at the server", || mark.exists() && stock_mark.exists());

    lock(&file);
    refused(&k, &[]);
    refused(&k, &["--wait", "30"]);
    let refused_mark = k.dir.join("ran-by-stock");
    let new_command = format!("touch {}; echo no", refused_mark.display());
    let out = waited(stock(&k, &["mybox", &new_command]).spawn().unwrap(), "stock ssh");
    assert!(!refused_mark.exists(), "stock ssh ran the refused command");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(255), String::new()), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains(WHY), "{}", text(&out.stderr));
    let to = format!("127.0.0.1:{}", k.port);
    let out = waited(stock(&k, &["-W", &to, "mybox"]).spawn().unwrap(), "stock ssh -W");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(255), String::new()), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains(WHY), "{}", text(&out.stderr));
    assert_eq!((through(near), through(far)), (Vec::new(), Vec::new()), "a stream of a forward that stands");
    for flag in ["-L", "-R"] {
        let out = asked(&k, &["forward", "add", flag, &to_sshd(added), &k.host]);
        assert_eq!(out.status.code(), Some(77), "{flag}: {}", text(&out.stderr));
        assert!(text(&out.stderr).contains(WHY), "{flag}: {}", text(&out.stderr));
    }
    assert_eq!(text(&asked(&k, &["forward", "list", &k.host]).stdout).lines().count(), 2, "none was kept");
    let out = asked(&k, &["check", &k.host]);
    assert_eq!(out.status.code(), Some(77), "{}", text(&out.stderr));
    assert!(text(&out.stdout).starts_with(&format!("locked\t{pid}\t")), "{}", text(&out.stdout));
    assert!(text(&out.stderr).contains(WHY), "{}", text(&out.stderr));
    let row = k.row();
    let path = file.canonicalize().unwrap().display().to_string();
    assert_eq!((&row["state"], &row["locked"], &row["lock_reason"]), (&"up".into(), &true.into(), &WHY.into()));
    assert_eq!(row["lock_file"], path, "{row}");
    for (child, first) in [(runs, ""), (stock_runs, "in\n")] {
        let out = waited(child, "what ran before");
        assert_eq!(
            (out.status.code(), text(&out.stdout)),
            (Some(0), format!("{first}whole\n")),
            "{}",
            text(&out.stderr)
        );
    }
    // Another start says nothing of the file that the mux has.
    let out = k.start(&["--lock-file", "sub/lock"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("--lock-file"), "{}", text(&out.stderr));
    // One that asks for another file, or for the first, gets no mux without it.
    let out = k.start(&["--lock-file", "other"]);
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(78), String::new()), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("has the lock file"), "{}", text(&out.stderr));

    std::fs::remove_file(&file).unwrap();
    assert_eq!(text(&k.exec(&["-n", &k.host, "echo back"], b"").stdout), "back\n");
    let out = waited(stock(&k, &["mybox", "echo back"]).spawn().unwrap(), "stock ssh");
    assert_eq!(text(&out.stdout), "back\n", "{}", text(&out.stderr));
    assert_eq!((&*through(near), &*through(far)), (&b"SSH-"[..], &b"SSH-"[..]));
    assert_eq!((k.pid(), &k.row()["drops"]), (pid, &0.into()));
}

/// A command that waits for its machine, by `exec` and by stock `ssh`, ends
/// within a second or so of the lock, and no dial is made for one that comes.
#[test]
fn a_command_that_waits_is_refused_once_the_file_is_there() {
    let Some(k) = kit("l-waits", "MaxStartups 100\n") else { return };
    let (shut, file) = (k.dir.join("shut"), k.dir.join("lock"));
    let way = way(&k, &format!("[ -e {} ] && exec sleep 600", shut.display()));
    let (near, lock_file) = (free_port(), file.to_str().unwrap());
    let local = format!("127.0.0.1:{near}:127.0.0.1:{}", k.port);
    assert_eq!(start(&k, &way, &["--lock-file", lock_file, "-L", &local]).status.code(), Some(0));
    let by_stock = stock(&k, &["mybox", "echo no"]);
    std::fs::write(&shut, "").unwrap();
    // SAFETY: a signal to the program that this test's own mux started.
    assert_eq!(unsafe { libc::kill(*pids(&k).last().unwrap(), libc::SIGKILL) }, 0);
    until("the loss is seen", || row(&k)["connected"] == false);
    let mark = k.dir.join("ran");
    let command = format!("touch {}", mark.display());
    let result = k.dir.join("r.json");
    let mut waits = k.mux(&["exec", "-n", "--result", result.to_str().unwrap(), &k.host, &command]).spawn().unwrap();
    let mut by_stock = { by_stock }.spawn().unwrap();
    let stream = std::thread::spawn(move || (through(near), Instant::now()));
    until("both wait", || row(&k)["sessions_waiting"] == 2);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!((waits.try_wait().unwrap(), by_stock.try_wait().unwrap()), (None, None), "they wait");
    assert!(!stream.is_finished(), "the stream waits");
    let dials = pids(&k).len();
    lock(&file);
    let locked = Instant::now();
    let out = waited(waits, "the command that waits");
    assert!(locked.elapsed() < Duration::from_secs(2), "{:?}", locked.elapsed());
    is_refused(&k, &out);
    let (got, ended) = stream.join().unwrap();
    assert!(got.is_empty() && ended - locked < Duration::from_secs(2), "{got:?} after {:?}", ended - locked);
    let out = waited(by_stock, "stock ssh that waits");
    assert!(locked.elapsed() < Duration::from_secs(3), "{:?}", locked.elapsed());
    assert_eq!(out.status.code(), Some(255));
    assert!(text(&out.stderr).contains(WHY), "{}", text(&out.stderr));
    refused(&k, &["--wait", "20"]);
    assert_eq!((mark.exists(), pids(&k).len()), (false, dials));
}

/// The way itself locks the machine, right before the login that each command
/// waits for: their sessions are there before the next look of a wait, so only
/// the look right before the request is left to stop them.
#[test]
fn the_last_look_is_right_before_the_command_goes_out() {
    let Some(k) = kit("l-last", "MaxStartups 100\n") else { return };
    let (shut, file) = (k.dir.join("shut"), k.dir.join("lock"));
    let (s, f) = (shut.display(), file.display());
    let way = way(&k, &format!("if [ -e {s} ]; then while [ -e {s} ]; do sleep 0.02; done; echo '{WHY}' >{f}; fi"));
    assert_eq!(start(&k, &way, &["--lock-file", file.to_str().unwrap()]).status.code(), Some(0));
    drop(stock(&k, &["mybox"]));
    std::fs::write(&shut, "").unwrap();
    // SAFETY: a signal to the program that this test's own mux started.
    assert_eq!(unsafe { libc::kill(*pids(&k).last().unwrap(), libc::SIGKILL) }, 0);
    until("the loss is seen", || row(&k)["connected"] == false);
    let mut all = Vec::new();
    for n in 0..8 {
        let mark = format!("touch {}/ran-{n}", k.dir.display());
        let result = k.dir.join(format!("{n}.json"));
        let by_exec = ["exec", "-n", "--result", result.to_str().unwrap(), &k.host, &mark];
        let mut cmd = match n % 4 {
            3 => stock(&k, &["mybox", &mark]),
            _ => k.mux(&by_exec),
        };
        all.push((n, cmd.spawn().unwrap()));
        // Each looks at another moment.
        std::thread::sleep(Duration::from_millis(60));
    }
    until("all wait", || row(&k)["sessions_waiting"] == 8);
    std::fs::remove_file(&shut).unwrap();
    for (n, child) in all {
        let out = waited(child, "a command that waits");
        let by_stock = n % 4 == 3;
        assert_eq!(out.status.code(), Some(if by_stock { 255 } else { 77 }), "{n}: {}", text(&out.stderr));
        assert!(text(&out.stderr).contains(WHY), "{n}: {}", text(&out.stderr));
        assert!(!k.dir.join(format!("ran-{n}")).exists(), "{n} ran");
        assert!(by_stock || object(&k.dir.join(format!("{n}.json")))["sent"] == false);
    }
    // Each place comes back a moment after its client has the answer.
    until("no place is kept", || row(&k)["sessions_open"] == 0);
}

/// The file comes and goes while commands do. One that was begun after it was
/// there never runs, one that was refused never ran, and each other one did.
#[test]
fn no_command_slips_past_the_file() {
    let Some(k) = kit("l-race", "") else { return };
    let (file, ran) = (k.dir.join("lock"), k.dir.join("ran"));
    std::fs::create_dir(&ran).unwrap();
    k.started(&["--lock-file", file.to_str().unwrap()]);
    let begin = |name: &str| {
        let result = k.dir.join(format!("{name}.json"));
        let command = format!("touch {}/{name}", ran.display());
        k.mux(&["exec", "-n", "--result", result.to_str().unwrap(), &k.host, &command]).spawn().unwrap()
    };
    let (mut refusals, mut runs) = (0, 0);
    for round in 0..25 {
        let _ = std::fs::remove_file(&file);
        let mut all = Vec::new();
        for n in 0..6 {
            if n == 3 {
                std::thread::sleep(Duration::from_millis(round * 2));
                lock(&file);
            }
            let name = format!("{round}-{n}");
            all.push((n >= 3, begin(&name), name));
        }
        for (after, child, name) in all {
            let out = waited(child, &name);
            let (sent, there) = (object(&k.dir.join(format!("{name}.json")))["sent"] == true, ran.join(&name).exists());
            assert_eq!(sent, there, "{name}: {}", text(&out.stderr));
            assert_eq!(out.status.code(), Some(if sent { 0 } else { 77 }), "{name}: {}", text(&out.stderr));
            assert!(!(after && there), "{name} was begun under the lock and ran");
            *if sent { &mut runs } else { &mut refusals } += 1;
        }
    }
    eprintln!("{runs} ran, {refusals} were refused");
    assert!(runs > 0 && refusals >= 75);
}

/// A stream that waits for the line as the lock comes: the server is not
/// asked for it, and its client hears the end.
#[test]
fn a_stream_that_waits_as_the_lock_comes_is_never_opened() {
    let Some(k) = kit("l-late", "") else { return };
    let (near, file) = (free_port(), k.dir.join("lock"));
    let target = TcpListener::bind("127.0.0.1:0").unwrap();
    let local = format!("127.0.0.1:{near}:127.0.0.1:{}", target.local_addr().unwrap().port());
    let started = start(&k, &way(&k, ""), &["--lock-file", file.to_str().unwrap(), "-L", &local]);
    assert_eq!(started.status.code(), Some(0), "{}", text(&started.stderr));
    let through_it = || {
        let mut client = TcpStream::connect(("127.0.0.1", near)).unwrap();
        client.write_all(b"hello").unwrap();
        client
    };
    let heard = |stream: TcpStream, most: u64| {
        stream.set_read_timeout(Some(SOON)).unwrap();
        let mut got = Vec::new();
        stream.take(most).read_to_end(&mut got).map(|_| got)
    };
    let first = through_it();
    assert_eq!(heard(target.accept().unwrap().0, 5).unwrap(), b"hello");
    drop(first);
    let line = *pids(&k).last().unwrap();
    // SAFETY: signals to the program that this test's own mux started.
    let signal = |signal: i32| assert_eq!(unsafe { libc::kill(line, signal) }, 0);
    // The line carries nothing now.
    signal(libc::SIGSTOP);
    // One of its threads hears of the signal first, and the others run on
    // until it has a processor.
    let stands = || std::fs::read_to_string(format!("/proc/{line}/stat")).unwrap().contains(") T ");
    until("the line stands", stands);
    let client = through_it();
    std::thread::sleep(Duration::from_millis(700));
    target.set_nonblocking(true).unwrap();
    assert!(target.accept().is_err(), "the server heard of it before the lock");
    target.set_nonblocking(false).unwrap();
    lock(&file);
    signal(libc::SIGCONT);
    // The connection is asked before the open, and the lock comes meanwhile:
    // the server is not asked for this one, nor for one that comes later.
    assert_eq!(heard(client, 5).unwrap_or_default(), b"");
    assert_eq!(heard(through_it(), 5).unwrap_or_default(), b"");
    target.set_nonblocking(true).unwrap();
    assert!(target.accept().is_err(), "the server was asked for a stream under the lock");
}

/// The channel of a stream is opened by the server after the lock came: the
/// target sees a connection, and no byte of the client.
#[test]
fn a_stream_that_opens_under_the_lock_carries_nothing() {
    let Some(k) = kit("l-late", "") else { return };
    let (near, file) = (free_port(), k.dir.join("lock"));
    let target = TcpListener::bind("127.0.0.1:0").unwrap();
    let local = format!("127.0.0.1:{near}:127.0.0.1:{}", target.local_addr().unwrap().port());
    let started = start(&k, &way(&k, ""), &["--lock-file", file.to_str().unwrap(), "-L", &local]);
    assert_eq!(started.status.code(), Some(0), "{}", text(&started.stderr));
    let through_it = || {
        let mut client = TcpStream::connect(("127.0.0.1", near)).unwrap();
        client.write_all(b"hello").unwrap();
        client
    };
    let heard = |stream: TcpStream, most: u64| {
        stream.set_read_timeout(Some(SOON)).unwrap();
        let mut got = Vec::new();
        stream.take(most).read_to_end(&mut got).map(|_| got)
    };
    use std::os::fd::AsRawFd;
    target.set_nonblocking(true).unwrap();
    let accept = || wait("target accepted", SOON, || target.accept().ok().map(|(stream, _)| stream));
    let first = through_it();
    assert_eq!(heard(accept(), 5).unwrap(), b"hello");
    drop(first);

    // Hold the target connect, after the probe on the SSH connection has succeeded.
    // Linux accepts one pending connection with backlog zero.
    // SAFETY: this test owns the listening socket.
    assert_eq!(unsafe { libc::listen(target.as_raw_fd(), 0) }, 0);
    let address = target.local_addr().unwrap();
    let filler = TcpStream::connect_timeout(&address, SOON).unwrap();
    let client = through_it();
    let loopback = u32::from_ne_bytes(std::net::Ipv4Addr::LOCALHOST.octets());
    let port = format!("{loopback:08X}:{:04X}", address.port());
    wait("the SSH server is connecting to the full listener", SOON, || {
        std::fs::read_to_string("/proc/net/tcp")
            .unwrap()
            .lines()
            .any(|line| {
                let mut columns = line.split_whitespace().skip(2);
                columns.next() == Some(&port) && columns.next() == Some("02")
            })
            .then_some(())
    });
    lock(&file);
    drop(accept());
    drop(filler);
    assert_eq!(heard(accept(), 5).unwrap(), b"", "bytes went under the lock");
    assert_eq!(heard(client, 5).unwrap_or_default(), b"");
    // One that comes under the lock is not even opened at the server.
    assert_eq!(heard(through_it(), 5).unwrap_or_default(), b"");
    target.set_nonblocking(true).unwrap();
    assert!(target.accept().is_err(), "the server was asked for it");
}

/// One machine of a home is locked and the other is not; `change` gives and
/// takes the file with no new connection, `status` names it, and a home that
/// does not run is not started for a locked machine.
#[test]
fn a_machine_of_a_home_has_a_lock_of_its_own() {
    let Some(lab) = Lab::new(2) else { return };
    let file = lab.dir.join("lock");
    lab.start();
    let since = lab.machine("m1")["since"].clone();
    assert_eq!(lab.machine("m1")["lock_file"], serde_json::Value::Null);
    lab.good(&["change", "m1", "--lock-file", file.to_str().unwrap()]);
    let runtime = runtime();
    let run = |name: &str| runtime.block_on(exec(&lab.home, name, "echo ran")).map(|ran| ran.out);
    assert_eq!(run("m1").as_deref(), Ok("ran"));
    lock(&file);
    assert_eq!(run("m2").as_deref(), Ok("ran"));
    let out = lab.typed(&["exec", "m1", "echo ran"], b"");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(77), String::new()), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains(WHY), "{}", text(&out.stderr));
    let row = lab.machine("m1");
    assert_eq!((&row["state"], &row["locked"], &row["lock_reason"]), (&"up".into(), &true.into(), &WHY.into()));
    assert_eq!((&row["lock_file"], &row["since"]), (&file.to_str().unwrap().into(), &since));
    assert_eq!(lab.machine("m2")["locked"], false);
    assert!(text(&lab.typed(&["status", "m1"], b"").stdout).contains(&format!("locked: {WHY}")));
    let (code, no) = lab.ask(&["tunnel", "add", "m1", "-R", &format!("{}:127.0.0.1:9", free_port())]);
    assert_eq!((code, &no["reason_code"], &no["kind"]), (77, &"locked".into(), &"refused".into()), "{no}");
    assert_eq!(lab.good(&["tunnel", "list"])["tunnels"].as_array().unwrap().len(), 0);
    // A new process of the home has the file too, and connects all the same.
    lab.good(&["restart"]);
    lab.all_up();
    assert!(run("m1").is_err());

    lab.good(&["stop", "--all"]);
    std::fs::remove_file(lab.home.stopped()).unwrap();
    let (code, state) = lab.ask(&["status", "m1"]);
    assert_eq!((code, &state["machines"][0]["lock_reason"]), (69, &WHY.into()));
    let starts = lab.log().matches(" starts, ").count();
    assert_eq!(lab.typed(&["exec", "m1", "echo ran"], b"").status.code(), Some(77));
    assert_eq!(lab.log().matches(" starts, ").count(), starts, "the home was started for a locked machine");
    assert!(!lab.home.held(Who::Guard));
    lab.start();
    assert!(run("m1").is_err());
    lab.good(&["change", "m1", "--lock-file", "none"]);
    assert_eq!(run("m1").as_deref(), Ok("ran"), "with the file still there");
    assert_eq!(lab.machine("m1")["lock_file"], serde_json::Value::Null);
}

/// A standing `-R` that is asked for again after a break waits while the
/// machine is locked, and is back by itself once it is not.
#[test]
fn a_tunnel_waits_behind_the_lock_and_comes_back() {
    let Some(lab) = Lab::new(1) else { return };
    let (file, far) = (lab.dir.join("lock"), free_port());
    lab.good(&["change", "m1", "--lock-file", file.to_str().unwrap()]);
    lab.start();
    lab.good(&["tunnel", "add", "m1", "-R", &format!("{far}:127.0.0.1:{}", lab.port())]);
    wait("the tunnel serves", SOON, || (through(far) == b"SSH-").then_some(()));
    lock(&file);
    // The server of a login can have a child, which has the connection.
    for login in lab.logins() {
        children(login).into_iter().chain([login]).for_each(|pid| lab.kill(pid));
    }
    let tunnel = || lab.good(&["tunnel", "list"])["tunnels"][0].clone();
    wait("the tunnel says why it waits", SOON, || (tunnel()["reason_code"] == "locked").then_some(()));
    assert_eq!(lab.all_up()["machines"][0]["state"], "up", "the connection is made again");
    assert_eq!(through(far), b"");
    std::fs::remove_file(&file).unwrap();
    wait("the tunnel is back", SOON, || (through(far) == b"SSH-").then_some(()));
}

/// The flag where it means nothing, and with no file.
#[test]
fn the_flag_is_refused_where_it_would_do_nothing() {
    let Some(k) = kit("l-flag", "") else { return };
    for words in [&["exec", "--lock-file", "x", "box", "true"][..], &["start", "--lock-file", "", "box"]] {
        let out = asked(&k, words);
        assert_eq!(out.status.code(), Some(64), "{words:?}: {}", text(&out.stderr));
    }
    let out = ran(k.master(&["start", "--lock-file", "x", "box"]), b"");
    assert_eq!(out.status.code(), Some(64), "a control master: {}", text(&out.stderr));
}
