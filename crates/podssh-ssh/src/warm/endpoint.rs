//! The SSH server on a local stream (#459). The stream admits this user
//! alone, so the login asks for no key: the method `none` passes, and the
//! host key is a local one that the caller keeps. Each channel goes to an
//! [`Upstream`]; `session.rs` has the sessions.
//!
//! A `tcpip-forward` waits for the far side's answer inside the client's
//! loop, as russh answers it with the handler's return alone. So a command
//! that the client asks after its `-R` starts after that answer, as at a
//! real sshd, and `ExitOnForwardFailure` holds. A forward is this handler's:
//! a client that left takes its forwards with it, also one that is granted
//! after it left, as the handler drops then.
//!
//! The algorithms are the ones that cost least on one machine. The key
//! exchange is the client's first of the list, so stock OpenSSH before 9.9
//! takes X25519, and a later one its hybrid, which costs a part of a
//! millisecond more and spares its user the warning of a login without it.
//! The cipher too is the client's first: the block of `host_block.rs` asks
//! for AES-GCM, and a client with no such block gets what it prefers.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use russh::keys::{Algorithm, PrivateKey};
use russh::server::{Auth, ChannelOpenHandle, Config, Handle, Msg, Session};
use russh::{cipher, compression, kex, mac, Channel, ChannelId, ChannelOpenFailure, MethodSet, Preferred, Pty, SshId};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;

use super::upstream::{Arrival, Lease, Listening, Refused, Sink, Upstream};
use crate::server::bounded;
use crate::server::gateway::pump;

/// What the caller knows of the connection.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The machine's name, for the lines.
    pub name: String,
    /// How often a session is told that its connection answers nothing.
    pub say_every: Duration,
    /// The longest that a forward may take to open, or a listener to start.
    pub forward_limit: Duration,
    /// The longest that a command of this client waits for its session; none:
    /// as long as it takes.
    pub session_limit: Option<Duration>,
}

impl Settings {
    pub fn new(name: &str) -> Settings {
        let (say_every, forward_limit) = (Duration::from_secs(5), Duration::from_secs(60));
        Settings { name: name.into(), say_every, forward_limit, session_limit: None }
    }
}

/// The most sessions of one client that are open at once: a bound for a
/// client that went wrong.
const MOST_SESSIONS: usize = 1024;

/// What the endpoint offers; the order is the client's.
const OFFERED: Preferred = Preferred {
    kex: Cow::Borrowed(&[
        kex::MLKEM768X25519_SHA256,
        kex::CURVE25519,
        kex::CURVE25519_PRE_RFC_8731,
        kex::ECDH_SHA2_NISTP256,
        kex::DH_G16_SHA512,
        kex::DH_G14_SHA256,
        kex::EXTENSION_OPENSSH_STRICT_KEX_AS_SERVER,
    ]),
    key: Cow::Borrowed(&[Algorithm::Ed25519]),
    host_key_certificates: Cow::Borrowed(&[]),
    cipher: Cow::Borrowed(&[
        cipher::AES_128_GCM,
        cipher::AES_256_GCM,
        cipher::CHACHA20_POLY1305,
        cipher::AES_128_CTR,
        cipher::AES_192_CTR,
        cipher::AES_256_CTR,
    ]),
    mac: Cow::Borrowed(&[mac::HMAC_SHA256_ETM, mac::HMAC_SHA512_ETM, mac::HMAC_SHA256, mac::HMAC_SHA512]),
    compression: Cow::Borrowed(&[compression::NONE]),
};

fn config(host_key: &PrivateKey) -> Config {
    Config {
        server_id: SshId::Standard(Cow::Borrowed(concat!("SSH-2.0-podssh_mux_", env!("CARGO_PKG_VERSION_MAJOR")))),
        methods: MethodSet::empty(),
        auth_rejection_time: Duration::ZERO,
        keys: vec![host_key.clone()],
        preferred: OFFERED,
        window_size: crate::server::window::START,
        // The stream's end tells that the client left.
        inactivity_timeout: None,
        keepalive_interval: None,
        ..Config::default()
    }
}

/// Serve one client on `stream` until it leaves, each channel through
/// `upstream`. `host_key` is an Ed25519 key. Dropping the future ends the
/// client's connection.
pub async fn serve<S>(
    stream: S,
    upstream: Arc<dyn Upstream>,
    host_key: &PrivateKey,
    settings: Settings,
) -> Result<(), russh::Error>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let endpoint = Endpoint {
        upstream,
        settings: Arc::new(settings),
        sessions: HashSet::new(),
        running: Arc::default(),
        started: HashSet::new(),
        ports: HashMap::new(),
        paths: HashMap::new(),
        here: watch::channel(()).0,
    };
    let running = russh::server::run_stream(Arc::new(config(host_key)), stream, endpoint).await?;
    let _end = EndOnDrop(running.handle());
    running.await
}

