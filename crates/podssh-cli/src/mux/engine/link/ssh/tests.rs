//! The link over a stock sshd on this machine's loopback, on a port of the
//! test: its session process killed or stopped, its own questions, and each
//! refusal. Where no sshd is installed each test says so and passes.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use podssh_ssh::russh::ChannelMsg;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::super::script::{places, secs};
use super::super::{Kind, Link, Phase, Refused, Settings, State};
use super::*;
use crate::ssh::args::SshArgs;
use crate::ssh::resolve::{local_user, resolve, Env};

/// A home with a key of its own and an sshd that takes it.
struct Box1 {
    dir: PathBuf,
    port: u16,
    sshd: Child,
}

impl Drop for Box1 {
    fn drop(&mut self) {
        let _ = self.sshd.kill();
        let _ = self.sshd.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn keygen(file: &Path) {
    let made = Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(file).status();
    assert!(made.is_ok_and(|s| s.success()), "ssh-keygen");
}

impl Box1 {
    /// The server, with the lines `more` in its configuration; `None` with no
    /// sshd here, which fails in the gate's step `mux` (`PODSSH_TEST_SSHD`).
    fn start(more: &str) -> Option<Box1> {
        let sshd = ["/usr/sbin/sshd", "/usr/local/sbin/sshd"].map(PathBuf::from).into_iter().find(|p| p.is_file());
        let Some(sshd) = sshd else {
            assert!(std::env::var_os("PODSSH_TEST_SSHD").is_none(), "no sshd here");
            eprintln!("did not run: no sshd here");
            return None;
        };
        let dir = std::env::temp_dir().join(format!("podssh-link-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        for key in ["host", "other", "user", "stranger"] {
            keygen(&dir.join(key));
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let at = |name: &str| dir.join(name).display().to_string();
        let config = format!(
            "ListenAddress 127.0.0.1\nPort {port}\nHostKey {}\nAuthorizedKeysFile {}\nStrictModes no\nUsePAM no\n\
             PasswordAuthentication no\nKbdInteractiveAuthentication no\nPidFile none\nMaxStartups 100\n{more}\n",
            at("host"),
            at("user.pub")
        );
        std::fs::write(dir.join("sshd_config"), config).unwrap();
        let log = std::fs::File::create(dir.join("sshd.log")).unwrap();
        let (null, config) = (Stdio::null, dir.join("sshd_config"));
        let mut child = Command::new(&sshd);
        child.args(["-D", "-e", "-f"]).arg(config).stdin(null()).stdout(null()).stderr(log);
        let sshd = child.spawn().unwrap();
        let box1 = Box1 { dir, port, sshd };
        box1.knows("host");
        for _ in 0..200 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return Some(box1);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("the sshd did not start");
    }

    /// The client's known_hosts names `key` for the server.
    fn knows(&self, key: &str) {
        let line = std::fs::read_to_string(self.dir.join(format!("{key}.pub"))).unwrap();
        std::fs::write(self.dir.join("known"), format!("[127.0.0.1]:{} {line}", self.port)).unwrap();
    }

    fn resolved(&self, key: &str, more: impl FnOnce(&mut SshArgs)) -> Resolved {
        let at = |name: &str| self.dir.join(name).display().to_string();
        let mut args = SshArgs {
            destination: Some("127.0.0.1".into()),
            port: Some(self.port.to_string()),
            direct: true,
            identity_files: vec![at(key)],
            options: vec![
                format!("UserKnownHostsFile={}", at("known")),
                "GlobalKnownHostsFile=none".into(),
                "StrictHostKeyChecking=yes".into(),
                "IdentitiesOnly=yes".into(),
                "ServerAliveInterval=1".into(),
            ],
            ..SshArgs::default()
        };
        more(&mut args);
        let env = Env { home: Some(self.dir.clone()), user: local_user().name, ..Env::default() };
        resolve(&args, &env).unwrap()
    }

    fn link(&self) -> Link<SshDialer> {
        link(self.resolved("user", |_| {}))
    }
}

fn link(resolved: Resolved) -> Link<SshDialer> {
    Link::start(SshDialer::new(vec![resolved]), Settings::new("box1"), places(4))
}

async fn current(link: &Link<SshDialer>) -> Arc<SshConn> {
    link.current(Some(Instant::now() + secs(30)), Arc::new(|line| eprintln!("{line}"))).await.unwrap()
}

/// Run `command` on `conn`: its output, once it ended with status 0.
async fn run(conn: &Arc<SshConn>, command: &str) -> Result<String, String> {
    let _work = conn.work();
    let mut channel = conn.handle().channel_open_session().await.map_err(|e| format!("open: {e}"))?;
    channel.exec(true, command).await.map_err(|e| format!("exec: {e}"))?;
    let (mut out, mut status) = (Vec::new(), None);
    while let Some(message) = channel.wait().await {
        match message {
            ChannelMsg::Data { data } => out.extend_from_slice(&data),
            ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
            _ => {}
        }
    }
    let out = String::from_utf8_lossy(&out).trim().to_string();
    if status == Some(0) {
        Ok(out)
    } else {
        Err(format!("status {status:?}, output {out:?}"))
    }
}

/// The sshd process that serves `conn`: the parent of its command.
async fn server(conn: &Arc<SshConn>) -> i32 {
    run(conn, "echo $PPID").await.unwrap().parse().unwrap()
}

fn signal(pid: i32, signal: i32) {
    assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
}

async fn until(link: &Link<SshDialer>, what: &str, most: Duration, is: impl FnMut(&State) -> bool) -> Duration {
    let (started, mut watch) = (Instant::now(), link.watch());
    let found = tokio::time::timeout(most, watch.wait_for(is)).await.is_ok_and(|r| r.is_ok());
    assert!(found, "not {what} within {most:?}: {:?}", link.watch().borrow());
    started.elapsed()
}

fn state(link: &Link<SshDialer>) -> State {
    link.watch().borrow().clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_killed_session_process_is_a_loss_and_the_next_command_runs() {
    let Some(box1) = Box1::start("") else { return };
    let link = box1.link();
    let first = current(&link).await;
    let up = state(&link);
    assert!(up.dial_ms.is_some() && up.login_ms.is_some() && up.generation == 1, "{up:?}");
    let running = tokio::spawn({
        let first = first.clone();
        async move { run(&first, "sleep 60").await }
    });
    let pid = server(&first).await;
    signal(pid, libc::SIGKILL);
    let took = until(&link, "up again", secs(5), |s| s.generation == 2).await;
    assert!(took < secs(2), "{took:?}");
    assert!(running.await.unwrap().is_err(), "the command is lost, and nobody runs it again");
    assert_eq!(state(&link).drops, 1);
    assert_eq!(run(&current(&link).await, "echo two").await.unwrap(), "two");
}

/// The process of the session stands still for 20 s with a command on it.
/// New work goes on beside it, and the command gives all its output.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stopped_session_process_keeps_its_command_and_new_work_goes_on() {
    let Some(box1) = Box1::start("") else { return };
    let link = box1.link();
    let first = current(&link).await;
    let pid = server(&first).await;
    let command = "for i in 1 2 3 4 5; do echo $i; sleep 4; done; echo end";
    let running = tokio::spawn({
        let first = first.clone();
        async move { run(&first, command).await }
    });
    tokio::time::sleep(secs(1)).await;
    signal(pid, libc::SIGSTOP);
    let stopped = Instant::now();
    until(&link, "silent", secs(8), |s| s.phase == Phase::Silent && s.silent_since.is_some()).await;
    until(&link, "replaced", secs(3), |s| s.generation == 2 && s.silent_since.is_none()).await;
    let second = current(&link).await;
    assert!(!Arc::ptr_eq(&first, &second));
    assert_eq!(run(&second, "echo beside").await.unwrap(), "beside");
    tokio::time::sleep_until(stopped + secs(20)).await;
    assert!(!running.is_finished() && state(&link).connections == 2);
    signal(pid, libc::SIGCONT);
    let out = tokio::time::timeout(secs(20), running).await.expect("the command ends").unwrap().unwrap();
    assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["1", "2", "3", "4", "5", "end"]);
    until(&link, "alone", secs(10), |s| s.connections == 1).await;
    assert_eq!((state(&link).drops, state(&link).phase), (0, Phase::Up));
}

/// An sshd that asks by itself gives a byte each second: our questions go
/// out all the same, and its answers to them keep the connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_asks_by_itself_drops_no_idle_connection() {
    let Some(box1) = Box1::start("ClientAliveInterval 1\nClientAliveCountMax 2") else { return };
    let link = box1.link();
    let first = current(&link).await;
    assert_eq!(state(&link).round_trip_ms, None);
    tokio::time::sleep(secs(20)).await;
    let state = state(&link);
    assert_eq!((state.phase, state.drops, state.generation), (Phase::Up, 0, 1));
    assert!(state.round_trip_ms.is_some_and(|ms| ms < 500), "{:?}", state.round_trip_ms);
    assert!(Arc::ptr_eq(&first, &current(&link).await));
}

/// Neither a far command that reads none of its input nor a reader here that
/// takes none of the output is a silence of the machine.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn work_that_stands_still_is_no_silence() {
    let Some(box1) = Box1::start("") else { return };
    let link = box1.link();
    let conn = current(&link).await;
    let _work = conn.work();
    let blocked = conn.handle().channel_open_session().await.unwrap();
    blocked.exec(true, "sleep 60").await.unwrap();
    let filling = tokio::spawn(async move {
        let _ = blocked.data(&vec![b'x'; 16 << 20][..]).await;
        drop(blocked);
    });
    let unread = conn.handle().channel_open_session().await.unwrap();
    // More than its window: it stands still, and holds its own channel alone.
    unread.exec(true, "head -c 40000000 /dev/zero; sleep 60").await.unwrap();
    for _ in 0..12 {
        tokio::time::sleep(secs(1)).await;
        assert_eq!(state(&link).phase, Phase::Up, "{:?}", state(&link));
    }
    assert!(!filling.is_finished(), "the far command read its input");
    // A command beside both of them runs.
    assert_eq!(run(&conn, "echo beside").await.unwrap(), "beside");
    assert_eq!((state(&link).generation, state(&link).connections), (1, 1));
    filling.abort();
    drop(unread);
}

/// The destination behind a jump: its own connection ends alone, and that is
/// seen too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_end_of_the_last_hop_alone_is_a_loss() {
    let Some(box1) = Box1::start("") else { return };
    let link = link(box1.resolved("user", |args| args.jump = Some(format!("127.0.0.1:{}", box1.port))));
    let pid = server(&current(&link).await).await;
    signal(pid, libc::SIGKILL);
    until(&link, "up again", secs(5), |s| s.generation == 2).await;
    assert_eq!(run(&current(&link).await, "echo two").await.unwrap(), "two");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_refusal_of_the_server_and_of_the_key_has_its_word() {
    let Some(box1) = Box1::start("") else { return };
    let refused = async |resolved: Resolved| -> Refused {
        let link = link(resolved);
        let wait = Some(Instant::now() + secs(3));
        link.current(wait, Arc::new(|_| {})).await.err().unwrap()
    };
    let got = refused(box1.resolved("stranger", |_| {})).await;
    assert_eq!((got.code, got.kind), ("login_refused", Kind::Refused), "{}", got.text);
    box1.knows("other");
    let got = refused(box1.resolved("user", |_| {})).await;
    assert_eq!((got.code, got.kind), ("host_key_changed", Kind::Refused), "{}", got.text);
    std::fs::write(box1.dir.join("known"), "").unwrap();
    let got = refused(box1.resolved("user", |_| {})).await;
    assert_eq!((got.code, got.kind), ("host_key_missing", Kind::Refused), "{}", got.text);
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let got = refused(box1.resolved("user", |args| args.port = Some(closed.to_string()))).await;
    assert_eq!((got.code, got.kind), ("dial_failed", Kind::Retry), "{}", got.text);
    assert!(got.text.contains(&closed.to_string()), "the cause names the port: {}", got.text);
}

/// A door in front of the server `to`: its first connection ends after the
/// client's first `most` bytes, each later one passes. Its port, how many came,
/// and the client's bytes. Bytes and not pieces: a loaded machine joins those.
async fn door(to: u16, most: usize) -> (u16, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (came, sent) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (count, bytes) = (came.clone(), sent.clone());
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let cut = count.fetch_add(1, SeqCst) == 0;
            let bytes = bytes.clone();
            tokio::spawn(async move {
                let mut server = tokio::net::TcpStream::connect(("127.0.0.1", to)).await.unwrap();
                let (mut all, mut up, mut down) = (0, vec![0; 65536], vec![0; 65536]);
                loop {
                    tokio::select! {
                        got = client.read(&mut up) => match got {
                            Ok(n @ 1..) => {
                                bytes.fetch_add(n, SeqCst);
                                let pass = if cut { n.min(most - all) } else { n };
                                all += pass;
                                if server.write_all(&up[..pass]).await.is_err() || cut && all == most {
                                    return;
                                }
                            }
                            _ => return,
                        },
                        got = server.read(&mut down) => match got {
                            Ok(n @ 1..) if client.write_all(&down[..n]).await.is_ok() => {}
                            _ => return,
                        },
                    }
                }
            });
        }
    });
    (port, came, sent)
}

