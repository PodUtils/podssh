//! The carrier of a jump and the machines behind it when one of them stands
//! still or ends: real processes, a stock sshd for each machine, the test's
//! own server as the carrier that lets anybody in, and a line that can stop.
#![cfg(target_os = "linux")]

mod mux_home_kit;
mod ssh_harness;

use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mux_home_kit::{children, exec, program, runtime, signal, sshd, wait, Lab, Ran};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

/// A forwarder to the carrier that stands still when it is told to: it takes
/// connections then, and reads and gives nothing.
struct Line {
    port: u16,
    goes: watch::Sender<bool>,
    /// The bytes that each connection got from the carrier.
    came: Arc<Mutex<Vec<Arc<AtomicU64>>>>,
}

impl Line {
    async fn to(carrier: u16) -> Line {
        Line::late(carrier, Duration::ZERO).await
    }

    /// One whose bytes from the carrier come `late`.
    async fn late(carrier: u16, late: Duration) -> Line {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (port, goes) = (listener.local_addr().unwrap().port(), watch::channel(true).0);
        let came: Arc<Mutex<Vec<Arc<AtomicU64>>>> = Arc::default();
        let (all, gate) = (came.clone(), goes.clone());
        tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                let count = Arc::new(AtomicU64::new(0));
                all.lock().unwrap().push(count.clone());
                let far = TcpStream::connect(("127.0.0.1", carrier)).await.unwrap();
                let ((near_read, near_write), (far_read, far_write)) = (near.into_split(), far.into_split());
                tokio::spawn(carry(near_read, far_write, gate.subscribe(), Arc::default(), Duration::ZERO));
                tokio::spawn(carry(far_read, near_write, gate.subscribe(), count, late));
            }
        });
        Line { port, goes, came }
    }

    fn connections(&self) -> usize {
        self.came.lock().unwrap().len()
    }
}

async fn carry(
    mut from: impl AsyncReadExt + Unpin,
    mut to: impl AsyncWriteExt + Unpin,
    mut goes: watch::Receiver<bool>,
    count: Arc<AtomicU64>,
    late: Duration,
) {
    let mut buf = vec![0; 16 * 1024];
    loop {
        let _ = goes.wait_for(|goes| *goes).await;
        let Ok(n @ 1..) = from.read(&mut buf).await else { break };
        let _ = goes.wait_for(|goes| *goes).await;
        tokio::time::sleep(late).await;
        if to.write_all(&buf[..n]).await.is_err() {
            break;
        }
        count.fetch_add(n as u64, SeqCst);
    }
    let _ = to.shutdown().await;
}

/// The words of a way through the carrier behind `port`, `own` after them.
fn jump(port: u16, more: &[&str], own: Vec<String>) -> Vec<String> {
    let proxy = format!("exec:{} pipe stdio tcp:127.0.0.1:{port}", program());
    let hop = ["-J", "user@hop", "--jump-proxy", &proxy, "--jump-login", "none", "--jump-host-key", "any"];
    // `--direct` is the first word of the kit's.
    hop.iter().chain(more).map(|w| w.to_string()).chain(own.into_iter().skip(1)).collect()
}

/// A command that prints `lines` numbers, one each 0.2 s, and marks `file` at
/// its start.
fn counts(file: &std::path::Path, lines: u64) -> String {
    format!("echo ran >>{}; i=0; while [ $i -lt {lines} ]; do echo $i; i=$((i+1)); sleep 0.2; done", file.display())
}

fn is_whole(ran: Result<Ran, String>, file: &std::path::Path, lines: u64) {
    let want = (0..lines).map(|n| n.to_string()).collect::<Vec<_>>().join("\n");
    assert_eq!(ran, Ok(Ran { code: 0, out: want }));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "ran\n", "a command runs once");
}

/// The process of the sshd that serves the connection of `name`.
fn serves(rt: &tokio::runtime::Runtime, lab: &Lab, name: &str) -> i32 {
    rt.block_on(exec(&lab.home, name, "echo $PPID")).unwrap().out.parse().unwrap()
}

fn state(lab: &Lab, name: &str) -> String {
    lab.machine(name)["state"].as_str().unwrap_or_default().to_string()
}

