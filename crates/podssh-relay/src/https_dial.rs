//! TLS to the server of a road of HTTP requests (a Piping Server, smee.io, a
//! file host, a bucket of the S3 API) by the road of every other TLS that
//! podssh dials (T-1285): `podssh_ws::client::open_tls_offering`, pod-ws's
//! `Way::open_tls` over podssh's way out. So the hello is sealed where the
//! process's ECH asks for it and the name publishes a list, and under strict
//! no plain hello goes to a name that was to be sealed: the dial fails with
//! strict's line, and nothing is sent. pod-piping's own `dial::tls` takes the
//! way's TCP and then a TLS of its own, which no mode seals, so podssh does
//! not take it (asked of podcrates in T-1285's Decision).

use std::sync::Arc;

use podssh_ws::{ConnectError, ProxyChoice, Trust};

use crate::piping::dial::{BoxIo, Dial, Dialing, Proto, ALPN_H1, ALPN_H2, CONNECT_LIMIT};
use crate::piping::Server;

/// The protocols that a road offers by ALPN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// HTTP/1.1 alone: a stream of events is a body with no end, which
    /// HTTP/1.1 carries on its own connection (smee.io, the file hosts).
    H1,
    /// HTTP/2, then HTTP/1.1: `ppng.io` takes `h2`, so a node's door and
    /// its links share one connection.
    H2First,
}

impl Offer {
    fn alpn(self) -> &'static [&'static [u8]] {
        match self {
            Offer::H1 => &[ALPN_H1],
            Offer::H2First => &[ALPN_H2, ALPN_H1],
        }
    }
}

/// TLS to each server through `proxy`, verified with `trust`, offering
/// `offer`; a caller's own configuration is used as it is, with its ALPN.
/// The bound of each step (the dial, each handshake) is pod-piping's.
pub fn tls(trust: Trust, proxy: ProxyChoice, offer: Offer) -> Dial {
    Arc::new(move |server: &Server| -> Dialing {
        let (server, trust, proxy) = (server.clone(), trust.clone(), proxy.clone());
        Box::pin(async move {
            let shown = server.to_string();
            let alpn: &[&[u8]] = if matches!(trust, Trust::Caller(_)) { &[] } else { offer.alpn() };
            let (host, port) = (server.host.as_str(), server.port);
            let opened =
                podssh_ws::client::open_tls_offering(host, port, host, &trust, &proxy, CONNECT_LIMIT, alpn).await;
            let (tls, _) = opened.map_err(|e| format!("{shown}: {}", failed(host, &e)))?;
            let proto = if tls.get_ref().1.alpn_protocol() == Some(ALPN_H2) { Proto::H2 } else { Proto::H1 };
            Ok((Box::new(tls) as BoxIo, proto))
        })
    })
}

/// A failure in the words of a server that is no relay: pod-ws says each
/// TLS failure as the relay's, and a refusal of strict is said as strict's
/// (`open::strict_said`, T-1275).
pub fn failed(host: &str, e: &ConnectError) -> String {
    match e {
        ConnectError::Tls(failure) => {
            let as_relay = e.to_string();
            let strict = crate::open::strict_said(&as_relay);
            if strict != as_relay {
                return podssh_ws::text::said(&strict);
            }
            format!("TLS with {host} failed: {}", podssh_ws::text::said(failure))
        }
        other => podssh_ws::text::said(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use podssh_ws::{Cut, TlsFailure};

    /// A refusal of strict is strict's line; another TLS failure names the
    /// server, never the relay; a failure of the way is said as it came.
    #[test]
    fn a_failure_names_the_server_and_strict_says_strict() {
        let strict = podssh_ws::ech::strict_words();
        let why = format!("ppng.io: the name publishes no list; with {strict} no plain hello went");
        let refused = ConnectError::Tls(TlsFailure { why, cut: None });
        let said = format!("{strict} sent no plain hello to ppng.io, as the name publishes no list");
        assert_eq!(failed("ppng.io", &refused), said);
        let reset = ConnectError::Tls(TlsFailure { why: "the connection was reset".into(), cut: Some(Cut::Reset) });
        let said = failed("smee.io", &reset);
        assert!(said.starts_with("TLS with smee.io failed: "), "{said}");
        assert!(!said.contains("the relay"), "{said}");
        let config = ConnectError::Config("\"a b\" is not a valid server name".into());
        assert_eq!(failed("a b", &config), "\"a b\" is not a valid server name");
    }

    /// Each road offers its protocols, HTTP/1.1 last.
    #[test]
    fn each_offer_ends_with_http_1_1() {
        assert_eq!(Offer::H1.alpn(), &[ALPN_H1]);
        assert_eq!(Offer::H2First.alpn(), &[ALPN_H2, ALPN_H1]);
    }
}