/// A line that ends at any place of the login is a loss, and the next try
/// logs in: never the refusal of a key, which nobody tries again for a minute
/// (T-1375). A server that refuses by its disconnect alone still refuses.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_line_that_ends_during_the_login_is_no_refusal() {
    let Some(box1) = Box1::start("") else { return };
    let key = std::fs::read_to_string(box1.dir.join("host.pub")).unwrap();
    // Once with no cut: the bytes of a whole login, or a few more. Then the
    // last third, with the key in it: before T-1375 five of these cuts were
    // told as refusals.
    let (mut whole, mut twice) = (usize::MAX, 0);
    for part in std::iter::once(0).chain(20..=30) {
        let most = if part == 0 { usize::MAX } else { whole / 31 * part };
        let (port, came, sent) = door(box1.port, most).await;
        std::fs::write(box1.dir.join("known"), format!("[127.0.0.1]:{port} {key}")).unwrap();
        let link = link(box1.resolved("user", |args| args.port = Some(port.to_string())));
        let got = link.current(Some(Instant::now() + secs(10)), Arc::new(|_| {})).await;
        assert!(got.is_ok(), "part {part}: {:?}", got.err().map(|e| (e.code, e.text)));
        whole = if part == 0 { sent.load(SeqCst) } else { whole };
        twice += usize::from(came.load(SeqCst) == 2);
    }
    assert!(twice >= 9, "the door ended only {twice} logins of {whole} bytes");
    // Refused by a disconnect alone, and by a list that names nothing: russh
    // ends its session at once after both.
    for more in ["MaxAuthTries 1", "PubkeyAuthentication no"] {
        let Some(box1) = Box1::start(more) else { return };
        let link = link(box1.resolved("stranger", |_| {}));
        let got = link.current(Some(Instant::now() + secs(5)), Arc::new(|_| {})).await.err().unwrap();
        assert_eq!((got.code, got.kind), ("login_refused", Kind::Refused), "{more}: {}", got.text);
    }
}

