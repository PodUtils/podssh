//! TLS for a server of podssh's (T-169, `podssh relay serve`): a certificate
//! chain and a P-256 key from PEM files, served with the process's provider
//! ([`crate::tls::context`]), so that the server needs no C either. The
//! server's side is `pod-tls`'s (`pod_tls::server`); its errors are words
//! here, as each caller says them. The pair served can change while the
//! server runs ([`Served`], T-447).

use std::sync::Arc;

use rustls::sign::CertifiedKey;

pub use pod_tls::server::{certificates, served, signing_key, Served, TlsAcceptor, ACME_TLS_1, HTTP1};

/// A TLS acceptor that presents `cert_pem`'s chain with `key_pem`'s key,
/// over TLS 1.3 and 1.2, offering `alpn`.
pub fn acceptor(cert_pem: &[u8], key_pem: &[u8], alpn: &[&[u8]]) -> Result<TlsAcceptor, String> {
    pod_tls::server::acceptor(provider(), cert_pem, key_pem, alpn).map_err(|e| e.to_string())
}

/// A TLS acceptor that presents what `served` holds at each handshake, over
/// TLS 1.3 and 1.2, offering `alpn`.
pub fn acceptor_for(served: Arc<Served>, alpn: &[&[u8]]) -> Result<TlsAcceptor, String> {
    pod_tls::server::acceptor_for(provider(), served, alpn).map_err(|e| e.to_string())
}

/// `cert_pem`'s chain with `key_pem`'s key, which must be the leaf's: a pair
/// read while a renewal had written one file of two is refused, so that the
/// server keeps the pair of before.
pub fn certified(cert_pem: &[u8], key_pem: &[u8]) -> Result<Arc<CertifiedKey>, String> {
    pod_tls::server::certified(cert_pem, key_pem).map_err(|e| e.to_string())
}

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    crate::tls::context().provider().clone()
}

/// The pairs of several names, each kept by its own [`Served`] (T-1133): a
/// role that takes one certificate from ACME for each of its names. A
/// handshake gets the pair of the name that its ClientHello asks for, and
/// a CA's validation of a name gets that name's challenge; a handshake
/// with no name, or another, gets the first's.
#[derive(Debug)]
pub struct ByName {
    named: Vec<(String, Arc<Served>)>,
}

impl ByName {
    /// The pairs of `named`, each name lower-cased; the first answers a
    /// handshake of no name of them. `None` with none.
    pub fn new(named: Vec<(String, Arc<Served>)>) -> Option<Arc<ByName>> {
        if named.is_empty() {
            return None;
        }
        let named = named.into_iter().map(|(name, served)| (name.to_ascii_lowercase(), served)).collect();
        Some(Arc::new(ByName { named }))
    }

    /// The [`Served`] that a handshake for `name` takes.
    pub fn of(&self, name: Option<&str>) -> &Arc<Served> {
        let named = name.and_then(|name| self.named.iter().find(|(held, _)| held.eq_ignore_ascii_case(name)));
        &named.unwrap_or(&self.named[0]).1
    }
}

impl rustls::server::ResolvesServerCert for ByName {
    fn resolve(&self, hello: rustls::server::ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let served = self.of(hello.server_name()).clone();
        rustls::server::ResolvesServerCert::resolve(&*served, hello)
    }
}

/// A TLS acceptor that presents what `resolver` picks at each handshake,
/// over TLS 1.3 and 1.2, offering `alpn`: [`acceptor_for`] of several
/// [`Served`], as `pod-tls` builds it.
pub fn acceptor_with(
    resolver: Arc<dyn rustls::server::ResolvesServerCert>,
    alpn: &[&[u8]],
) -> Result<TlsAcceptor, String> {
    let mut config = rustls::ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .map_err(|e| format!("the TLS versions: {e}"))?
        .with_no_client_auth()
        .with_cert_resolver(resolver);
    config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    Ok(TlsAcceptor::from(Arc::new(config)))
}

#[cfg(test)]
mod by_name_tests {
    use super::*;

    /// A name's handshake takes that name's pairs, of either case; another
    /// name, or none, the first's.
    #[test]
    fn a_handshake_takes_the_served_of_its_name_else_the_first() {
        assert!(ByName::new(Vec::new()).is_none());
        let (a, b) = (Served::new(None), Served::new(None));
        let by = ByName::new(vec![("A.example.org".into(), a.clone()), ("b.example.org".into(), b.clone())]).unwrap();
        assert!(Arc::ptr_eq(by.of(Some("a.example.org")), &a));
        assert!(Arc::ptr_eq(by.of(Some("B.EXAMPLE.ORG")), &b));
        assert!(Arc::ptr_eq(by.of(Some("c.example.org")), &a));
        assert!(Arc::ptr_eq(by.of(None), &a));
    }
}