/// Ends the connection of a client where nobody serves it any more.
struct EndOnDrop(Handle);

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        let handle = self.0.clone();
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        runtime.spawn(async move {
            let why = "podssh mux: this connection is closed".to_string();
            let bye = handle.disconnect(russh::Disconnect::ByApplication, why, String::new());
            let _ = tokio::time::timeout(Duration::from_secs(5), bye).await;
        });
    }
}

/// The handler of one client.
struct Endpoint {
    upstream: Arc<dyn Upstream>,
    settings: Arc<Settings>,
    /// The session channels that the client did not close.
    sessions: HashSet<ChannelId>,
    /// One share for each session that runs, and this one.
    running: Arc<()>,
    /// Those that asked for their command: a channel runs one.
    started: HashSet<ChannelId>,
    /// The client's `-R`, by what it asked; each ends when it drops.
    ports: HashMap<(String, u32), Listening>,
    paths: HashMap<String, Listening>,
    /// Drops with the handler: an open that waits gives up then.
    here: watch::Sender<()>,
}

/// Why the client's channel does not open, in the far side's words.
fn unopened(refused: Refused) -> ChannelOpenFailure {
    let code = refused.open.as_ref().unwrap_or(&ChannelOpenFailure::ConnectFailed).code();
    ChannelOpenFailure::Other { code, reason: bounded(&refused.text) }
}

/// Where a client's forward goes on the far side, and where it came from.
enum To {
    Port((String, u32), (String, u32)),
    Path(String),
}

/// What a listener's connection is opened as at the client.
#[derive(Clone)]
enum Back {
    /// The address that the client named: it finds its forward by it.
    Port(String),
    Path(String),
}

impl Endpoint {
    /// Open the channel of a forward at the far side, then carry it. The
    /// client's loop goes on meanwhile.
    fn forward(&self, channel: Channel<Msg>, reply: ChannelOpenHandle, handle: Handle, to: To) {
        let (upstream, limit, mut here) = (self.upstream.clone(), self.settings.forward_limit, self.here.subscribe());
        let name = self.settings.name.clone();
        tokio::spawn(async move {
            let open = match to {
                To::Port(to, from) => upstream.direct(to, from),
                To::Path(path) => upstream.direct_path(path),
            };
            let opened = tokio::select! {
                opened = tokio::time::timeout(limit, open) => opened,
                _ = here.changed() => return,
            };
            match opened.map(|lease| lease.and_then(Lease::take)) {
                Ok(Ok((up, place))) => {
                    reply.accept().await;
                    pump::forward(channel, up, handle, Arc::default()).await;
                    drop(place);
                }
                Ok(Err(refused)) => reply.reject(unopened(refused)).await,
                Err(_) => {
                    let reason = format!("{name} did not answer within {} s", limit.as_secs());
                    let code = ChannelOpenFailure::ConnectFailed.code();
                    reply.reject(ChannelOpenFailure::Other { code, reason }).await;
                }
            }
        });
    }

    /// Where each connection of a listener of this client goes: a channel
    /// that is opened at the client, then carried.
    fn sink(&self, handle: Handle, back: Back) -> Sink {
        let limit = self.settings.forward_limit;
        Arc::new(move |arrival: Arrival| {
            let (handle, back) = (handle.clone(), back.clone());
            tokio::spawn(async move {
                let Arrival { channel: up, reply, port, from, work } = arrival;
                let open = async {
                    match back {
                        Back::Port(address) => handle.channel_open_forwarded_tcpip(address, port, from.0, from.1).await,
                        Back::Path(path) => handle.channel_open_forwarded_streamlocal(path).await,
                    }
                };
                match tokio::time::timeout(limit, open).await {
                    Ok(Ok(down)) => {
                        reply.accept().await;
                        pump::forward(down, up, handle, Arc::default()).await;
                    }
                    _ => reply.reject(ChannelOpenFailure::ConnectFailed).await,
                }
                drop(work);
            });
        })
    }

    /// The far side's answer to a listener, within the limit; else the
    /// client's `-v` tells why there is none.
    async fn listen(
        &self,
        ask: impl std::future::Future<Output = Result<Listening, Refused>>,
        session: &mut Session,
    ) -> Option<Listening> {
        let limit = self.settings.forward_limit;
        let why = match tokio::time::timeout(limit, ask).await {
            Ok(Ok(listening)) => return Some(listening),
            Ok(Err(refused)) => refused.text,
            Err(_) => format!("{} did not answer within {} s", self.settings.name, limit.as_secs()),
        };
        let _ = session.debug(true, &format!("podssh: -R refused: {why}"), "");
        None
    }