/// A line that stands still is a pause for what runs, with a carrier of its
/// own and with a shared one. `JUMP_STILL_S` for a longer one.
#[test]
fn jump_a_line_that_stands_still_is_a_pause() {
    let still = std::env::var("JUMP_STILL_S").map_or(8, |s| s.parse().unwrap());
    let Some(lab) = Lab::new(4) else { return };
    let rt = runtime();
    let carrier = rt.block_on(ssh_harness::start(&lab.dir.join("id")));
    let line = rt.block_on(Line::to(carrier));
    for name in ["m1", "m2", "m3", "m4"] {
        let share: &[&str] = if name < "m3" { &[] } else { &["--share-carrier"] };
        lab.put(&["change", name], &jump(line.port, share, lab.words(lab.port())));
    }
    lab.good(&["start", "--all", "--processes", "solo", "--wait", "30"]);
    let lines = (still + 4) * 5;
    let runs: Vec<_> = ["m1", "m3"]
        .map(|name| {
            let (home, file) = (lab.home.clone(), lab.dir.join(format!("ran-{name}")));
            let command = counts(&file, lines);
            (name, file, rt.spawn(async move { exec(&home, name, &command).await }))
        })
        .into();
    // Input that fills each pipe on the way while nobody reads it.
    let sends: Vec<_> = ["m2", "m4"]
        .map(|name| {
            let mut client = std::process::Command::new(program());
            client.args(["mux", "exec", "--home"]).arg(&lab.home.dir).args([name, "sleep 2; wc -c"]);
            client.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            let mut client = client.spawn().unwrap();
            let mut input = client.stdin.take().unwrap();
            let sent = std::thread::spawn(move || std::io::Write::write_all(&mut input, &vec![7; 8 << 20]));
            (client, sent)
        })
        .into();
    wait("each command runs", Duration::from_secs(20), || runs.iter().all(|(_, file, _)| file.exists()).then_some(()));
    line.goes.send_replace(false);
    wait("the machines are silent", Duration::from_secs(20), || (state(&lab, "m1") == "silent").then_some(()));
    std::thread::sleep(Duration::from_secs(still));
    line.goes.send_replace(true);
    for (_, file, run) in runs {
        is_whole(rt.block_on(run).unwrap(), &file, lines);
    }
    for (client, sent) in sends {
        let out = client.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("8388608"), "{out:?}");
        sent.join().unwrap().unwrap();
    }
}

/// The carrier is kept in use where the machine behind it says nothing, as a
/// service ends a tunnel with no byte; its answers are none of the machine.
#[test]
fn jump_a_silent_machine_keeps_its_carrier_in_use() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let carrier = rt.block_on(ssh_harness::start(&lab.dir.join("id")));
    let line = rt.block_on(Line::to(carrier));
    lab.put(&["change", "m1"], &jump(line.port, &[], lab.words(lab.port())));
    lab.good(&["start", "--all", "--processes", "solo", "--wait", "30"]);
    let login = serves(&rt, &lab, "m1");
    let file = lab.dir.join("ran");
    let (home, command) = (lab.home.clone(), counts(&file, 20));
    let run = rt.spawn(async move { exec(&home, "m1", &command).await });
    wait("the command runs", Duration::from_secs(20), || file.exists().then_some(()));
    // The server and the login that serves, but not the command.
    let stopped = [login, lab.server()];
    stopped.iter().for_each(|pid| signal(*pid, libc::SIGSTOP));
    wait("the machine is silent", Duration::from_secs(20), || (state(&lab, "m1") == "silent").then_some(()));
    let since = lab.machine("m1")["silent_since"].clone();
    let first = line.came.lock().unwrap()[0].clone();
    for _ in 0..2 {
        let before = first.load(SeqCst);
        wait("a byte of the carrier", Duration::from_secs(40), || (first.load(SeqCst) > before).then_some(()));
        let now = lab.machine("m1");
        assert_eq!((&now["state"], &now["silent_since"]), (&"silent".into(), &since), "no answer of the machine came");
    }
    stopped.iter().for_each(|pid| signal(*pid, libc::SIGCONT));
    is_whole(rt.block_on(run).unwrap(), &file, 20);
}

