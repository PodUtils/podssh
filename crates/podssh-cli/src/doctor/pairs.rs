//! The pairs of the reverse road in the store (T-083): for each label, when it
//! expires, and whether its node is online, as `podssh relay status` asks.

use std::time::Duration;

use podssh_relay::pair::{self, Pair, PairContext};
use podssh_ws::dial::ProxyChoice;
use podssh_ws::Trust;

use super::Report;
use crate::pairs::{now_ms, utc};

/// Bound on each question to the relay, as for the other checks.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The stored pairs that can be used; a FAIL for each one that has expired or
/// cannot be read, which a node could not use either.
pub(super) fn stored(report: &mut Report<'_>) -> Vec<(String, Pair)> {
    let labels = pair::labels();
    if labels.is_empty() {
        report.ok("pairs", "none in the store");
    }
    let mut usable = Vec::new();
    for label in labels {
        let name = format!("pair {label}");
        match pair::load(&label) {
            Ok(Some(found)) if found.expires_ms > now_ms() => usable.push((label, found)),
            Ok(Some(found)) => report.fail(
                &name,
                format!("expired at {}; make a new one with podssh relay pair {label}", utc(found.expires_ms)),
            ),
            Ok(None) => {}
            Err(e) => report.fail(&name, podssh_ws::text::said(&e)),
        }
    }
    usable
}

/// Whether the node of each pair is online.
pub(super) async fn presence(report: &mut Report<'_>, pairs: &[(String, Pair)], trust: &Trust) {
    let proxy = ProxyChoice::FromEnvironment;
    for (label, found) in pairs {
        let name = format!("pair {label}");
        let until = utc(found.expires_ms);
        let ctx = PairContext { relay: &found.relay, trust, ctx: &podssh_relay::context::of(&proxy), timeout: TIMEOUT };
        match pair::status(&ctx, &pair::OperatorPart::of(found)).await {
            Ok(seen) if seen.online => {
                report.ok(&name, format!("node online, {} sessions; expires {until}", seen.sessions))
            }
            Ok(_) => report.ok(&name, format!("node offline; expires {until}")),
            Err(e) => {
                // A proxy only where one is set for the relay, for sure.
                let direct = matches!(podssh_ws::dial::proxy_from_env(&found.relay.host), Ok(None));
                report.fail(&name, issuer_words(podssh_ws::text::said(&e), direct, trust))
            }
        }
    }
}

/// The words of `pod-tls` for an unknown issuer.
const RE_SIGNS: &str = "a proxy that re-signs TLS needs its CA, in ";

/// A failed question's line. `pod-tls` says that a proxy that re-signs TLS
/// needs its CA; with no proxy for the relay, that CA is the relay's own:
/// the line names it, and the file that the user gave, if any.
pub(super) fn issuer_words(text: String, direct: bool, trust: &Trust) -> String {
    let Some(at) = text.find(RE_SIGNS).filter(|_| direct) else { return text };
    let head = &text[..at];
    match trust {
        Trust::File(file) => format!(
            "{head}no proxy is set, so the CA that signs the relay's certificate must be in {}, the file that \
             replaces podssh's roots",
            file.display()
        ),
        _ => format!("{head}the CA that signs the relay's certificate goes in {}", &text[at + RE_SIGNS.len()..]),
    }
}

/// With no network: each pair's expiry; its presence not asked.
pub(super) fn not_asked(report: &mut Report<'_>, pairs: &[(String, Pair)], why: &str) {
    for (label, found) in pairs {
        report.unknown(&format!("pair {label}"), format!("{why}; expires {}", utc(found.expires_ms)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One table: the proxy's words stay only where a proxy is set; with
    /// none, the line names the relay's CA, and the file that the user gave.
    #[test]
    fn an_unknown_issuer_names_a_proxy_only_where_one_is_set() {
        let hint = "no root that podssh trusts here signs the certificate: a proxy that re-signs TLS needs its CA, in \
                    --ca-file FILE or SSL_CERT_FILE, which replace podssh's roots";
        let text = format!("relay.example: TLS: invalid peer certificate: UnknownIssuer; {hint}");
        let file = Trust::File("/etc/own-ca.pem".into());
        for (direct, trust, has, lacks) in [
            (false, &file, "a proxy that re-signs TLS", "the relay's certificate"),
            (false, &Trust::Default, "a proxy that re-signs TLS", "the relay's certificate"),
            (true, &file, "must be in /etc/own-ca.pem", "proxy that re-signs"),
            (true, &Trust::Default, "goes in --ca-file FILE or SSL_CERT_FILE", "proxy that re-signs"),
        ] {
            let said = issuer_words(text.clone(), direct, trust);
            assert!(said.starts_with("relay.example: TLS:") && said.contains(has), "{direct} {has}: {said}");
            assert!(!said.contains(lacks), "{direct} {lacks}: {said}");
        }
        // Another failure keeps its words.
        let refused = "relay.example: connection refused".to_string();
        assert_eq!(issuer_words(refused.clone(), true, &file), refused);
    }
}