/// A server that says its version and then nothing: the dial ends at
/// its limit, and its connection with it; so does one that a change drops.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dial_that_is_given_up_leaves_no_connection() {
    let Some(box1) = Box1::start("") else { return };
    let mute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = mute.local_addr().unwrap().port();
    let mut settings = Settings::new("box1");
    settings.dial_limit = secs(1);
    let slots = places(1);
    let resolved = box1.resolved("user", |args| args.port = Some(port.to_string()));
    let link = Link::start(SshDialer::new(vec![resolved]), settings, slots.clone());
    let closes = async |mute: &tokio::net::TcpListener| {
        let (mut stream, _) = mute.accept().await.unwrap();
        // From here on the key exchange waits, in a task of its own.
        tokio::io::AsyncWriteExt::write_all(&mut stream, b"SSH-2.0-mute\r\n").await.unwrap();
        let mut read = Vec::new();
        // What the client says, then the end.
        let end = tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut read);
        tokio::time::timeout(secs(3), end).await.expect("the connection of a dial that ended stays open").ok();
    };
    closes(&mute).await;
    assert_eq!(state(&link).reason_code, Some("dial_timeout"));
    let (second, ()) = tokio::join!(closes(&mute), async {
        until(&link, "dialing", secs(3), |s| s.phase == Phase::Connecting).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        link.change(SshDialer::new(vec![box1.resolved("user", |_| {})]), false);
    });
    let () = second;
    assert_eq!(run(&current(&link).await, "echo changed").await.unwrap(), "changed");
    assert_eq!(slots.0.available_permits(), 1);
}

