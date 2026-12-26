//! A session channel that opens with the login (`Options::session_follows`,
//! podssh's patch of russh's client), against a stock sshd: the open goes
//! behind the signed request of the key that the host took last, so the
//! client waits for the server once less before its command. Where the host
//! no longer takes that key, sshd answers the open with UNIMPLEMENTED, and
//! the login goes on with the next key on the same connection.
//!
//! What is counted is the client's bursts: the times that it wrote after
//! something of the server's came. Each is a round trip, however slow the
//! host that runs the test.

#![cfg(unix)]

#[allow(dead_code)]
mod warm_kit;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use podssh_ssh::accepted::{self, KeptFile};
use podssh_ssh::russh::ChannelMsg;
use podssh_ssh::{Agent, Hop, Log, LogLevel, Options, StrictHostKeyChecking};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use warm_kit::{key, line_of, write_key, Sshd};

/// Each way of the link: longer than the pauses inside one burst.
const LATE: Duration = Duration::from_millis(60);
const LIMIT: Duration = Duration::from_secs(60);

#[derive(Clone, Default)]
struct Memory(Arc<Mutex<Option<String>>>);

impl KeptFile for Memory {
    fn load(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    fn store(&self, text: &[u8]) {
        *self.0.lock().unwrap() = Some(String::from_utf8_lossy(text).into_owned());
    }
}

/// `tcp` over a link of [`LATE`] each way, and the client's bursts on it.
fn counted(tcp: tokio::net::TcpStream) -> (tokio::io::DuplexStream, Arc<AtomicUsize>) {
    let (near, far) = tokio::io::duplex(1 << 20);
    let (mut from_client, mut to_client) = tokio::io::split(far);
    let (mut from_server, mut to_server) = tcp.into_split();
    let bursts = Arc::new(AtomicUsize::new(0));
    // The server spoke since the client's last burst; true at the start.
    let heard = Arc::new(AtomicBool::new(true));
    let (count, spoke) = (bursts.clone(), heard.clone());
    tokio::spawn(async move {
        let mut buf = vec![0; 1 << 16];
        while let Ok(n @ 1..) = from_client.read(&mut buf).await {
            if spoke.swap(false, SeqCst) {
                count.fetch_add(1, SeqCst);
            }
            tokio::time::sleep(LATE).await;
            if to_server.write_all(&buf[..n]).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        let mut buf = vec![0; 1 << 16];
        while let Ok(n @ 1..) = from_server.read(&mut buf).await {
            tokio::time::sleep(LATE).await;
            heard.store(true, SeqCst);
            if to_client.write_all(&buf[..n]).await.is_err() {
                break;
            }
        }
    });
    (near, bursts)
}

/// A login with the key files `ids` and `echo here`: the client's bursts up
/// to the command's end, and the lines of sshd's log that it added.
async fn run(sshd: &Sshd, ids: &[&str], session_follows: bool) -> (usize, String) {
    let log_file = sshd.dir.0.join("log");
    let before = std::fs::read_to_string(&log_file).unwrap().len();
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", sshd.port)).await.expect("sshd is there");
    tcp.set_nodelay(true).expect("no delay");
    let (stream, bursts) = counted(tcp);
    let hop = Hop { user: Some(sshd.user.clone()), host: "early.test".into(), port: sshd.port, tls: false };
    let mut opts = Options::new(hop, sshd.user.clone());
    opts.connect_timeout = Duration::from_secs(20);
    opts.strict_host_key_checking = StrictHostKeyChecking::No;
    opts.user_known_hosts = vec![sshd.dir.0.join("known_hosts")];
    opts.identity_files = ids.iter().map(|id| sshd.dir.0.join(id)).collect();
    opts.agent = Agent::Off;
    opts.batch_mode = true;
    opts.session_follows = session_follows;
    let log = Arc::new(Log::to_file(LogLevel::Info, &sshd.dir.0.join("client.log")).expect("a log"));
    let work = async {
        let handles = podssh_ssh::run::connect_hops(stream, &opts, &log).await.expect("logged in");
        let handle = handles.last().expect("the destination");
        let mut channel = handle.channel_open_session().await.expect("a session");
        channel.exec(true, "echo here").await.expect("sent");
        let mut out = Vec::new();
        while let Some(message) = channel.wait().await {
            if let ChannelMsg::Data { data } = message {
                out.extend_from_slice(&data);
            }
            if out == b"here\n" {
                break;
            }
        }
        assert_eq!(out, b"here\n");
        let bursts = bursts.load(SeqCst);
        // A second session is opened as always.
        drop(handle.channel_open_session().await.expect("a second session"));
        bursts
    };
    let bursts = tokio::time::timeout(LIMIT, work).await.expect("within 60 s");
    (bursts, std::fs::read_to_string(&log_file).unwrap().split_off(before))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_opens_with_the_login_a_round_trip_sooner() {
    let Some(sshd) = Sshd::start("early", "") else { return };
    accepted::keep_in(Box::new(Memory::default()));
    let id = ["id"];
    // The first login learns the key that this host takes.
    let (first, _) = run(&sshd, &id, true).await;
    let (usual, _) = run(&sshd, &id, false).await;
    let (early, said) = run(&sshd, &id, true).await;
    eprintln!("the client's bursts: {first} at the first login, {usual} as always, {early} with the open early");
    assert_eq!(early, usual - 1, "one wait less");
    assert!(!said.contains("dispatch_protocol_error"), "the server took the open after the login: {said}");

    // The host takes another key now: the early open is refused with the
    // login, and the login goes on.
    let other = key();
    write_key(&sshd.dir.0.join("other"), &other);
    std::fs::write(sshd.dir.0.join("authorized"), line_of(other.public_key())).unwrap();
    let ids = ["id", "other"];
    let (_, said) = run(&sshd, &ids, true).await;
    assert!(said.contains("dispatch_protocol_error: type 90"), "sshd met the open before a login: {said}");
    // And the next login signs the new key at once, its open with it.
    assert_eq!(run(&sshd, &ids, true).await.0, early);
}
