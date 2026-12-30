//! Stock OpenSSH through a mux of a home (#459), as a user has it: `podssh
//! mux start`, the block of `podssh mux ssh-config` in a file, and `ssh`,
//! `scp`, `sftp` and `git` with nothing more. The far end is OpenSSH's sshd.
//! The endpoint's own tests are podssh-ssh's `warm_openssh.rs`. Where a host
//! has no sshd each test says so and passes.
#![cfg(unix)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use kit::{endless_pid, group_gone_within, kit, noise, ran, silent, text, unharmed, until, waited, Kit};

/// `program` with the block of the kit's mux.
fn stock(k: &Kit, program: &str, words: &[&str]) -> Command {
    let config = k.dir.join("ssh_config");
    let mut cmd = Command::new(program);
    match program {
        "git" => cmd.env("GIT_SSH_COMMAND", format!("ssh -F '{}'", config.display())),
        _ => cmd.arg("-F").arg(&config),
    };
    cmd.args(words).env("HOME", &k.dir).current_dir(&k.dir);
    // The block names all that `connect` needs.
    cmd.env_remove("PODSSH_MUX_HOME").env_remove("SSH_AUTH_SOCK");
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd
}

fn run(k: &Kit, program: &str, words: &[&str]) -> Output {
    ran(stock(k, program, words), b"")
}

/// The kit with its mux and its block.
fn ready(name: &str, more: &[&str]) -> Option<Kit> {
    Some(prepared(kit(name, "Subsystem sftp internal-sftp\n")?, more))
}

fn prepared(k: Kit, more: &[&str]) -> Kit {
    k.started(more);
    let out = ran(k.mux(&["ssh-config", &k.host]), b"");
    assert_eq!(out.status.code(), Some(0), "ssh-config: {}", text(&out.stderr));
    std::fs::write(k.dir.join("ssh_config"), &out.stdout).unwrap();
    k
}

#[test]
fn ssh_scp_sftp_and_git_use_the_mux_with_the_block_alone() {
    let Some(k) = ready("stock", &[]) else { return };
    for code in [0, 7, 255] {
        let out = run(&k, "ssh", &["box", &format!("echo out; echo err >&2; exit {code}")]);
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(code), "out\n".into()), "{}", text(&out.stderr));
        assert_eq!(text(&out.stderr), "err\n");
    }
    let out = run(&k, "ssh", &["-tt", "box", "tty"]);
    assert!(text(&out.stdout).starts_with("/dev/"), "{out:?}");
    for _ in 0..20 {
        let out = run(&k, "ssh", &["-n", "box", "cat"]);
        assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0), "{}", text(&out.stderr));
    }
    let data = noise(3_000_000);
    std::fs::write(k.dir.join("near"), &data).unwrap();
    let there = |name: &str| format!("box:{}", k.dir.join(name).display());
    let same = |name: &str| assert!(std::fs::read(k.dir.join(name)).unwrap() == data, "{name}");
    for (name, words) in [("one", vec!["near"]), ("two", vec!["-O", "near"])] {
        let to = there(name);
        let up = run(&k, "scp", &[&words[..], &[&to]].concat());
        assert!(up.status.success(), "{}", text(&up.stderr));
        same(name);
    }
    let down = run(&k, "scp", &[&there("one"), "back"]);
    assert!(down.status.success(), "{}", text(&down.stderr));
    same("back");
    let batch = format!("get {} got\n", k.dir.join("one").display());
    std::fs::write(k.dir.join("batch"), batch).unwrap();
    let out = run(&k, "sftp", &["-b", "batch", "box"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    same("got");
    if Command::new("git").arg("--version").output().is_ok() {
        let git = |words: &[&str]| {
            let out = run(&k, "git", words);
            assert!(out.status.success(), "git {words:?}: {}", text(&out.stderr));
            text(&out.stdout)
        };
        git(&["init", "-q", "--bare", "far.git"]);
        git(&["init", "-q", "-b", "main", "work"]);
        std::fs::write(k.dir.join("work/file"), &data).unwrap();
        git(&["-C", "work", "add", "file"]);
        git(&["-C", "work", "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "one"]);
        git(&["-C", "work", "push", "-q", &format!("ssh://box{}", k.dir.join("far.git").display()), "main"]);
        assert_eq!(git(&["--git-dir", "far.git", "cat-file", "-s", "main:file"]).trim(), "3000000");
    }
    // One login served all of it.
    let log = std::fs::read_to_string(k.dir.join("sshd.log")).unwrap_or_default();
    assert_eq!(log.matches("Accepted publickey").count(), 1, "{log}");
}

#[test]
fn a_local_forward_goes_over_the_mux_and_a_lost_server_is_told() {
    let Some(mut k) = ready("fwd", &[]) else { return };
    let service = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let to = service.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok((mut tcp, _)) = service.accept() {
            let _ = tcp.write_all(b"far");
        }
    });
    let mut cmd = stock(&k, "ssh", &["-W", &format!("127.0.0.1:{to}"), "box"]);
    let mut child = cmd.stdin(Stdio::piped()).spawn().unwrap();
    let mut got = [0; 3];
    child.stdout.as_mut().unwrap().read_exact(&mut got).unwrap();
    assert_eq!(&got, b"far");
    drop(child.stdin.take());
    waited(child, "ssh -W");
    // The server goes in the middle of a command, and the next one waits for
    // its return, with a line; the first is not started again.
    let ran_once = k.dir.join("ran");
    let command = format!("echo x >>'{}'; echo on; sleep 100", ran_once.display());
    let mut child = stock(&k, "ssh", &["box", &command]).spawn().unwrap();
    let mut on = [0; 3];
    child.stdout.as_mut().unwrap().read_exact(&mut on).unwrap();
    let session = std::fs::read_to_string(k.dir.join("sshd.log")).unwrap_or_default();
    let login = session.lines().find(|line| line.contains("Accepted publickey")).expect("the mux logged in");
    let port = login.split(" port ").nth(1).and_then(|s| s.split(' ').next()).expect("the client's port").to_string();
    k.stop_server();
    // The listener is gone; the child of this server that holds the mux's
    // connection goes too, found by that connection.
    // Of its two processes the second can go with the first.
    // Not by what is there: the `lsof` of busybox names each process.
    let script = "n=1; if [ \"$(uname)\" = Linux ]; then \
                  all=$(ss -tnpH \"src 127.0.0.1 sport = :$2 dst 127.0.0.1 dport = :$1\" | grep -o 'pid=[0-9]*' | sort -u | cut -d= -f2); \
                  else all=$(lsof -nP -a -c sshd -t \"-iTCP:$1\"); fi; \
                  for pid in $all; do kill $pid 2>/dev/null && n=0; done; exit $n";
    let killed = Command::new("sh").args(["-c", script, "sh", &port, &k.port.to_string()]).status();
    assert!(killed.is_ok_and(|status| status.success()), "no process has the mux's connection");
    let out = waited(child, "the command that was lost");
    assert_eq!(out.status.code(), Some(255));
    assert!(text(&out.stderr).contains("was lost"), "{}", text(&out.stderr));
    let waits = stock(&k, "ssh", &["box", "echo back"]).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    k.start_server();
    let out = waited(waits, "the command that waited");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "back\n".into()), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&ran_once).unwrap(), "x\n", "the lost command ran once");
}