/// Two machines on one carrier, each with its own host key, user key and
/// server: what happens to one is nothing to the other, and the server that
/// answers must be the one that is pinned.
#[test]
fn jump_each_machine_on_a_carrier_stands_alone() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (carrier, count) = rt.block_on(ssh_harness::start_counting(&lab.dir.join("id")));
    let guest = lab.dir.join("guest");
    std::fs::create_dir(&guest).unwrap();
    let mut keygen = std::process::Command::new(program());
    keygen.args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"]).arg(guest.join("id"));
    assert!(keygen.status().unwrap().success());
    let server = sshd::start_with(&guest, &guest.join("id.pub"), "LogLevel ERROR\n").unwrap();
    let share = ["--share-carrier"];
    let words = |port: u16, key: &std::path::Path| {
        let mut own = lab.words(port);
        let at = own.iter().position(|w| w == "-i").unwrap() + 1;
        own[at] = key.display().to_string();
        jump(carrier, &share, own)
    };
    lab.put(&["change", "m1"], &words(lab.port(), &lab.dir.join("id")));
    // Another limit for the first answer is no other carrier.
    lab.put(
        &["add", "m2", "--answer-limit", "45", "--host-key", &lab.key(&guest)],
        &words(server.port, &guest.join("id")),
    );
    lab.good(&["start", "--all", "--processes", "solo", "--wait", "30"]);
    assert_eq!(count.load(SeqCst), 1, "one login at the carrier");

    // The guest's server with the pin of the other one; the carrier itself in
    // the place of the machine; the wrong user key.
    let refused: [(&str, String, u16, &std::path::Path, &str); 3] = [
        ("m3", lab.key(&lab.dir), server.port, &guest.join("id"), "host_key"),
        ("m4", lab.key(&lab.dir), carrier, &lab.dir.join("id"), "host_key"),
        ("m5", lab.key(&guest), server.port, &lab.dir.join("id"), "login_refused"),
    ];
    for (name, pin, port, key, _) in &refused {
        lab.put(&["add", name, "--host-key", pin], &words(*port, key));
        let _ = lab.run(&["start", name, "--wait", "1"]);
    }
    for (name, .., code) in &refused {
        let why = wait("a refusal", Duration::from_secs(30), || {
            let machine = lab.machine(name);
            machine["reason_code"].as_str().filter(|c| c.starts_with(code)).map(String::from)
        });
        assert!(!why.is_empty() && !lab.machine(name)["connected"].as_bool().unwrap_or(false), "{name}");
    }

    let file = lab.dir.join("ran");
    let (home, command) = (lab.home.clone(), counts(&file, 25));
    let run = rt.spawn(async move { exec(&home, "m2", &command).await });
    wait("the command runs", Duration::from_secs(20), || file.exists().then_some(()));
    // One of the refused reached the carrier itself, as its target.
    let logins = count.load(SeqCst);
    let before = lab.machine("m1")["drops"].clone();
    signal(serves(&rt, &lab, "m1"), libc::SIGKILL);
    wait("the other one lost its connection", Duration::from_secs(20), || {
        (lab.machine("m1")["drops"] != before).then_some(())
    });
    wait("and is back", Duration::from_secs(20), || (state(&lab, "m1") == "up").then_some(()));
    is_whole(rt.block_on(run).unwrap(), &file, 25);
    assert_eq!(count.load(SeqCst), logins, "it came back over the same login at the carrier");
}