/// The network drops each packet for 45 s, a whole machine that is away:
/// nothing is lost, and nothing is dialed in a storm. By hand, where sudo
/// asks for no password: `cargo test ... -- --ignored packets`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs sudo and iptables"]
async fn packets_dropped_for_45_s_lose_no_command() {
    struct Drops(String);
    impl Drops {
        fn all(&self, act: &str) {
            for side in ["--dport", "--sport"] {
                let rule = [act, "INPUT", "-i", "lo", "-p", "tcp", side, &self.0, "-j", "DROP"];
                assert!(Command::new("sudo").args(["-n", "iptables", "-w"]).args(rule).status().unwrap().success());
            }
        }
    }
    impl Drop for Drops {
        fn drop(&mut self) {
            self.all("-D");
        }
    }
    let Some(box1) = Box1::start("") else { return };
    let link = box1.link();
    let first = current(&link).await;
    let running = tokio::spawn({
        let first = first.clone();
        async move { run(&first, "for i in 1 2 3 4 5 6; do echo $i; sleep 10; done; echo end").await }
    });
    tokio::time::sleep(secs(2)).await;
    let drops = Drops(box1.port.to_string());
    drops.all("-I");
    until(&link, "silent", secs(8), |s| s.phase == Phase::Silent).await;
    tokio::time::sleep(secs(40)).await;
    let mid = state(&link);
    assert_eq!((mid.phase, mid.connections, mid.drops), (Phase::Silent, 1, 0), "{mid:?}");
    assert!(mid.failed_tries < 12, "{mid:?}");
    drop(drops);
    let back = until(&link, "up", secs(40), |s| s.phase == Phase::Up).await;
    let out = tokio::time::timeout(secs(60), running).await.expect("the command ends").unwrap().unwrap();
    assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["1", "2", "3", "4", "5", "6", "end"]);
    assert_eq!(state(&link).drops, 0);
    assert_eq!(run(&current(&link).await, "echo after").await.unwrap(), "after");
    eprintln!("up {back:?} after the packets came again, {} tries failed", mid.failed_tries);
}

/// Each connection says the words of its own end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_connections_to_one_destination_keep_their_words_apart() {
    let Some(box1) = Box1::start("") else { return };
    let dialer = SshDialer::new(vec![box1.resolved("user", |_| {})]);
    let (one, two) = (dialer.dial(0, None).await.unwrap(), dialer.dial(0, None).await.unwrap());
    let table = async |conn: &SshConn| conn.scope().run(async { podssh_ssh::remote::destination() }).await.unwrap();
    assert!(!Arc::ptr_eq(&table(&one).await, &table(&two).await), "each has its own forwards");
    let (one, two) = (Arc::new(one), Arc::new(two));
    signal(server(&one).await, libc::SIGKILL);
    let why = tokio::time::timeout(secs(3), one.closed()).await.expect("the loss is seen");
    assert!(!why.is_empty() && why != "the connection was closed", "{why}");
    assert_eq!(run(&two, "echo alive").await.unwrap(), "alive");
    assert!(two.probe().await.is_ok() && one.probe().await.is_err());
    two.end();
    let why = tokio::time::timeout(secs(3), two.closed()).await.expect("it ends when told");
    assert!(!why.contains("reset"), "{why}");
    assert_eq!(two.work.load(SeqCst), 0);
}