/// A stock client that is killed ends its far command, also one that writes
/// nothing, and one that its client had sent more than it reads; its place is
/// free then. No signal reaches a command whose client is there.
#[test]
fn a_silent_command_ends_with_its_stock_client() {
    let Some(k) = kit("hang-up", "MaxSessions 1\n") else { return };
    let k = prepared(k, &[]);
    let (file, after) = (k.dir.join("pid"), k.dir.join("after"));
    let rows = silent(&file);
    let full = rows[0].clone();
    for (n, (command, limit)) in rows.into_iter().chain([full]).enumerate() {
        let _ = std::fs::remove_file(&file);
        let mut cmd = stock(&k, "ssh", &["box", &command]);
        let mut child = cmd.stdin(Stdio::piped()).spawn().unwrap();
        let group = endless_pid(&file);
        // The last one's stdin is full on the whole way.
        let mut stdin = child.stdin.take().unwrap();
        let writer = (n == 5).then(|| {
            let went = Arc::new(AtomicUsize::new(0));
            let count = went.clone();
            let writer = std::thread::spawn(move || {
                let chunk = noise(1 << 16);
                while stdin.write_all(&chunk).is_ok() {
                    count.fetch_add(1, Ordering::SeqCst);
                }
            });
            let (mut last, mut since) = (0, Instant::now());
            until("the way is full", || {
                let now = went.load(Ordering::SeqCst);
                if now != last {
                    (last, since) = (now, Instant::now());
                }
                now > 0 && since.elapsed() > Duration::from_millis(500)
            });
            writer
        });
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(group_gone_within(group, limit), "{command}: it outlived its client by {limit:?} (row {n})");
        if let Some(writer) = writer {
            writer.join().unwrap();
        }
        until("its place is free", || run(&k, "ssh", &["box", "true"]).status.success());
    }
    let _ = std::fs::remove_file(&file);
    for command in unharmed(&file, &after) {
        let out = ran(stock(&k, "ssh", &["box", &command]), b"in");
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "done\n".into()), "{command}");
    }
    until("what the command left goes on", || after.exists());
    assert!(!file.exists(), "a signal reached a command whose client was there");
}