/// A shared carrier whose program stands still: each machine on it goes on
/// over one new carrier within seconds, and what runs is waited for.
#[test]
fn jump_a_shared_carrier_that_stands_still_is_left_at_once() {
    let Some(lab) = Lab::new(2) else { return };
    let rt = runtime();
    let carrier = rt.block_on(ssh_harness::start(&lab.dir.join("id")));
    let line = rt.block_on(Line::to(carrier));
    for name in ["m1", "m2"] {
        lab.put(&["change", name], &jump(line.port, &["--share-carrier"], lab.words(lab.port())));
    }
    lab.good(&["start", "--all", "--processes", "solo", "--wait", "30"]);
    let dials = children(lab.pid(podssh_cli::mux::home::place::Who::Guard));
    assert_eq!((dials.len(), line.connections()), (1, 1));
    let file = lab.dir.join("ran");
    let (home, command) = (lab.home.clone(), counts(&file, 50));
    let run = rt.spawn(async move { exec(&home, "m1", &command).await });
    wait("the command runs", Duration::from_secs(20), || file.exists().then_some(()));
    signal(dials[0], libc::SIGSTOP);
    let began = Instant::now();
    wait("a new carrier", Duration::from_secs(25), || (line.connections() == 2).then_some(()));
    for name in ["m1", "m2"] {
        wait("up again", Duration::from_secs(10), || (state(&lab, name) == "up").then_some(()));
        assert_eq!(rt.block_on(exec(&lab.home, name, "echo up")).unwrap().out, "up");
    }
    assert_eq!(line.connections(), 2, "one new carrier for both");
    // Longer than a replacement must answer on another road.
    std::thread::sleep(Duration::from_secs(40).saturating_sub(began.elapsed()));
    signal(dials[0], libc::SIGCONT);
    is_whole(rt.block_on(run).unwrap(), &file, 50);
}

/// A carrier that answers, each time later than a silent one is left, is not
/// left: both machines come up over the one login.
#[test]
fn jump_a_slow_shared_carrier_is_kept() {
    let Some(lab) = Lab::new(2) else { return };
    let rt = runtime();
    let carrier = rt.block_on(ssh_harness::start(&lab.dir.join("id")));
    let line = rt.block_on(Line::late(carrier, Duration::from_millis(3300)));
    for name in ["m1", "m2"] {
        lab.put(&["change", name], &jump(line.port, &["--share-carrier"], lab.words(lab.port())));
    }
    let _ = lab.run(&["start", "--all", "--processes", "solo", "--wait", "1"]);
    for name in ["m1", "m2"] {
        wait("up over a slow line", Duration::from_secs(120), || {
            assert_eq!(line.connections().max(1), 1, "a carrier that answers was left");
            (state(&lab, name) == "up").then_some(())
        });
    }
}

/// What the file of `--dial-env-file` holds is nowhere but in the program's
/// environment, and a file that others can read is refused.
#[test]
fn jump_a_secret_of_the_dial_program_is_shown_nowhere() {
    use std::os::unix::fs::PermissionsExt;
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let carrier = rt.block_on(ssh_harness::start(&lab.dir.join("id")));
    let secret = "s3cr3t-of-the-way";
    let env = lab.dir.join("env");
    podssh_relay::cache::create_new_private(&env).unwrap();
    std::fs::write(&env, format!("TOKEN={secret}\n")).unwrap();
    let dial = lab.dir.join("dial");
    let text = format!(
        "echo \"$TOKEN\" >&2\n[ -n \"$TOKEN\" ] || exit 77\nexec {} pipe stdio tcp:127.0.0.1:{carrier}\n",
        program()
    );
    std::fs::write(&dial, text).unwrap();
    let mut words = jump(carrier, &["--dial-env-file", env.to_str().unwrap()], lab.words(lab.port()));
    let at = words.iter().position(|w| w == "--jump-proxy").unwrap() + 1;
    words[at] = format!("exec:sh {}", dial.display());
    lab.put(&["change", "m1"], &words);
    let started = lab.run(&["start", "--all", "--processes", "solo", "--wait", "30"]);
    assert!(started.status.success());
    let mut seen = [started.stdout, started.stderr].concat();
    let mut looked = 0;
    let mut look = |seen: &mut Vec<u8>| {
        for words in [&["status"][..], &["status", "m1"], &["list"], &["exec", "--wait", "3", "m1", "true"]] {
            let out = lab.run(words);
            seen.extend([out.stdout, out.stderr].concat());
        }
        let mut dirs = vec![lab.home.dir.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                match entry.file_type().unwrap() {
                    kind if kind.is_dir() => dirs.push(entry.path()),
                    kind if kind.is_file() => {
                        looked += 1;
                        seen.extend(std::fs::read(entry.path()).unwrap_or_default());
                    }
                    _ => {}
                }
            }
        }
        for entry in std::fs::read_dir("/proc").unwrap().flatten() {
            seen.extend(std::fs::read(entry.path().join("cmdline")).unwrap_or_default());
        }
    };
    look(&mut seen);
    // The next dial finds a file that others can read, then one with no name.
    for (mode, text) in [(0o644, format!("TOKEN={secret}\n")), (0o600, format!("{secret}\n"))] {
        std::fs::write(&env, text).unwrap();
        std::fs::set_permissions(&env, std::fs::Permissions::from_mode(mode)).unwrap();
        children(lab.pid(podssh_cli::mux::home::place::Who::Guard)).iter().for_each(|pid| lab.kill(*pid));
        let why = wait("no connection", Duration::from_secs(20), || {
            let machine = lab.machine("m1");
            (machine["state"] != "up").then(|| machine["waiting_reason"].as_str().map(String::from))?
        });
        assert!(why.contains("dial-env-file") || why.contains("dial environment"), "{why}");
        look(&mut seen);
    }
    assert!(looked > 3);
    assert!(!String::from_utf8_lossy(&seen).contains(secret), "the secret is shown somewhere");
}

