//! The endpoint of a warm connection (#459) with stock OpenSSH on both
//! sides: `ssh`, `scp`, `sftp`, `rsync` and `git` with the block that
//! `podssh mux` prints, and a stock sshd at the far end of the warm
//! connection. A host with no sshd says that a test did not run.

#![cfg(unix)]

#[path = "warm_kit/far.rs"]
mod far;
#[path = "warm_kit/lab.rs"]
mod lab;
mod warm_kit;

use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use lab::{pattern, text, until, Lab};
use podssh_ssh::warm::upstream::{Kind, Lease, Listening, Place, Refused, Say, Sink, Upstream};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Not a test: the `ProxyCommand` of the others.
#[test]
fn connect_child() {
    lab::connect_child();
}

macro_rules! lab {
    ($($word:expr),*) => {
        match Lab::new($($word),*).await {
            Some(lab) => lab,
            None => return,
        }
    };
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_command_has_its_output_its_status_its_environment_and_a_terminal() {
    let lab = lab!("command", 9, None);
    for code in [0, 7, 255] {
        let out = lab.run("ssh", &["box1", &format!("echo out; echo err >&2; exit {code}")]).await;
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(code), "out\n".into()));
        assert_eq!(text(&out.stderr), "err\n");
    }
    let mut with_env = lab.command("ssh", &["-o", "SendEnv=WARM_*", "box1", "echo $WARM_ONE"]);
    with_env.env("WARM_ONE", "a b");
    assert_eq!(text(&lab::finished(with_env, "SendEnv").await.stdout), "a b\n");

    let out = lab.ok("ssh", &["-tt", "box1", "tty; stty size; echo $TERM"]).await;
    let said = text(&out.stdout);
    // Linux names it the first way, macOS the second.
    assert!(said.starts_with("/dev/pts/") || said.starts_with("/dev/ttys"), "{said:?}");
    // A signal's end: ssh has no status for it.
    let out = lab.run("ssh", &["box1", "kill -TERM $$"]).await;
    assert_eq!(out.status.code(), Some(255), "{out:?}");
    // A break of the terminal's line reaches the far side's sshd.
    let mut ssh = lab.command("ssh", &["-tt", "box1", "echo on; cat"]);
    let mut ssh = ssh.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    ssh.stdout.as_mut().unwrap().read_exact(&mut [0; 2]).await.unwrap();
    ssh.stdin.as_mut().unwrap().write_all(b"\n~B").await.unwrap();
    let log = lab.sshd.dir.0.join("log");
    until("sshd hears of the break", || std::fs::read_to_string(&log).unwrap().contains("request break")).await;
    ssh.kill().await.unwrap();
    // What the far side refuses fails, with a line.
    let out = lab.run("ssh", &["-s", "box1", "nosuch"]).await;
    assert_eq!(out.status.code(), Some(255), "{out:?}");
    assert!(text(&out.stderr).contains("box1 refused the subsystem request"), "{out:?}");
    // X11 and the agent are refused in the way that ssh goes on from.
    let out = lab.ok("ssh", &["-A", "-X", "-o", "ForwardX11Trusted=no", "box1", "echo ran"]).await;
    assert_eq!(text(&out.stdout), "ran\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_end_of_stdin_never_overtakes_the_command() {
    let lab = lab!("eof", 9, None);
    for n in 0..60 {
        let began = Instant::now();
        let out = lab.ok("ssh", &["-n", "box1", "cat"]).await;
        assert!(began.elapsed() < Duration::from_secs(10), "run {n}");
        assert_eq!((text(&out.stdout), text(&out.stderr)), (String::new(), String::new()));
    }
}

