//! The roads of a deployment's middleware at the role (T-1133), against n0's
//! own code: iroh's relay at `/relay` with an owner's secret of `iroh` takes
//! a client of iroh-relay's `ClientBuilder` with a live `iroh` token sent as
//! its `auth_token`, and refuses one with none, with a token of another
//! scope or of another secret; and iroh's QUIC address discovery
//! (`serve::qad`, iroh-relay's own server) tells iroh-relay's `QuicClient`
//! its own address, with the role's certificate. Its own binary: the roads
//! are turned on for the process.
#![cfg(all(feature = "iroh-serve", feature = "quick"))]

mod h2_certs;
mod meet_support;

use std::sync::Arc;

use iroh_relay::http::ProtocolVersion;
use iroh_relay::quic::QuicClient;
use iroh_relay::tls::{default_provider, CaTlsConfig};
use meet_support::{client_with, id, meet, role_with, LIMIT};
use n0_future::StreamExt;
use podssh_relay::serve::tokens::{now_ms, Scope, Tokens, LIFETIME_MS};
use podssh_relay::serve::{qad, Mint};
use podssh_ws::tls_server::Served;

const SECRET: &[u8] = b"test-mint-secret-0123456789abcdef";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn iroh_s_relay_takes_a_live_iroh_token_alone() {
    let tokens = Tokens::new([5; 32]).with_secret(Scope::Iroh, SECRET.to_vec());
    let (url, events) = role_with(Mint::Anyone, tokens).await;
    // Minted as the deployment's Worker mints, under the same secret.
    let worker = Tokens::new([9; 32]).with_secret(Scope::Iroh, SECRET.to_vec());
    let (token, _) = worker.mint_scope(Scope::Iroh, now_ms(), LIFETIME_MS);
    let oldest = ProtocolVersion::OLDEST;
    let mut a = client_with(&url, 31, oldest, Some(&token)).await.expect("a live iroh token");
    let mut b = client_with(&url, 32, oldest, Some(&token)).await.expect("the same token, another endpoint");
    meet(&mut a, &mut b, id(32)).await;
    let (forward, _) = worker.mint_scope(Scope::Forward, now_ms(), LIFETIME_MS);
    let (other, _) =
        Tokens::new([9; 32]).with_secret(Scope::Iroh, b"another".to_vec()).mint_scope(Scope::Iroh, now_ms(), 60_000);
    for (token, why) in
        [(None, "no token"), (Some(forward.as_str()), "a forward token"), (Some(other.as_str()), "another secret")]
    {
        let refused = client_with(&url, 33, oldest, token).await.expect_err(why);
        assert!(refused.contains("401"), "{why}: {refused}");
    }
    let said = events.lock().unwrap().clone();
    assert!(said.iter().any(|l| l.starts_with("iroh: refused an upgrade: no iroh token")), "{said:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quic_address_discovery_tells_a_client_its_own_address() {
    const NAME: &str = "relay.qad.test";
    let (leaf, key, ca) = h2_certs::certificates(NAME);
    let pair = podssh_ws::tls_server::certified(leaf.as_bytes(), key.as_bytes()).unwrap();
    let served: Arc<dyn rustls::server::ResolvesServerCert> = Served::new(Some(pair));
    let at = qad::spawn("127.0.0.1:0".parse().unwrap(), served).await.expect("the server binds");
    assert!(qad::serving() && at.port() != 0);
    let roots = podssh_ws::tls_server::certificates(ca.as_bytes()).unwrap();
    let tls = CaTlsConfig::custom_roots(roots).client_config(default_provider()).unwrap();
    let endpoint = noq::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap();
    let own = endpoint.local_addr().unwrap();
    let client = QuicClient::new(endpoint, tls);
    let conn = tokio::time::timeout(LIMIT, client.create_conn(at, NAME)).await.unwrap().expect("a QAD connection");
    let mut seen = conn.observed_external_addr();
    let observed = tokio::time::timeout(LIMIT, seen.next()).await.unwrap().expect("an observed address");
    assert_eq!(std::net::SocketAddr::new(observed.ip().to_canonical(), observed.port()), own);
    conn.close(iroh_relay::quic::QUIC_ADDR_DISC_CLOSE_CODE, iroh_relay::quic::QUIC_ADDR_DISC_CLOSE_REASON);
}
