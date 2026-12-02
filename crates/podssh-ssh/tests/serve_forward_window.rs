//! The window of a forward of `podssh serve` (T-1102), with russh's client
//! over a pipe in memory. A forward to a target that reads nothing holds
//! its own channel alone: a second forward beside it, on the same
//! connection, carries its bytes both ways, the resident memory grows by
//! less than the bound and the window's growth, and once the target reads,
//! each byte of 32 MiB comes in its order. Over a path of 200 ms, a forward
//! to a target that keeps up grows its window, and gives the growth back at
//! its end. A channel of `-R` opens its window as its reader takes the
//! bytes: 4 MiB from the client's service reach the reader whole (before,
//! nothing opened it, and the bytes stopped at 512 KiB).
//!
//! Each test takes one lock, so that no other test's memory or growth is
//! counted: the budget of the growth is the process's.

#![cfg(unix)]

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use podssh_ssh::keygen::{self, KeyKind};
use podssh_ssh::russh::keys::{PrivateKey, PrivateKeyWithHashAlg};
use podssh_ssh::russh::{self, client, Channel};
use podssh_ssh::server::remote_forward::{Asked, Opener, Publish, Published, Publisher, Publishing, Stop};
use podssh_ssh::server::window::GROWTH;
use podssh_ssh::server::{self, Authorized, Settings};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::Instant;

/// A bound on each wait.
const LIMIT: Duration = Duration::from_secs(60);
/// The growth of the resident memory allowed while the target reads
/// nothing, past the window's own growth.
const BOUND_KIB: u64 = 8 * 1024;
/// The bytes sent at a target that reads nothing: more than each queue of
/// both ends.
const DEAF_BYTES: usize = 32 << 20;

fn key() -> PrivateKey {
    keygen::generate(KeyKind::Ed25519, "test").unwrap()
}

/// One test at a time in this process.
fn one_at_a_time() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// This process's resident memory in KiB, where `/proc` tells it.
fn resident_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// `n` bytes of a pattern with no short period.
fn pattern(n: usize) -> Vec<u8> {
    (0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect()
}

/// The client: it trusts the host key, and keeps each channel of `-R`.
#[derive(Clone, Default)]
struct Client {
    forwarded: Arc<Mutex<Vec<Channel<client::Msg>>>>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, _key: &russh::keys::PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        Ok(true)
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<client::Msg>,
        _connected_address: &str,
        _connected_port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        self.forwarded.lock().unwrap().push(channel);
        reply.accept().await;
        Ok(())
    }
}

/// One way of a link: each byte arrives `delay` after it left, in order,
/// with no limit of rate. What waits is bounded by SSH's own windows.
async fn one_way(mut from: impl AsyncRead + Unpin, mut to: impl AsyncWrite + Unpin, delay: Duration) {
    let (queue, mut queued) = tokio::sync::mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
    let take = async move {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = match from.read(&mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(n) => n,
            };
            if queue.send((Instant::now() + delay, buf[..n].to_vec())).is_err() {
                return;
            }
        }
    };
    let give = async move {
        while let Some((at, bytes)) = queued.recv().await {
            tokio::time::sleep_until(at).await;
            if to.write_all(&bytes).await.is_err() {
                return;
            }
        }
    };
    tokio::join!(take, give);
}

/// A logged-in connection to a new server with `settings`, through a link
/// of `delay` each way where one is given.
async fn connect(settings: Settings, delay: Option<Duration>, seen: Client) -> client::Handle<Client> {
    let (near, far) = match delay {
        // Room for a batch of each end: two russh loops on a small pipe
        // stop each other (T-772).
        None => tokio::io::duplex(1 << 22),
        Some(delay) => {
            let (near, near_link) = tokio::io::duplex(1 << 16);
            let (far_link, far) = tokio::io::duplex(1 << 16);
            let (near_read, near_write) = tokio::io::split(near_link);
            let (far_read, far_write) = tokio::io::split(far_link);
            tokio::spawn(one_way(near_read, far_write, delay));
            tokio::spawn(one_way(far_read, near_write, delay));
            (near, far)
        }
    };
    let login = key();
    let mut authorized = Authorized::new();
    authorized.add(login.public_key().key_data().clone());
    tokio::spawn(server::serve_with(far, key(), Arc::new(authorized), Arc::new(settings)));
    let mut handle = client::connect_stream(Arc::new(client::Config::default()), near, seen).await.unwrap();
    let login = PrivateKeyWithHashAlg::new(Arc::new(login), None);
    assert!(handle.authenticate_publickey("anyone", login).await.unwrap().success());
    handle
}