/// An agent that takes the question and never answers: no login with the
/// method `none` opens it, at the carrier or at the machine, and a login with
/// a key file says so once and goes on with the file.
#[test]
fn jump_a_silent_agent_holds_no_login() {
    let Some(mut lab) = Lab::new(1) else { return };
    let rt = runtime();
    let carrier = rt.block_on(ssh_harness::start(&lab.dir.join("id")));
    let socket = lab.dir.join("agent");
    let agent = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    agent.set_nonblocking(true).unwrap();
    let asked = || std::iter::from_fn(|| agent.accept().ok()).count();
    let known = |file: &str, key: String| {
        std::fs::write(lab.dir.join(file), format!("alias {key}\n")).unwrap();
        format!("UserKnownHostsFile={}", lab.dir.join(file).display())
    };
    let own = std::fs::read_to_string(lab.dir.join("id.pub")).unwrap();
    let pins = [known("carrier-key", own), known("machine-key", lab.key(&lab.dir))];
    let strict = ["BatchMode=yes", "StrictHostKeyChecking=yes", "GlobalKnownHostsFile=none", "HostKeyAlias=alias"];
    let at = socket.display();
    let line = format!("the SSH agent at {at} gave no answer within 5 s: the login goes on without it");
    let rows = [
        // The carrier itself stands in for a machine that takes `none`.
        (&["--login-method", "none"][..], carrier, &pins[0], "greet", ssh_harness::GREETING, 0),
        (&[], lab.port(), &pins[1], "echo up", "up\n", 1),
    ];
    for (more, port, pin, command, out, asks) in rows {
        let options: Vec<&str> = strict.iter().chain([&pin.as_str()]).flat_map(|o| ["-o", o]).collect();
        let mut run = std::process::Command::new(program());
        run.arg("ssh").args(options).args(jump(carrier, more, lab.words(port))).arg(command);
        run.env("SSH_AUTH_SOCK", &socket).env("HOME", &lab.dir).stdin(Stdio::null());
        let began = Instant::now();
        let ran = run.output().unwrap();
        let said = String::from_utf8_lossy(&ran.stderr);
        assert_eq!((String::from_utf8_lossy(&ran.stdout).as_ref(), asked()), (out, asks), "{said}");
        assert_eq!(said.matches(&line).count(), asks, "{said}");
        assert_eq!(said.lines().count(), asks, "and nothing of the carrier's key: {said}");
        assert!(began.elapsed() < Duration::from_secs(20));
    }
    lab.put(&["change", "m1"], &jump(carrier, &[], lab.words(lab.port())));
    lab.env.push(("SSH_AUTH_SOCK".into(), socket.display().to_string()));
    lab.good(&["start", "--all", "--processes", "solo", "--wait", "20"]);
    assert_eq!(rt.block_on(exec(&lab.home, "m1", "echo up")).unwrap().out, "up");
    assert!(asked() <= 1, "the carrier's login asks no agent");
}