    /// A request before the command: taken, and sent on with the command.
    fn before(&self, channel: ChannelId, session: &mut Session) -> Result<(), russh::Error> {
        if self.started.contains(&channel) {
            return session.channel_failure(channel);
        }
        session.channel_success(channel)
    }

    /// The command, which the far side answers; a second one is refused.
    fn start(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), russh::Error> {
        if self.started.insert(channel) {
            return Ok(());
        }
        session.channel_failure(channel)
    }
}

impl russh::server::Handler for Endpoint {
    type Error = russh::Error;

    // The stream let in this user alone.
    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(Auth::Accept)
    }

    // The session's task reads each request from the channel itself; the
    // methods below only answer.
    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if Arc::strong_count(&self.running) > MOST_SESSIONS {
            reply.reject(ChannelOpenFailure::ResourceShortage).await;
            return Ok(());
        }
        reply.accept().await;
        self.sessions.insert(channel.id());
        let share = self.running.clone();
        let run = super::session::run(self.upstream.clone(), self.settings.clone(), channel, session.handle());
        tokio::spawn(async move {
            run.await;
            drop(share);
        });
        Ok(())
    }

    // A session's close is answered once its exit status went (`session.rs`).
    fn answers_close(&mut self, channel: ChannelId) -> bool {
        self.sessions.contains(&channel)
    }

    async fn channel_close(&mut self, channel: ChannelId, _session: &mut Session) -> Result<(), Self::Error> {
        self.sessions.remove(&channel);
        self.started.remove(&channel);
        Ok(())
    }

    // Each window opens as the far side takes the bytes (`pump.rs`).
    fn window_on_read(&mut self, _channel: ChannelId) -> bool {
        true
    }

    async fn env_request(
        &mut self,
        channel: ChannelId,
        _name: &str,
        _value: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.before(channel, session)
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        _cols: u32,
        _rows: u32,
        _pix_width: u32,
        _pix_height: u32,
        _modes: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.before(channel, session)
    }

    async fn exec_request(&mut self, channel: ChannelId, _: &[u8], session: &mut Session) -> Result<(), Self::Error> {
        self.start(channel, session)
    }

    async fn shell_request(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        self.start(channel, session)
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        _: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.start(channel, session)
    }

    // `~B` of ssh: it goes to the far side from the channel itself.
    async fn break_request(&mut self, _: ChannelId, _: u32, _: &mut Session) -> Result<bool, Self::Error> {
        Ok(true)
    }

    // ssh warns of it and goes on. Agent forwarding is refused by default.
    async fn x11_request(
        &mut self,
        channel: ChannelId,
        _single: bool,
        _protocol: &str,
        _cookie: &str,
        _screen: u32,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_failure(channel)
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<Msg>,
        host: &str,
        port: u32,
        from: &str,
        from_port: u32,
        reply: ChannelOpenHandle,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let (to, from) = ((host.to_string(), port), (from.to_string(), from_port));
        self.forward(channel, reply, session.handle(), To::Port(to, from));
        Ok(())
    }

    async fn channel_open_direct_streamlocal(
        &mut self,
        channel: Channel<Msg>,
        path: &str,
        reply: ChannelOpenHandle,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.forward(channel, reply, session.handle(), To::Path(path.to_string()));
        Ok(())
    }

    async fn tcpip_forward(
        &mut self,
        address: &str,
        port: &mut u32,
        session: &mut Session,
    ) -> Result<bool, Self::Error> {
        if *port > u32::from(u16::MAX) || self.ports.contains_key(&(address.to_string(), *port)) {
            return Ok(false);
        }
        let sink = self.sink(session.handle(), Back::Port(address.to_string()));
        let ask = self.upstream.listen(address.to_string(), *port, sink);
        let Some(listening) = self.listen(ask, session).await else { return Ok(false) };
        *port = listening.port;
        self.ports.insert((address.to_string(), listening.port), listening);
        Ok(true)
    }

    async fn cancel_tcpip_forward(&mut self, address: &str, port: u32, _: &mut Session) -> Result<bool, Self::Error> {
        Ok(self.ports.remove(&(address.to_string(), port)).is_some())
    }

    async fn streamlocal_forward(&mut self, path: &str, session: &mut Session) -> Result<bool, Self::Error> {
        if self.paths.contains_key(path) {
            return Ok(false);
        }
        let sink = self.sink(session.handle(), Back::Path(path.to_string()));
        let ask = self.upstream.listen_path(path.to_string(), sink);
        let Some(listening) = self.listen(ask, session).await else { return Ok(false) };
        self.paths.insert(path.to_string(), listening);
        Ok(true)
    }

    async fn cancel_streamlocal_forward(&mut self, path: &str, _: &mut Session) -> Result<bool, Self::Error> {
        Ok(self.paths.remove(path).is_some())
    }
}