/// A session opens in one round trip, and its terminal, its environment and
/// its command take one more together.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_terminal_and_an_environment_cost_no_round_trip_of_their_own() {
    let trip = Duration::from_millis(500);
    let lab = lab!("flight", 9, Some(trip / 2));
    let mut best = Duration::MAX;
    for _ in 0..3 {
        let mut ssh = lab.command("ssh", &["-tt", "-o", "SendEnv=WARM_*", "box1", "echo $WARM_ONE $WARM_TWO"]);
        ssh.env("WARM_ONE", "1").env("WARM_TWO", "2");
        let began = Instant::now();
        assert_eq!(text(&lab::finished(ssh, "ssh -tt").await.stdout), "1 2\r\n");
        best = best.min(began.elapsed());
    }
    eprintln!("a command with a terminal and two variables, {trip:?} away: {best:?}");
    assert!(best < trip * 3, "{best:?} is three round trips or more");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn files_are_copied_by_each_program_of_openssh_and_by_rsync_and_git() {
    let lab = lab!("files", 9, None);
    let bytes = pattern(3 << 20);
    std::fs::write(lab.path("near"), &bytes).unwrap();
    let at = |name: &str| lab.path(name).display().to_string();
    let far = |name: &str| format!("box1:{}", lab.path(name).display().to_string().replace(' ', "\\ "));
    let same = |name: &str| assert!(std::fs::read(lab.path(name)).unwrap() == bytes, "{name} differs");

    // sftp takes the path as it is; the older protocol gives it to a shell.
    let sftp_far = |name: &str| format!("box1:{}", lab.path(name).display());
    lab.ok("scp", &[&at("near"), &sftp_far("by-sftp")]).await;
    same("by-sftp");
    lab.ok("scp", &[&sftp_far("by-sftp"), &at("back-sftp")]).await;
    same("back-sftp");
    lab.ok("scp", &["-O", &at("near"), &far("by-scp")]).await;
    same("by-scp");
    lab.ok("scp", &["-O", &far("by-scp"), &at("back-scp")]).await;
    same("back-scp");

    let batch = format!("put \"{}\" \"{}\"\nget \"{}\" \"{}\"\n", at("near"), at("put"), at("put"), at("got"));
    std::fs::write(lab.path("batch"), batch).unwrap();
    lab.ok("sftp", &["-b", &at("batch"), "box1"]).await;
    same("got");

    // macOS has another rsync, which takes no path with a space (no `-s`).
    let version = std::process::Command::new("rsync").arg("--version").output();
    if version.is_ok_and(|out| !text(&out.stdout).contains("openrsync")) {
        lab.ok("rsync", &["-s", "-a", &at("near"), &sftp_far("synced")]).await;
        same("synced");
    }
    if std::process::Command::new("git").arg("--version").output().is_ok() {
        lab.ok("git", &["init", "-q", "--bare", &at("far.git")]).await;
        lab.ok("git", &["init", "-q", "-b", "main", &at("work")]).await;
        std::fs::write(lab.path("work").join("file"), &bytes).unwrap();
        let work = at("work");
        let git =
            |words: &[&'static str]| [&["-C", &work, "-c", "user.name=t", "-c", "user.email=t@t"], words].concat();
        lab.ok("git", &git(&["add", "file"])).await;
        lab.ok("git", &git(&["commit", "-qm", "one"])).await;
        let url = format!("ssh://box1{}", at("far.git").replace(' ', "%20"));
        lab.ok("git", &[&git(&["push", "-q"])[..], &[&url, "main"]].concat()).await;
        let seen = lab.ok("git", &["--git-dir", &at("far.git"), "cat-file", "-s", "main:file"]).await;
        assert_eq!(text(&seen.stdout).trim(), bytes.len().to_string());
    }
}

/// A service on the loopback that answers each connection with `tag` and
/// what it was sent, once its sender ended.
async fn echo(tag: &'static str) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut got = Vec::new();
                let _ = tcp.read_to_end(&mut got).await;
                let _ = tcp.write_all(tag.as_bytes()).await;
                let _ = tcp.write_all(&got).await;
            });
        }
    });
    port
}

async fn asked(mut stream: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin, words: &[u8]) -> Vec<u8> {
    stream.write_all(words).await.unwrap();
    stream.shutdown().await.unwrap();
    let mut got = Vec::new();
    tokio::time::timeout(lab::LIMIT, stream.read_to_end(&mut got)).await.expect("an answer").unwrap();
    got
}

