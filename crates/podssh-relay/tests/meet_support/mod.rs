//! What the tests of iroh's relay protocol at the role share (T-720,
//! T-1122): the role on a free port of the loopback with iroh's road on,
//! clients of n0's own code, and the hellos by which two clients meet.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use iroh_base::{EndpointId, RelayUrl, SecretKey};
use iroh_dns::dns::DnsResolver;
use iroh_relay::client::{Client, ClientBuilder};
use iroh_relay::http::ProtocolVersion;
use iroh_relay::protos::relay::{ClientToRelayMsg, Datagrams, RelayToClientMsg};
use iroh_relay::tls::{default_provider, CaTlsConfig};
use n0_future::{SinkExt, StreamExt};
use podssh_relay::serve::{self, meet, Config, Mint};

pub const LIMIT: Duration = Duration::from_secs(20);
/// What a client sends until its peer is up: iroh-relay drops a datagram to
/// a key that is not registered yet.
pub const HELLO: &[u8] = b"hello";

/// The role on a free port of the loopback, with iroh's road on; its URL as
/// an iroh endpoint names a relay, and its events.
pub async fn role(mint: Mint) -> (RelayUrl, Arc<Mutex<Vec<String>>>) {
    role_with(mint, serve::tokens::Tokens::new([5; 32])).await
}

/// [`role`] with `tokens`: an owner's secret of `iroh` asks each client for
/// a token (T-1133).
pub async fn role_with(mint: Mint, tokens: serve::tokens::Tokens) -> (RelayUrl, Arc<Mutex<Vec<String>>>) {
    meet::enable_iroh();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let port = listener.local_addr().unwrap().port();
    let events = Arc::new(Mutex::new(Vec::new()));
    let said = events.clone();
    let say: serve::Events = Box::new(move |line: &str| said.lock().unwrap().push(line.to_string()));
    let cfg = Arc::new(Config {
        version: "podssh test".into(),
        mint,
        tokens,
        policy: Default::default(),
        egress: Default::default(),
        limits: Default::default(),
        pairs: Default::default(),
        resumes: Default::default(),
        answered: Default::default(),
        brake: Default::default(),
        usage: Default::default(),
        cover: None,
        events: Some(say),
    });
    tokio::spawn(async move {
        while let Ok((tcp, peer)) = listener.accept().await {
            tokio::spawn(serve::serve_from(tcp, cfg.clone(), None, Some(peer.ip())));
        }
    });
    let url = format!("http://127.0.0.1:{port}").parse().expect("the role's URL");
    (url, events)
}

/// A client of n0's code with the key of `seed`, as an endpoint dials its
/// relay: `Err` with iroh's words when the relay refuses it.
pub async fn client(url: &RelayUrl, seed: u8) -> Result<Client, String> {
    client_from(url, seed, ProtocolVersion::OLDEST).await
}

/// [`client`] that offers the versions from `min` on alone: from v3, a
/// client that a relay cannot take down to v2 (T-1122).
pub async fn client_from(url: &RelayUrl, seed: u8, min: ProtocolVersion) -> Result<Client, String> {
    client_with(url, seed, min, None).await
}

/// [`client_from`] that sends `token` as iroh's `auth_token` does: as
/// `Authorization: Bearer TOKEN` (T-1133).
pub async fn client_with(
    url: &RelayUrl,
    seed: u8,
    min: ProtocolVersion,
    token: Option<&str>,
) -> Result<Client, String> {
    let tls = CaTlsConfig::default().client_config(default_provider()).expect("a TLS configuration");
    let builder = ClientBuilder::new(url.clone(), SecretKey::from_bytes(&[seed; 32]), DnsResolver::new());
    let mut builder = builder.tls_client_config(tls).min_protocol_version(min);
    if let Some(token) = token {
        builder = builder.auth_token(token);
    }
    let connected = tokio::time::timeout(LIMIT, builder.connect()).await;
    connected.expect("a handshake in time").map_err(|e| format!("{e:#}"))
}

pub fn id(seed: u8) -> EndpointId {
    SecretKey::from_bytes(&[seed; 32]).public()
}

pub async fn send(from: &mut Client, to: EndpointId, payload: &[u8]) {
    let datagram = ClientToRelayMsg::Datagrams { dst_endpoint_id: to, datagrams: Datagrams::from(payload) };
    from.send(datagram).await.expect("the relay takes a datagram");
}

/// Until `to` hears `from`: a hello each 50 ms, as `to` may not be
/// registered when its handshake ends. One read of `to` stays pending
/// beside the hellos: a read dropped midway can lose its frame, which a
/// slow host met (the gate's `libs` at `abebb7c`).
pub async fn meet(from: &mut Client, to: &mut Client, to_id: EndpointId) {
    let deadline = tokio::time::Instant::now() + LIMIT;
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    loop {
        let next = to.next();
        tokio::pin!(next);
        let got = loop {
            tokio::select! {
                got = &mut next => break got,
                _ = tick.tick() => {
                    assert!(tokio::time::Instant::now() < deadline, "the two clients never met through the role");
                    send(from, to_id, HELLO).await;
                }
            }
        };
        match got {
            Some(Ok(RelayToClientMsg::Datagrams { .. })) => return,
            Some(Ok(_)) => {}
            other => panic!("the relay ended the client: {other:?}"),
        }
    }
}
