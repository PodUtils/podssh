//! iroh's QUIC address discovery (T-1133): the server that an iroh relay
//! runs on UDP 7842 (iroh-relay's `DEFAULT_RELAY_QUIC_PORT`), where an
//! endpoint learns its own address and port as the relay sees them, from the
//! QUIC frames of observed addresses (ALPN `/iroh-qad/0`). It is iroh-relay's
//! own QUIC server (`iroh_relay::server::Server` with its QUIC part alone),
//! with the role's certificate of each handshake: TLS 1.3 with what the
//! role's resolver picks, read again on SIGHUP and renewed by ACME.
//! `podssh relay serve --iroh-qad ADDR:PORT` asks for its socket (rule 2,
//! exception 1).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use iroh_relay::server::{QuicConfig, Server, ServerConfig};

/// Whether the server runs, which `/health` says as `roads.qad`.
static SERVING: AtomicBool = AtomicBool::new(false);

/// Whether QUIC address discovery is served.
pub fn serving() -> bool {
    SERVING.load(Ordering::SeqCst)
}

/// The TLS of the server: TLS 1.3 alone, as QUIC needs, with what
/// `resolver` picks at each handshake. iroh-relay sets its own ALPN.
pub fn tls(resolver: Arc<dyn rustls::server::ResolvesServerCert>) -> Result<rustls::ServerConfig, String> {
    let provider = Arc::new(podssh_ws::crypto::provider());
    Ok(rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| format!("QUIC address discovery's TLS: {e}"))?
        .with_no_client_auth()
        .with_cert_resolver(resolver))
}

/// Serve QUIC address discovery at `addr` until the process ends; it must
/// be called in a runtime. `Ok` holds the address bound.
pub async fn spawn(
    addr: SocketAddr,
    resolver: Arc<dyn rustls::server::ResolvesServerCert>,
) -> Result<SocketAddr, String> {
    let mut quic = QuicConfig::new(addr);
    quic.server_config = Some(tls(resolver)?);
    let mut config = ServerConfig::default();
    config.quic = Some(quic);
    let server = Server::spawn(config).await.map_err(|e| format!("QUIC address discovery at {addr}: {e}"))?;
    let bound = server.quic_addr().ok_or_else(|| format!("QUIC address discovery at {addr}: no socket"))?;
    SERVING.store(true, Ordering::SeqCst);
    // The server ends when its handle goes: it lives as long as the role.
    tokio::spawn(async move {
        let _server = server;
        std::future::pending::<()>().await
    });
    Ok(bound)
}