/// A target that echoes one connection's bytes until its EOF.
async fn echo_once() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut tcp, _) = listener.accept().await.unwrap();
        let (mut read, mut write) = tcp.split();
        let _ = tokio::io::copy(&mut read, &mut write).await;
        let _ = write.shutdown().await;
    });
    port
}

/// A target that takes one connection, reads nothing until `go`, then reads
/// it to its end: the bytes that it read.
async fn deaf_until(go: tokio::sync::oneshot::Receiver<()>) -> (u16, tokio::task::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let (mut tcp, _) = listener.accept().await.unwrap();
        let _ = go.await;
        let mut got = Vec::new();
        let _ = tcp.read_to_end(&mut got).await;
        got
    });
    (port, task)
}

/// The growth of the window comes back to the budget once the forwards
/// ended: each channel's growth is given back at its end.
async fn the_growth_is_given_back() {
    let deadline = Instant::now() + Duration::from_secs(10);
    while GROWTH.used() > 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(GROWTH.used(), 0, "the growth of each ended forward is given back");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_target_that_reads_nothing_holds_its_forward_alone_and_bounds_the_memory() {
    let _one = one_at_a_time().lock().await;
    let handle = connect(Settings::default(), None, Client::default()).await;
    let sent = Arc::new(pattern(DEAF_BYTES));
    // The forward beside's bytes, made before the memory is measured.
    let small = Arc::new(pattern(1 << 20));
    let (go, ready) = tokio::sync::oneshot::channel();
    let (port, target) = deaf_until(ready).await;
    let deaf = handle.channel_open_direct_tcpip("127.0.0.1", port.into(), "127.0.0.1", 1).await.expect("opens");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let Some(before) = resident_kib() else {
        eprintln!("did not measure: no /proc/self/status here");
        return;
    };
    let sending = {
        let sent = sent.clone();
        tokio::spawn(async move {
            deaf.data(&sent[..]).await.expect("each byte sent");
            deaf.eof().await.expect("the EOF");
            deaf
        })
    };
    tokio::time::sleep(Duration::from_secs(2)).await;
    // A forward beside it carries its bytes both ways: the connection does
    // not wait on the deaf one.
    let echo = echo_once().await;
    let beside = tokio::time::timeout(Duration::from_secs(15), async {
        let channel = handle.channel_open_direct_tcpip("127.0.0.1", echo.into(), "127.0.0.1", 2).await.unwrap();
        let (mut from, mut to) = tokio::io::split(channel.into_stream());
        let writing = {
            let small = small.clone();
            tokio::spawn(async move {
                to.write_all(&small).await.unwrap();
                to.shutdown().await.unwrap();
            })
        };
        // Compared as it comes, so that the test holds no second copy.
        let (mut buf, mut at, mut same) = (vec![0u8; 32 * 1024], 0, true);
        loop {
            let n = from.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            same &= small.get(at..at + n) == Some(&buf[..n]);
            at += n;
        }
        writing.await.unwrap();
        same && at == small.len()
    })
    .await;
    assert!(beside.expect("a forward beside a deaf target runs to its end"), "its bytes came back whole");
    let mut most = before;
    for _ in 0..15 {
        most = most.max(resident_kib().unwrap_or(most));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let grew = most.saturating_sub(before);
    let window = GROWTH.used() / 1024;
    assert!(grew < BOUND_KIB + window, "the memory grew by {grew} KiB at a target that reads nothing");
    assert!(!sending.is_finished(), "the client waits on the deaf forward's window alone");
    // The target reads now: each byte, in its order, and the client's EOF.
    let _ = go.send(());
    let got = tokio::time::timeout(LIMIT, target).await.expect("the target's end in time").unwrap();
    assert_eq!(got.len(), sent.len(), "the target got each byte");
    assert!(got == *sent, "the bytes came changed or out of order");
    let deaf = tokio::time::timeout(LIMIT, sending).await.expect("the send ends").unwrap();
    drop(deaf);
    drop(handle);
    the_growth_is_given_back().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn over_a_long_path_a_forward_grows_its_window_and_gives_it_back() {
    let _one = one_at_a_time().lock().await;
    assert_eq!(GROWTH.used(), 0, "no growth taken before the test");
    // 100 ms each way: a round trip of 200 ms, at which 512 KiB moves
    // 2.5 MiB/s.
    let handle = connect(Settings::default(), Some(Duration::from_millis(100)), Client::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let target = tokio::spawn(async move {
        let (mut tcp, _) = listener.accept().await.unwrap();
        let mut got = Vec::new();
        let _ = tcp.read_to_end(&mut got).await;
        got
    });
    let channel = handle.channel_open_direct_tcpip("127.0.0.1", port.into(), "127.0.0.1", 1).await.expect("opens");
    let sent = Arc::new(pattern(16 << 20));
    let started = Instant::now();
    let sending = {
        let sent = sent.clone();
        tokio::spawn(async move {
            channel.data(&sent[..]).await.expect("each byte sent");
            channel.eof().await.expect("the EOF");
            channel
        })
    };
    let watching = tokio::spawn(async move {
        let mut most = 0;
        loop {
            most = most.max(GROWTH.used());
            if most > 0 {
                return most;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    let got = tokio::time::timeout(LIMIT, target).await.expect("the target's end in time").unwrap();
    let took = started.elapsed();
    assert_eq!(got.len(), sent.len(), "the target got each byte");
    assert!(got == *sent, "the bytes came changed or out of order");
    let grew = tokio::time::timeout(Duration::from_secs(1), watching).await;
    let grew = grew.expect("the window grew while the target kept up").unwrap();
    eprintln!("16 MiB over a round trip of 200 ms in {took:?}; the growth reached {grew} bytes");
    let channel = tokio::time::timeout(LIMIT, sending).await.expect("the send ends").unwrap();
    let _ = channel.close().await;
    drop(channel);
    drop(handle);
    the_growth_is_given_back().await;
}

/// A publisher of the tests: it keeps each forward's opener.
#[derive(Clone, Default)]
struct StandIn {
    openers: Arc<Mutex<Vec<Opener>>>,
}

impl Publish for StandIn {
    fn publish(&self, asked: Asked, opener: Opener) -> Publishing {
        let port = if asked.port == 0 { 40_022 } else { asked.port };
        self.openers.lock().unwrap().push(opener);
        Box::pin(async move { Ok(Published { name: format!("p-{port}"), port, reach: None, stop: Stop::nothing() }) })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_channel_of_r_opens_its_window_as_its_reader_takes_the_bytes() {
    let _one = one_at_a_time().lock().await;
    let stand_in = StandIn::default();
    let settings = Settings { remote: Some(Publisher(Arc::new(stand_in.clone()))), ..Settings::default() };
    let seen = Client::default();
    let handle = connect(settings, None, seen.clone()).await;
    tokio::time::timeout(LIMIT, handle.tcpip_forward("127.0.0.1", 0)).await.expect("in time").expect("granted");
    let opener = stand_in.openers.lock().unwrap().pop().expect("published");
    let opened = tokio::time::timeout(LIMIT, opener.open("192.0.2.7", 50_000)).await.expect("in time");
    let mut far = opened.expect("opened");
    let service = tokio::time::timeout(LIMIT, async {
        loop {
            if let Some(channel) = seen.forwarded.lock().unwrap().pop() {
                return channel;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the client's channel");
    // The client's service sends 4 MiB, eight start windows, then its EOF.
    let sent = Arc::new(pattern(4 << 20));
    let sending = {
        let sent = sent.clone();
        tokio::spawn(async move {
            service.data(&sent[..]).await.expect("each byte sent");
            service.eof().await.expect("the EOF");
            service
        })
    };
    // A reader that waits first: the bytes wait for it, and then come.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut got = Vec::new();
    tokio::time::timeout(LIMIT, far.read_to_end(&mut got)).await.expect("each byte in time").unwrap();
    assert_eq!(got.len(), sent.len(), "the reader got each byte");
    assert!(got == *sent, "the bytes came changed or out of order");
    // The other way still goes.
    far.write_all(b"from the operator").await.unwrap();
    let mut service = tokio::time::timeout(LIMIT, sending).await.expect("the send ends").unwrap();
    let mut heard = Vec::new();
    tokio::time::timeout(LIMIT, async {
        while heard.len() < 17 {
            match service.wait().await {
                Some(russh::ChannelMsg::Data { data }) => heard.extend_from_slice(&data),
                Some(_) => {}
                None => break,
            }
        }
    })
    .await
    .expect("the operator's bytes in time");
    assert_eq!(heard, b"from the operator");
    drop(far);
    drop(handle);
    the_growth_is_given_back().await;
}
