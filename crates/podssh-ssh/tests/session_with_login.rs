//! A session channel that opens with the login (`Options::session_follows`,
//! podssh's patch of russh's client), against a stock sshd: the open goes
//! behind the signed request of the key that the host took last, so the
//! client waits for the server once less before its command. Where the host
//! no longer takes that key, sshd answers the open with UNIMPLEMENTED, and
//! the login goes on with the next key on the same connection.
//!
//! The waits are counted against russh's own server in this process, on a link
//! whose server's bytes come late, by tokio's paused clock: it moves only
//! where each side waits, however slow the host that runs the test.

#![cfg(unix)]

mod late_link;
mod warm_kit;

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use late_link::link_late;
use podssh_ssh::accepted::{self, KeptFile};
use podssh_ssh::russh::keys::{Algorithm, PrivateKey, PublicKey};
use podssh_ssh::russh::server::{self, Auth, ChannelOpenHandle, Msg};
use podssh_ssh::russh::{self, Channel, ChannelMsg};
use podssh_ssh::{Agent, Hop, Log, LogLevel, Options, StrictHostKeyChecking};
use warm_kit::{key, line_of, write_key, Scratch, Sshd};

/// The server's bytes come this late.
const FAR: Duration = Duration::from_millis(400);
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

/// The record of the keys that hosts took, one for this process.
fn record() {
    static KEPT: OnceLock<bool> = OnceLock::new();
    KEPT.get_or_init(|| accepted::keep_in(Box::new(Memory::default())));
}

/// The options of a login to `host` with the key files `ids` of `dir`.
fn options(user: &str, host: &str, port: u16, dir: &Scratch, ids: &[&str], session_follows: bool) -> Options {
    let hop = Hop { user: Some(user.into()), host: host.into(), port, tls: false };
    let mut opts = Options::new(hop, user.into());
    opts.connect_timeout = Duration::from_secs(20);
    opts.strict_host_key_checking = StrictHostKeyChecking::No;
    opts.user_known_hosts = vec![dir.0.join("known_hosts")];
    opts.identity_files = ids.iter().map(|id| dir.0.join(id)).collect();
    opts.identities_only = true;
    opts.agent = Agent::Off;
    opts.batch_mode = true;
    opts.log_level = LogLevel::Quiet;
    opts.session_follows = session_follows;
    opts
}

/// Takes one key, and each session channel.
struct Takes(PublicKey);

impl server::Handler for Takes {
    type Error = russh::Error;

    async fn auth_publickey(&mut self, _user: &str, key: server::VerifiedPublicKey<'_>) -> Result<Auth, Self::Error> {
        Ok(if key.public_key.key_data() == self.0.key_data() { Auth::Accept } else { Auth::reject() })
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }
}

/// The server's answers that a login and the open of a session wait for.
async fn waits(host: &PrivateKey, takes: &PublicKey, opts: &Options) -> u32 {
    let (client_end, server_end) = link_late(FAR);
    let mut config = server::Config { keys: vec![host.clone()], ..server::Config::default() };
    config.auth_rejection_time = Duration::ZERO;
    config.auth_rejection_time_initial = Some(Duration::ZERO);
    let handler = Takes(takes.clone());
    tokio::spawn(async move {
        if let Ok(session) = server::run_stream(Arc::new(config), server_end, handler).await {
            let _ = session.await;
        }
    });
    let start = tokio::time::Instant::now();
    let log = Arc::new(Log::new(LogLevel::Quiet));
    let handles = podssh_ssh::run::connect_hops(client_end, opts, &log).await.expect("logged in");
    let handle = handles.last().expect("the destination");
    let _first = handle.channel_open_session().await.expect("a session");
    let waits = start.elapsed().as_secs_f64() / FAR.as_secs_f64();
    let _second = handle.channel_open_session().await.expect("a second session, opened as always");
    podssh_ssh::run::disconnect_all(&handles).await;
    assert!((waits - waits.round()).abs() < 0.05, "a part of a wait: {waits}");
    waits.round() as u32
}

#[tokio::test(start_paused = true)]
async fn a_session_opens_with_the_login_a_wait_sooner() {
    record();
    let dir = Scratch::new("early-counted");
    let host = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("a host key");
    let (one, two) = (key(), key());
    write_key(&dir.0.join("one"), &one);
    write_key(&dir.0.join("two"), &two);
    let opts = |follows| options("podtest", "early.test", 22, &dir, &["one", "two"], follows);
    // The first login learns the key: `none`, the key's query, the key.
    assert_eq!(waits(&host, one.public_key(), &opts(true)).await, 6);
    assert_eq!(waits(&host, one.public_key(), &opts(false)).await, 4, "the login, then the open");
    assert_eq!(waits(&host, one.public_key(), &opts(true)).await, 3, "the open with the login");
    // A host that takes another key now: the login goes on.
    assert!(waits(&host, two.public_key(), &opts(true)).await > 4);
    assert_eq!(waits(&host, two.public_key(), &opts(true)).await, 3);
}

/// A login to `sshd` with the key files `ids`, and `echo here`: the lines
/// that it added to sshd's log.
async fn run(sshd: &Sshd, ids: &[&str]) -> String {
    let log_file = sshd.dir.0.join("log");
    let before = std::fs::read_to_string(&log_file).unwrap().len();
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", sshd.port)).await.expect("sshd is there");
    let opts = options(&sshd.user, "early.test", sshd.port, &sshd.dir, ids, true);
    let log = Arc::new(Log::new(LogLevel::Quiet));
    let work = async {
        let handles = podssh_ssh::run::connect_hops(tcp, &opts, &log).await.expect("logged in");
        let handle = handles.last().expect("the destination");
        let mut channel = handle.channel_open_session().await.expect("a session");
        channel.exec(true, "echo here").await.expect("sent");
        let mut out = Vec::new();
        while let Some(message) = channel.wait().await {
            if let ChannelMsg::Data { data } = message {
                out.extend_from_slice(&data);
            }
        }
        assert_eq!(out, b"here\n");
        podssh_ssh::run::disconnect_all(&handles).await;
    };
    tokio::time::timeout(LIMIT, work).await.expect("within 60 s");
    std::fs::read_to_string(&log_file).unwrap().split_off(before)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sshd_takes_the_open_with_the_login_and_a_refused_login_goes_on() {
    let Some(sshd) = Sshd::start("early", "") else { return };
    record();
    let early = "dispatch_protocol_error: type 90";
    for _ in 0..2 {
        let said = run(&sshd, &["id"]).await;
        assert!(!said.contains(early), "sshd took the open after the login: {said}");
    }
    // The host takes another key now: sshd meets the open before a login,
    // and the login goes on with the next key.
    let other = key();
    write_key(&sshd.dir.0.join("other"), &other);
    std::fs::write(sshd.dir.0.join("authorized"), line_of(other.public_key())).unwrap();
    let said = run(&sshd, &["id", "other"]).await;
    assert!(said.contains(early), "the open went with the login: {said}");
    let said = run(&sshd, &["id", "other"]).await;
    assert!(!said.contains(early), "{said}");
}
