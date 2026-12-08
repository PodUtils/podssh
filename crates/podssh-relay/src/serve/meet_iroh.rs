//! iroh's relay protocol at `/relay` (T-720), with iroh-relay's own server
//! code (its feature `server`, the vendored 1.6.0 of PodUtils/podcrates):
//! its handshake, by which a client proves its endpoint's key; its hook of
//! access; and its registry of clients, which forwards each datagram to the
//! key that it names and tells a sender's peers when it is gone.
//! Version 3, whose client signs the URL that it dialed, is offered where
//! the role holds a name (`meet_iroh_urls.rs`, T-1122); v2 and v1 beside it.
//! iroh-relay serves the route with hyper on a listener of its own; here the
//! role's listener read TLS and the request's head already, so the upgrade
//! is answered here, and the session's messages go to iroh-relay as its
//! embedders hand them (its `tests/relay_axum.rs`). Whom it admits follows
//! `--mint`: anyone, or the keys of its list and the members of its net, as
//! a key of podssh's identity is an iroh endpoint's key. The datagrams are
//! QUIC's, sealed end to end: the role sees keys, sizes and times.

use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use futures_channel::mpsc;
use iroh_relay::http::ProtocolVersion;
use iroh_relay::protos::handshake::{self, SuccessfulAuthentication};
use iroh_relay::protos::streams::StreamError;
use iroh_relay::server::client::Config as ClientConfig;
use iroh_relay::server::clients::Clients;
use iroh_relay::server::streams::RelayedStream;
use iroh_relay::server::{Access, AccessControl, ClientRequest, ConnectionId, DynAccessControl, Metrics, RelayUrls};
use iroh_relay::{ExportKeyingMaterial, KeyCache};
use n0_error::AnyError;
use n0_future::{Sink, SinkExt, Stream, StreamExt};
use podssh_ws::frame as ws;
use podssh_ws::http::request::{self, Request};
use podssh_ws::server;
use podssh_ws::session::RelaySession;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

use super::super::{answer, keys, Config, Mint};
use crate::identity::PublicKey;

// The URLs of the role that a client of v3 signs (T-1122).
#[path = "meet_iroh_urls.rs"]
mod urls;
pub use urls::{current as names, set as set_names, Names};

/// The largest message that a client may send: iroh-relay's own bound of a
/// frame (`MAX_FRAME_SIZE`), which its server gives tokio-websockets.
const MAX_MESSAGE: usize = 1024 * 1024;
/// The messages that wait each way between the session and iroh-relay.
const QUEUE: usize = 64;
/// How long a client has for its handshake, as iroh-relay's server bounds
/// the establishment of a connection.
const HANDSHAKE: Duration = Duration::from_secs(10);
/// The endpoints' keys that iroh-relay keeps parsed.
const KEY_CACHE: usize = 1024;
/// The versions of the protocol that the role offers, newest first, where
/// it holds a name for the request: v3's client signs the challenge with the
/// URL that it dialed, which the handshake checks against the role's own
/// URLs ([`Names::urls`]).
const OFFERED: [ProtocolVersion; 3] = [ProtocolVersion::V3, ProtocolVersion::V2, ProtocolVersion::V1];
/// The versions that bind no URL: all that the role offers where it holds
/// no name (a bare address), as iroh-relay's own server offers with no
/// relay URL.
const UNBOUND: [ProtocolVersion; 2] = [ProtocolVersion::V2, ProtocolVersion::V1];

/// The relay of this process: one role serves it, so it lives beside the
/// role's `Config`, as DERP's hub does.
struct Relay {
    clients: Clients,
    keys: KeyCache,
    metrics: Arc<Metrics>,
}

static RELAY: OnceLock<Relay> = OnceLock::new();

fn relay() -> &'static Relay {
    RELAY.get_or_init(|| Relay {
        clients: Clients::default(),
        keys: KeyCache::new(KEY_CACHE),
        metrics: Arc::new(Metrics::default()),
    })
}