/// A service on the loopback that answers each connection with `tag` and what
/// it was sent, once its sender ended.
fn echo(tag: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok((mut tcp, _)) = listener.accept() {
            std::thread::spawn(move || {
                let mut got = Vec::new();
                let _ = tcp.read_to_end(&mut got);
                let _ = tcp.write_all(&[tag.as_bytes(), &got].concat());
            });
        }
    });
    port
}

fn asked(port: u16, words: &[u8]) -> Vec<u8> {
    answer(port, words).unwrap_or_else(|e| panic!("port {port}: {e}"))
}

/// [`asked`], of a port that may have nobody just now.
fn answer(port: u16, words: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut tcp = TcpStream::connect(("127.0.0.1", port))?;
    tcp.set_read_timeout(Some(Duration::from_secs(20)))?;
    tcp.write_all(words)?;
    tcp.shutdown(std::net::Shutdown::Write)?;
    let mut got = Vec::new();
    tcp.read_to_end(&mut got)?;
    Ok(got)
}

/// Ends its ssh with the test.
struct Stays(Child);

impl Drop for Stays {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// ssh that stays with its forwards, once `sign` is in its `-v` lines; the
/// line that has it.
fn stays(k: &Kit, words: &[&str], sign: &str) -> (Stays, String) {
    let mut child = Stays(stock(k, "ssh", &[&["-v", "-N"], words, &["box"]].concat()).spawn().unwrap());
    let lines = BufReader::new(child.0.stderr.take().unwrap()).lines();
    let (tell, told) = std::sync::mpsc::channel();
    let wanted = sign.to_string();
    // Its later lines are read too, so that it never waits on them.
    std::thread::spawn(move || {
        lines.map_while(Result::ok).filter(|line| line.contains(&wanted)).for_each(|line| drop(tell.send(line)))
    });
    let line = told.recv_timeout(Duration::from_secs(30)).unwrap_or_else(|_| panic!("{words:?}: never {sign:?}"));
    (child, line)
}

/// `-R` of a stock ssh goes through the mux: to its own client alone, a taken
/// port is refused before the command runs, and it is free once the client
/// went.
#[test]
fn a_far_port_belongs_to_its_stock_client() {
    let Some(k) = ready("remote", &[]) else { return };
    let (one, two) = (echo("one:"), echo("two:"));
    let far = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let (first, _) = stays(&k, &["-R", &format!("{far}:127.0.0.1:{one}")], "remote forward success");
    let (_second, line) = stays(&k, &["-R", &format!("0:127.0.0.1:{two}")], "Allocated port");
    let chosen = line.split("Allocated port ").nth(1).and_then(|s| s.split(' ').next()).unwrap().parse().unwrap();
    let bytes = noise(1 << 20);
    assert!(asked(far, &bytes) == [b"one:", &bytes[..]].concat(), "-R with a port");
    assert_eq!(asked(chosen, b"x"), b"two:x");

    let ran_file = k.dir.join("ran");
    let (taken, touch) = (format!("{far}:127.0.0.1:{two}"), format!("touch '{}'", ran_file.display()));
    let out = run(&k, "ssh", &["-o", "ExitOnForwardFailure=yes", "-R", &taken, "box", &touch]);
    assert!(!out.status.success() && !ran_file.exists(), "{}", text(&out.stderr));
    assert_eq!(asked(far, b"y"), b"one:y", "the first one has it still");

    let socket = k.dir.join("far.sock");
    let by_path = format!("RemoteForward=\"{}\" 127.0.0.1:{two}", socket.display());
    let (_path, _) = stays(&k, &["-o", &by_path], "remote forward success");
    let mut unix = std::os::unix::net::UnixStream::connect(&socket).unwrap();
    unix.shutdown(std::net::Shutdown::Write).unwrap();
    let mut got = Vec::new();
    unix.read_to_end(&mut got).unwrap();
    assert_eq!(got, b"two:");

    drop(first);
    until("the port is free after its client", || TcpListener::bind(("127.0.0.1", far)).is_ok());
    assert_eq!(asked(chosen, b"z"), b"two:z", "the other client's stays");
}

/// Each client that lets the machine choose has a port of its own, and a
/// standing tunnel for the port of a client waits until that one goes.
#[test]
fn the_far_port_of_a_client_is_not_moved() {
    let Some(k) = ready("lent", &[]) else { return };
    let any = |tag| format!("0:127.0.0.1:{}", echo(tag));
    let chosen = |line: &str| -> u16 {
        line.split("Allocated port ").nth(1).and_then(|s| s.split(' ').next()).unwrap().parse().unwrap()
    };
    let (first, line) = stays(&k, &["-R", &any("one:")], "Allocated port");
    let one = chosen(&line);
    let (_second, line) = stays(&k, &["-R", &any("two:")], "Allocated port");
    let two = chosen(&line);
    assert_ne!(one, two);
    assert_eq!((asked(one, b"x"), asked(two, b"x")), (b"one:x".to_vec(), b"two:x".to_vec()));

    let standing = format!("{one}:127.0.0.1:{}", echo("standing:"));
    let out = ran(k.mux(&["forward", "add", "-R", &standing, &k.host]), b"");
    let said = text(&out.stderr);
    assert!(out.status.code() == Some(75) && said.contains("an ssh -R that runs through this mux"), "{said}");
    assert_eq!(asked(one, b"x"), b"one:x", "the client has it still");
    drop(first);
    until("the standing tunnel is up", || answer(one, b"x").is_ok_and(|got| got == b"standing:x"));
    assert_eq!(asked(two, b"x"), b"two:x");
}

#[test]
fn with_no_mux_ssh_says_so_and_the_wrong_words_are_refused() {
    let Some(k) = ready("none", &[]) else { return };
    assert_eq!(ran(k.mux(&["stop", &k.host]), b"").status.code(), Some(0));
    until("the mux is gone", || !k.socket().exists());
    let out = run(&k, "ssh", &["box", "true"]);
    assert_eq!(out.status.code(), Some(255));
    assert!(text(&out.stderr).contains("podssh mux: "), "{}", text(&out.stderr));
    for (words, code) in [
        (&["connect", "box"][..], 69),
        (&["connect"], 64),
        (&["connect", "box", "more"], 64),
        (&["connect", "-L", "1:a:1", "box"], 64),
        (&["ssh-config", "box", "a b"], 64),
        (&["ssh-config", "box", "name", "more"], 64),
    ] {
        let out = ran(k.mux(words), b"");
        assert_eq!(out.status.code(), Some(code), "{words:?}: {}", text(&out.stderr));
        assert!(out.stdout.is_empty() && !out.stderr.is_empty(), "{words:?}: {out:?}");
    }
    let out = ran(k.mux(&["ssh-config", "me@box"]), b"");
    assert!(text(&out.stdout).starts_with("Host box\n"), "{}", text(&out.stdout));
    // With no home a mux of this system is a control master.
    let mut bare = k.mux(&["connect", "box"]);
    bare.env_remove("PODSSH_MUX_HOME");
    let out = ran(bare, b"");
    assert_eq!(out.status.code(), Some(64), "{}", text(&out.stderr));
}

/// `true` by stock ssh and by `exec`, in turns, beside the server and 290 ms
/// away; and 48 MB each way at 290 ms and 100 Mbit/s.
#[test]
#[ignore = "a measurement"]
fn measure_the_cost_of_stock_ssh() {
    let trip = Duration::from_millis(145);
    for (at, delay) in [("0 ms", Duration::ZERO), ("290 ms", trip)] {
        let Some(k) = kit(&at.replace(' ', ""), "") else { return };
        let k = prepared(k.far(delay), &[]);
        let mut times = [Vec::new(), Vec::new()];
        for _ in 0..60 {
            let began = Instant::now();
            assert!(run(&k, "ssh", &["box", "true"]).status.success());
            times[0].push(began.elapsed());
            let began = Instant::now();
            assert!(k.exec(&[&k.host, "true"], b"").status.success());
            times[1].push(began.elapsed());
        }
        for (what, times) in ["ssh", "podssh mux exec"].iter().zip(&mut times) {
            times.sort();
            eprintln!("{at:7} {what:16} p50 {:>9.2?}  p95 {:>9.2?}", times[30], times[57]);
        }
    }
    let Some(k) = kit("bulk", "Subsystem sftp internal-sftp\n") else { return };
    let k = prepared(k.far_and_slow(trip, 12_500_000), &[]);
    std::fs::write(k.dir.join("in"), noise(48 << 20)).unwrap();
    let there = format!("box:{}", k.dir.join("in").display());
    let up = format!("box:{}", k.dir.join("up").display());
    let cat = format!("cat {}", k.dir.join("in").display());
    for (what, program, words) in [
        ("ssh cat", "ssh", vec!["box", &*cat]),
        ("scp -O down", "scp", vec!["-O", &*there, "back"]),
        ("scp down", "scp", vec![&*there, "back"]),
        ("scp up", "scp", vec!["in", &*up]),
    ] {
        let began = Instant::now();
        assert!(run(&k, program, &words).status.success());
        eprintln!("{what:12} 48 MB, 290 ms, 100 Mbit/s: {:.1?}", began.elapsed());
    }
}