async fn tcp(port: u16) -> tokio::net::TcpStream {
    tokio::net::TcpStream::connect(("127.0.0.1", port)).await.expect("the port listens")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_forwards_ports_and_sockets_to_the_far_side() {
    let lab = lab!("local", 9, None);
    let service = echo("far:").await;
    let (l, d) = (warm_kit::free_port(), warm_kit::free_port());
    let (near_socket, far_socket) = (lab.path("l.sock"), lab.path("far.sock"));
    let forwards = [
        "-L".to_string(),
        format!("{l}:127.0.0.1:{service}"),
        "-D".into(),
        format!("127.0.0.1:{d}"),
        "-L".into(),
        format!("\"{}\":\"{}\"", near_socket.display(), far_socket.display()),
    ];
    let unix = tokio::net::UnixListener::bind(&far_socket).unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = unix.accept().await.unwrap();
        stream.write_all(b"socket").await.unwrap();
    });
    // A space in a path of -L is ssh's to split, so the paths are given in
    // the configuration's words.
    let words: Vec<&str> = forwards[..4].iter().map(String::as_str).collect();
    let local = format!(
        "LocalForward={} {}",
        forwards[5].split_once(':').unwrap().0,
        format_args!("\"{}\"", far_socket.display())
    );
    let words = [&words[..], &["-o", &local]].concat();
    let (_ssh, _) = lab.stays(&words, "Entering interactive session").await;

    let bytes = pattern(1 << 20);
    assert!(asked(tcp(l).await, &bytes).await == [b"far:", &bytes[..]].concat(), "-L");
    let mut socks = tcp(d).await;
    socks.write_all(&[5, 1, 0, 5, 1, 0, 1, 127, 0, 0, 1, (service >> 8) as u8, service as u8]).await.unwrap();
    let mut reply = [0; 12];
    socks.read_exact(&mut reply).await.unwrap();
    assert_eq!(reply[3], 0, "-D: {reply:?}");
    assert_eq!(asked(socks, b"x").await, b"far:x");
    assert_eq!(asked(tokio::net::UnixStream::connect(&near_socket).await.unwrap(), b"").await, b"socket");

    let mut through = lab.command("ssh", &["-W", &format!("127.0.0.1:{service}"), "box1"]);
    let mut through = through.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = through.stdin.take().unwrap();
    stdin.write_all(b"w").await.unwrap();
    drop(stdin);
    let out = tokio::time::timeout(lab::LIMIT, through.wait_with_output()).await.expect("-W ends").unwrap();
    assert_eq!(text(&out.stdout), "far:w");
    // A target that refuses says why.
    let closed = warm_kit::free_port();
    let out = lab.run("ssh", &["-W", &format!("127.0.0.1:{closed}"), "box1"]).await;
    assert!(!out.status.success() && text(&out.stderr).contains("Connection refused"), "{out:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_far_port_is_its_clients_and_free_after_it() {
    let lab = lab!("remote", 9, None);
    let (one, two) = (echo("one:").await, echo("two:").await);
    let far = warm_kit::free_port();
    let (mut first, _) = lab.stays(&["-R", &format!("{far}:127.0.0.1:{one}")], "remote forward success").await;
    let (mut second, said) = lab.stays(&["-R", &format!("0:127.0.0.1:{two}")], "Allocated port").await;
    let chosen: u16 = said.split("Allocated port ").nth(1).and_then(|s| s.split(' ').next()).unwrap().parse().unwrap();
    let bytes = pattern(1 << 20);
    assert!(asked(tcp(far).await, &bytes).await == [b"one:", &bytes[..]].concat(), "-R with a port");
    assert_eq!(asked(tcp(chosen).await, b"x").await, b"two:x");

    // The answer to a taken port comes before the command runs.
    let ran = lab.path("ran");
    let command = format!("touch '{}'", ran.display());
    let taken = format!("{far}:127.0.0.1:{two}");
    let out = lab.run("ssh", &["-o", "ExitOnForwardFailure=yes", "-R", &taken, "box1", &command]).await;
    assert_eq!(out.status.code(), Some(255), "{out:?}");
    assert!(text(&out.stderr).contains("remote port forwarding failed"), "{out:?}");
    assert!(!ran.exists(), "the command ran before its -R was answered");

    // Each client takes its own away, the other's stays.
    first.kill().await.unwrap();
    until("the first port is free", || std::net::TcpListener::bind(("127.0.0.1", far)).is_ok()).await;
    assert_eq!(asked(tcp(chosen).await, b"y").await, b"two:y");
    second.kill().await.unwrap();
    until("no listener is left", || lab.warm.ports.count() == 0).await;
    assert!(std::net::TcpListener::bind(("127.0.0.1", chosen)).is_ok());

    // A cancel frees the port for the same client, and a socket path works.
    let control = lab.path("ctl").display().to_string();
    let socket = lab.path("r.sock");
    let master = ["-M", "-S", &control];
    let (_master, _) = lab.stays(&master, "Entering interactive session").await;
    let spec = format!("{far}:127.0.0.1:{one}");
    for op in ["forward", "cancel", "forward"] {
        lab.ok("ssh", &["-S", &control, "-O", op, "-R", &spec, "box1"]).await;
    }
    assert_eq!(asked(tcp(far).await, b"z").await, b"one:z");
    let by_socket = format!("RemoteForward=\"{}\" 127.0.0.1:{two}", socket.display());
    let (_paths, _) = lab.stays(&["-o", &by_socket], "remote forward success").await;
    assert_eq!(asked(tokio::net::UnixStream::connect(&socket).await.unwrap(), b"s").await, b"two:s");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_port_that_is_granted_after_its_client_left_is_free_again() {
    let lab = lab!("late", 9, Some(Duration::from_millis(400)));
    let far = warm_kit::free_port();
    let spec = format!("{far}:127.0.0.1:9");
    // The request is on its way: its answer takes 800 ms.
    let (mut ssh, _) = lab.stays(&["-R", &spec], "Remote connections from").await;
    until("the listener is asked for", || lab.warm.ports.count() == 1).await;
    ssh.kill().await.unwrap();
    assert!(std::net::TcpStream::connect(("127.0.0.1", far)).is_err(), "the far side has not heard of it yet");
    // It is granted, to nobody, and ended.
    until("the listener is gone", || lab.warm.ports.count() == 0).await;
    assert!(std::net::TcpListener::bind(("127.0.0.1", far)).is_ok(), "the port is taken for ever");
    // The same where who asked gave up before the answer.
    let ask = lab.warm.over.listen("localhost".into(), far.into(), Arc::new(|_| {}));
    assert!(tokio::time::timeout(Duration::from_millis(100), ask).await.is_err(), "the answer takes 800 ms");
    assert_eq!(lab.warm.ports.count(), 1);
    until("the listener that nobody waits for is gone", || lab.warm.ports.count() == 0).await;
    assert!(std::net::TcpListener::bind(("127.0.0.1", far)).is_ok(), "the port is taken for ever");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn forty_commands_at_once_each_end_with_their_own_output() {
    let lab = Arc::new(lab!("forty", 9, None));
    let control = lab.path("ctl").display().to_string();
    let (_master, _) = lab.stays(&["-M", "-S", &control], "Entering interactive session").await;
    for shared in [true, false] {
        let mut runs = Vec::new();
        for n in 0..40 {
            let (lab, control) = (lab.clone(), control.clone());
            runs.push(tokio::spawn(async move {
                let command = format!("echo {n}; exit {n}");
                let words = if shared { vec!["-S", &control, "box1", &command] } else { vec!["box1", &command] };
                let out = lab.run("ssh", &words).await;
                assert_eq!((out.status.code(), text(&out.stdout)), (Some(n), format!("{n}\n")), "{out:?}");
            }));
        }
        for run in runs {
            run.await.unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sixty_four_megabytes_go_each_way_at_once() {
    let lab = lab!("bulk", 9, None);
    let bytes = pattern(64 << 20);
    std::fs::write(lab.path("in"), &bytes).unwrap();
    let mut ssh = lab.command("ssh", &["box1", "cat"]);
    ssh.stdin(std::fs::File::open(lab.path("in")).unwrap());
    let began = Instant::now();
    let out = lab::finished(ssh, "cat").await;
    eprintln!("64 MB each way at once: {:?}", began.elapsed());
    assert!(out.stdout == bytes, "{} bytes came, {}", out.stdout.len(), text(&out.stderr));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_that_stops_reading_stops_no_other() {
    let lab = lab!("stalled", 9, None);
    let mut stalled = lab.command("ssh", &["box1", "yes"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = stalled.stdout.take().unwrap();
    let mut some = vec![0; 8 << 20];
    out.read_exact(&mut some).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let mut deaf = lab.command("ssh", &["box1", "sleep 100"]);
    let mut deaf = deaf.stdin(Stdio::piped()).spawn().unwrap();
    let mut into = deaf.stdin.take().unwrap();
    let flood = tokio::spawn(async move { while into.write_all(&[0; 65536]).await.is_ok() {} });
    for n in 0..20 {
        let began = Instant::now();
        lab.ok("ssh", &["box1", "true"]).await;
        assert!(began.elapsed() < Duration::from_secs(3), "run {n} took {:?}", began.elapsed());
    }
    // It goes on where it stopped.
    let mut more = vec![0; 32 << 20];
    tokio::time::timeout(lab::LIMIT, out.read_exact(&mut more)).await.expect("the rest comes").unwrap();
    assert!(more.as_chunks::<2>().0.iter().all(|two| two[..] == more[..2]));
    flood.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_place_of_a_session_comes_back_however_it_ends() {
    // One place: a session that keeps it stops the next.
    let lab = lab!("place", 1, None);
    std::fs::write(lab.path("in"), pattern(16 << 20)).unwrap();
    let control = lab.path("ctl").display().to_string();
    let (_master, _) = lab.stays(&["-M", "-S", &control], "Entering interactive session").await;
    for shared in [&[][..], &["-S", &control]] {
        // The far side ends with the input stopped at its full window.
        let mut ssh = lab.command("ssh", &[shared, &["box1", "sleep 0.5; echo done"]].concat());
        ssh.stdin(std::fs::File::open(lab.path("in")).unwrap());
        assert_eq!(text(&lab::finished(ssh, "a deaf command").await.stdout), "done\n");
        // The client goes with most of the output unread.
        let mut ssh = lab.command("ssh", &[shared, &["box1", "yes"]].concat()).stdout(Stdio::piped()).spawn().unwrap();
        let mut some = vec![0; 1 << 20];
        ssh.stdout.as_mut().unwrap().read_exact(&mut some).await.unwrap();
        ssh.kill().await.unwrap();
        lab.ok("ssh", &[shared, &["box1", "true"]].concat()).await;
    }
    // A status that comes after the EOF, at which a shared ssh closes its
    // side, is its status still.
    for shared in [&[][..], &["-S", &control]] {
        let out = lab.run("ssh", &[shared, &["box1", "exec >&- 2>&-; sleep 0.3; exit 7"]].concat()).await;
        assert_eq!(out.status.code(), Some(7), "{shared:?}: {out:?}");
    }
    // Who waits for the place is told so on stderr, and leaves with nothing.
    let mut holds = lab.command("ssh", &["box1", "sleep 100"]).spawn().unwrap();
    until("the place is taken", || lab.warm.over.free() == 0).await;
    let mut waits =
        lab.command("ssh", &["box1", "echo ran"]).stderr(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut said = [0; 42];
    tokio::time::timeout(lab::LIMIT, waits.stderr.as_mut().unwrap().read_exact(&mut said)).await.unwrap().unwrap();
    assert!(text(&said).starts_with("podssh: waiting for a free session on box1"), "{:?}", text(&said));
    holds.kill().await.unwrap();
    let out = tokio::time::timeout(lab::LIMIT, waits.wait_with_output()).await.unwrap().unwrap();
    assert_eq!(text(&out.stdout), "ran\n");
}

/// A connection that says of itself that it answers nothing, for each session.
struct Silent<U>(Arc<U>);

struct SilentPlace {
    _held: Box<dyn Place>,
    since: Instant,
}

impl Place for SilentPlace {
    fn silence(&self) -> Option<Duration> {
        Some(self.since.elapsed())
    }
}

impl<U: Upstream> Upstream for Silent<U> {
    fn session(&self, say: Say) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(async move {
            let (channel, place) = self.0.session(say).await?.take()?;
            Ok(Lease::new(channel, SilentPlace { _held: place, since: Instant::now() }))
        })
    }

    fn direct(&self, to: (String, u32), from: (String, u32)) -> BoxFuture<'_, Result<Lease, Refused>> {
        self.0.direct(to, from)
    }

    fn listen(&self, address: String, port: u32, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        self.0.listen(address, port, sink)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn silence_and_a_loss_are_told_on_stderr_alone() {
    let Some(lab) = Lab::with("silent", 9, None, |warm| Arc::new(Silent(warm.over.clone()))).await else { return };
    let out = lab.ok("ssh", &["box1", "sleep 3; echo out"]).await;
    assert_eq!(text(&out.stdout), "out\n");
    let said = text(&out.stderr);
    assert!(said.contains("podssh: no answer from box1 for 1 s, still waiting\n"), "{said:?}");
    assert!(said.contains("for 2 s"), "{said:?}");
    // The connection goes in the middle of a command.
    let ssh =
        lab.command("ssh", &["box1", "echo before; sleep 100"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut ssh = ssh.unwrap();
    let mut before = [0; 7];
    ssh.stdout.as_mut().unwrap().read_exact(&mut before).await.unwrap();
    lab.warm.handle.disconnect(podssh_ssh::russh::Disconnect::ByApplication, "", "").await.unwrap();
    let out = tokio::time::timeout(lab::LIMIT, ssh.wait_with_output()).await.unwrap().unwrap();
    assert_eq!(out.status.code(), Some(255));
    assert!(text(&out.stderr).contains("the connection to box1 was lost") && out.stdout.is_empty(), "{out:?}");
}

/// Gives each session, and its place refuses at the last look: the lock that
/// came once the session was there, whoever asked before it.
struct Shut<U>(Arc<U>, Arc<AtomicBool>);

struct ShutPlace(Box<dyn Place>, Arc<AtomicBool>);

impl Place for ShutPlace {
    fn allows(&self) -> Result<(), Refused> {
        self.0.allows()?;
        match self.1.load(Ordering::SeqCst) {
            true => Err(Refused::new("locked", Kind::Refused, "locked: it is over")),
            false => Ok(()),
        }
    }
}

impl<U: Upstream> Upstream for Shut<U> {
    fn session(&self, say: Say) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(async move {
            let (channel, place) = self.0.session(say).await?.take()?;
            Ok(Lease::new(channel, ShutPlace(place, self.1.clone())))
        })
    }

    fn direct(&self, to: (String, u32), from: (String, u32)) -> BoxFuture<'_, Result<Lease, Refused>> {
        self.0.direct(to, from)
    }

    fn listen(&self, address: String, port: u32, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        self.0.listen(address, port, sink)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_place_that_refuses_at_the_last_look_sends_nothing() {
    let shut = Arc::new(AtomicBool::new(true));
    let own = shut.clone();
    let Some(lab) = Lab::with("shut", 9, None, |warm| Arc::new(Shut(warm.over.clone(), own))).await else { return };
    let free = lab.warm.over.free();
    let ran = lab.path("ran").display().to_string();
    let out = lab.run("ssh", &["box1", &format!("touch '{ran}'")]).await;
    assert_eq!((out.status.code(), &*text(&out.stderr)), (Some(255), "podssh: locked: it is over\n"), "{out:?}");
    until("its place is free again", || lab.warm.over.free() == free).await;
    shut.store(false, Ordering::SeqCst);
    assert_eq!(text(&lab.ok("ssh", &["box1", &format!("ls '{ran}' 2>/dev/null; echo ran")]).await.stdout), "ran\n");
}