/// The counts of iroh's relay since the process started, as iroh-relay's
/// server keeps them (T-1143): datagrams relayed and dropped (a peer that is
/// gone, or a client's queue of iroh-relay's depth that is full), and
/// clients; `null` before the first client.
pub fn counts() -> serde_json::Value {
    let Some(relay) = RELAY.get() else { return serde_json::Value::Null };
    let m = &relay.metrics;
    serde_json::json!({
        "datagrams_received": m.send_packets_recv.get(),
        "datagrams_sent": m.send_packets_sent.get(),
        "datagrams_dropped": m.send_packets_dropped.get(),
        "other_dropped": m.other_packets_dropped.get(),
        "bytes_received": m.bytes_recv.get(),
        "bytes_sent": m.bytes_sent.get(),
        "accepts": m.accepts.get(),
        "disconnects": m.disconnects.get(),
    })
}

/// Serve one client at `/relay`: the upgrade, the handshake, the hook of
/// access, then its datagrams in iroh-relay's registry until its end. `sni`
/// is the name that the request's TLS asked for.
pub async fn request<S>(mut stream: S, head: Request, pending: Vec<u8>, cfg: Arc<Config>, sni: Option<String>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let key = match server::check_upgrade(&head) {
        Ok(key) => key,
        Err(refused) => return answer(&mut stream, refused.answer()).await,
    };
    // A live `iroh` token, where the owner keys that scope (T-1133): anyone
    // mints one at `/v1/mint`, so the gate is a token, never a key.
    if let Err(why) = token_admits(&cfg, &head) {
        cfg.event(&format!("iroh: refused an upgrade: {why}"));
        let why = format!("/relay: {why}");
        return answer(&mut stream, request::refusal(401, &why, &[("WWW-Authenticate", "Bearer")])).await;
    }
    let urls = names().urls(sni.as_deref(), head.header("host"));
    let Some(version) = version_of(&head, urls.is_some()) else {
        let offered: Vec<&str> = offered(urls.is_some()).iter().map(ProtocolVersion::to_str).collect();
        let why = format!("/relay: a WebSocket of a subprotocol of {}", offered.join(", "));
        return answer(&mut stream, request::refusal(400, &why, &[])).await;
    };
    if stream.write_all(&server::switching_to(&key, Some(version.to_str()))).await.is_err() {
        return;
    }
    let session = server::session(stream, pending, None);
    session.set_receive_cap(MAX_MESSAGE);
    let mut frames = bridge(Arc::new(session));
    // The role's URLs bind the signature from v3 on; v2 and v1 bind none.
    let bound = urls.filter(|_| version >= ProtocolVersion::V3);
    let proven = match tokio::time::timeout(HANDSHAKE, authenticate(&mut frames, bound.as_ref())).await {
        Ok(Ok(proven)) => proven,
        Ok(Err(why)) => return cfg.event(&format!("iroh: a handshake of {} failed: {why}", version.to_str())),
        Err(_) => return cfg.event("iroh: a handshake took more than 10 s"),
    };
    let asked = ClientRequest::new(proven.client_key, version, parts_of(&head));
    let door: Arc<dyn DynAccessControl> = Arc::new(Door { cfg: cfg.clone() });
    // A key that the door refused got iroh's denial; the door said why.
    let Ok(guard) = proven.authorize_with(&asked, &door, &mut frames).await else { return };
    let relay = relay();
    let stream = RelayedStream::new(frames, relay.keys.clone());
    relay.clients.register(ClientConfig::new(guard, stream, version), relay.metrics.clone());
}

/// Whether the request carries a live `iroh` token where the role asks for
/// one: as `Authorization: Bearer TOKEN` (a native client of iroh 1.6,
/// `ClientBuilder::auth_token`), or `?token=TOKEN` (a client in Wasm, which
/// sets no header of an upgrade). With no owner's secret of `iroh`, none is
/// asked, as before.
pub fn token_admits(cfg: &Config, head: &Request) -> Result<(), &'static str> {
    use super::super::tokens::{now_ms, Scope};
    if !cfg.tokens.owns(Scope::Iroh) {
        return Ok(());
    }
    let bearer = head.headers.iter().filter(|(name, _)| name == "authorization").find_map(|(_, value)| {
        let (scheme, token) = value.trim().split_once(' ')?;
        scheme.eq_ignore_ascii_case("bearer").then(|| token.trim().to_string())
    });
    let query = head.target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let queried = query.split('&').find_map(|pair| pair.strip_prefix("token=").map(str::to_string));
    let Some(token) = bearer.or(queried) else {
        return Err("no iroh token: send one of POST /v1/mint as Authorization: Bearer TOKEN or ?token=TOKEN");
    };
    match cfg.tokens.check_scope(&token, Scope::Iroh, now_ms()) {
        true => Ok(()),
        false => Err("the iroh token is not this relay's, or it ended; mint another at POST /v1/mint"),
    }
}

/// The client's proof of its key. No header of keying material: the
/// exporter of the role's TLS is not reachable here, so the challenge proves
/// the key, one round trip more. With `urls`, for v3, the signature must name
/// one of them; with none, for v2 and v1, it names no URL.
async fn authenticate(
    frames: &mut Frames,
    urls: Option<&RelayUrls>,
) -> Result<SuccessfulAuthentication, handshake::Error> {
    match urls {
        Some(urls) => handshake::serverside_url_bound(frames, None, urls).await,
        None => unbound(frames).await,
    }
}

/// The handshake of v2 and v1, whose signature names no URL: iroh-relay 1.6
/// marks it deprecated, as such a signature can be replayed at another
/// relay. The role calls it only where v2 or v1 was chosen: for a client of
/// an older iroh, or where the role holds no name for the request.
#[allow(deprecated)]
async fn unbound(frames: &mut Frames) -> Result<SuccessfulAuthentication, handshake::Error> {
    handshake::serverside(frames, None).await
}

/// The versions that the role offers: [`OFFERED`] where it holds a name for
/// the request (`bound`), else [`UNBOUND`].
fn offered(bound: bool) -> &'static [ProtocolVersion] {
    if bound {
        &OFFERED
    } else {
        &UNBOUND
    }
}

/// The newest version of [`offered`] that the client offers, as iroh-relay's
/// server picks it; none for a request that offers none.
fn version_of(head: &Request, bound: bool) -> Option<ProtocolVersion> {
    head.headers
        .iter()
        .filter(|(name, _)| name == "sec-websocket-protocol")
        .flat_map(|(_, value)| value.split(','))
        .filter_map(|word| ProtocolVersion::match_from_str(word.trim()))
        .filter(|version| offered(bound).contains(version))
        .max()
}

/// The request's head as iroh-relay's hook of access reads it; a head that
/// `http` does not take is given as `GET /`, as the hook reads the key alone.
fn parts_of(head: &Request) -> http::request::Parts {
    let mut built = http::Request::builder().method("GET").uri(head.target.as_str());
    for (name, value) in &head.headers {
        built = built.header(name.as_str(), value.as_str());
    }
    match built.body(()) {
        Ok(asked) => asked.into_parts().0,
        Err(_) => http::Request::new(()).into_parts().0,
    }
}

/// Whether the role admits the endpoint of `key`: as `--mint` admits a key,
/// anyone, or the keys of its list and the members of its net; `Err` says
/// why not.
pub fn admits(mint: &Mint, key: &PublicKey) -> Result<(), String> {
    match keys::Whom::of(mint) {
        Some(whom) => whom.admits(key).map(|_| ()),
        None if matches!(mint, Mint::Anyone) => Ok(()),
        None => Err("this relay admits no iroh endpoint, as it mints for nobody".into()),
    }
}

/// The hook of access: [`admits`] for each client, and each up and down in
/// the role's events.
struct Door {
    cfg: Arc<Config>,
}

impl std::fmt::Debug for Door {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Door")
    }
}

impl AccessControl for Door {
    async fn on_connect(&self, asked: &ClientRequest) -> Access {
        let key = PublicKey(*asked.endpoint_id().as_bytes());
        match admits(&self.cfg.mint, &key) {
            Ok(()) => {
                self.cfg.event(&format!("iroh: the endpoint {} is up", key.fingerprint()));
                Access::Allow
            }
            Err(why) => {
                self.cfg.event(&format!("iroh: refused the endpoint {}: {why}", key.fingerprint()));
                // iroh's own word, as its relays deny a key.
                Access::Deny { reason: Some("not authorized".into()) }
            }
        }
    }

    fn on_disconnect(&self, endpoint: iroh_base::EndpointId, _: ConnectionId) {
        let key = PublicKey(*endpoint.as_bytes());
        self.cfg.event(&format!("iroh: the endpoint {} is down", key.fingerprint()));
    }
}

/// The binary messages of the role's session, as iroh-relay's server takes
/// a WebSocket: a stream of them and a sink of them. A task of each way
/// moves them through a queue, as the session is read and written by
/// `&self` from two tasks.
pub struct Frames {
    from: mpsc::Receiver<Bytes>,
    to: mpsc::Sender<Bytes>,
}

/// [`Frames`] over `session`: its end, either way, ends both.
pub fn bridge<S>(session: Arc<RelaySession<S>>) -> Frames
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (mut came, from) = mpsc::channel::<Bytes>(QUEUE);
    let (to, mut going) = mpsc::channel::<Bytes>(QUEUE);
    let reader = session.clone();
    tokio::spawn(async move {
        loop {
            match reader.read_frame().await {
                Ok(message) if message.opcode == ws::OPCODE_BINARY => {
                    if came.send(Bytes::from(message.payload)).await.is_err() {
                        return;
                    }
                }
                // A Close was echoed by the session; the end of `came` ends
                // iroh-relay's client.
                Ok(message) if message.opcode == ws::OPCODE_CLOSE => return,
                // The protocol has no text; one is skipped, as iroh's server
                // skips it.
                Ok(_) => {}
                Err(_) => return,
            }
        }
    });
    tokio::spawn(async move {
        while let Some(message) = going.next().await {
            if session.send_binary(&message).await.is_err() {
                return;
            }
        }
        // iroh-relay let go of its client: the session ends with it.
        let _ = session.send_close(1000, "").await;
    });
    Frames { from, to }
}

/// A queue whose other end is gone: the session ended.
fn gone(_: mpsc::SendError) -> StreamError {
    AnyError::from_string("the relay's session with this client ended".into())
}

impl Stream for Frames {
    type Item = Result<Bytes, StreamError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Stream::poll_next(Pin::new(&mut self.from), cx).map(|message| message.map(Ok))
    }
}

impl Sink<Bytes> for Frames {
    type Error = StreamError;

    fn poll_ready(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), StreamError>> {
        Sink::poll_ready(Pin::new(&mut self.to), cx).map_err(gone)
    }

    fn start_send(mut self: Pin<&mut Self>, message: Bytes) -> Result<(), StreamError> {
        Sink::start_send(Pin::new(&mut self.to), message).map_err(gone)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), StreamError>> {
        Sink::poll_flush(Pin::new(&mut self.to), cx).map_err(gone)
    }

    fn poll_close(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), StreamError>> {
        Sink::poll_close(Pin::new(&mut self.to), cx).map_err(gone)
    }
}

/// None: the role's TLS is not reachable from its session, so a client's
/// header of keying material never matches, and the challenge is asked.
impl ExportKeyingMaterial for Frames {
    fn export_keying_material<T: AsMut<[u8]>>(&self, _: T, _: &[u8], _: Option<&[u8]>) -> Option<T> {
        None
    }
}

#[cfg(test)]
#[path = "meet_iroh_tests.rs"]
mod tests;
