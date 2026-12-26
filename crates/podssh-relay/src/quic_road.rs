//! QUIC on UDP to podssh's relay role (T-667), raced with the TCP roads to
//! the same host: `pod-relay` of PodUtils/podcrates (T-684), by podssh's
//! variable [`QUIC_ENV`], which the settings of podssh's context hold.
//!
//! **`PODSSH_ECH=strict` holds QUIC back** (T-1259): QUIC's TLS is
//! `pod-quic`'s, which seals no hello, so its hello always names the host.
//! Strict lets no plain hello go, so the context's setting is `no` under it
//! ([`setting`]), whatever `PODSSH_QUIC` says; [`held_back_once`] says why.

use std::sync::{Mutex, PoisonError};

pub use pod_relay::quic_road::*;
use podssh_ws::ech::{self, Choice as Ech};

use crate::relay::Relay;

/// The variable that says which sessions race QUIC.
pub const QUIC_ENV: &str = "PODSSH_QUIC";

/// The choice of this process's context, after [`setting`]: `No` under
/// strict ECH; another word of the variable is refused, with why.
pub fn from_env() -> Result<Choice, String> {
    Choice::of(&crate::context::process())
}

/// The words of `PODSSH_QUIC` that pod-relay's context takes, from the
/// variable `var` under the process's choice of ECH `ech`: `no` under
/// strict, as QUIC's hello cannot be sealed; else the variable as it is.
pub fn setting(var: Option<String>, ech: Ech) -> Option<String> {
    match ech {
        Ech::Strict => Some("no".into()),
        Ech::Auto | Ech::Yes | Ech::No => var,
    }
}

/// The line of a session to `relay` that QUIC would race but for strict
/// ECH: where the variable `var`, the host's kept offer `offered` and a way
/// with no proxy (`direct`) give it a port; `explicit` for a host that the
/// user named. `None` where QUIC would not race anyway.
pub fn held_back(
    relay: &Relay,
    explicit: bool,
    offered: Option<u16>,
    var: Option<&str>,
    ech: Ech,
    direct: bool,
) -> Option<String> {
    if ech != Ech::Strict || !direct {
        return None;
    }
    let port = Choice::parse(var, QUIC_ENV).ok()?.port(explicit, offered, relay.port)?;
    Some(format!(
        "{}: QUIC (UDP port {port}) is not raced: its hello cannot be sealed, and {} sends no plain hello",
        relay.host,
        ech::strict_words()
    ))
}

/// The hosts whose [`held_back`] line this process said.
static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// [`held_back`] by the state of the process, once for each host in a run:
/// the layer's dialer and the contract's road may each meet the same host.
pub fn held_back_once(relay: &Relay, explicit: bool) -> Option<String> {
    let offered = crate::forward_layer::kept::kept_now(relay).and_then(|offer| offer.quic);
    let var = std::env::var(QUIC_ENV).ok();
    let direct = crate::context::process().direct_to(&relay.host);
    let line = held_back(relay, explicit, offered, var.as_deref(), ech::choice(), direct)?;
    let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    let host = relay.host.to_ascii_lowercase();
    (!said.contains(&host)).then(|| {
        said.push(host);
        line
    })
}

/// A session over QUIC, and what the process learned of each host's UDP.
#[cfg(feature = "quic")]
pub mod dial {
    pub use pod_relay::quic_road::dial::*;
    use podssh_ws::{ConnectError, RelaySession, WsClientConfig};

    /// What the process learned of the UDP of `host:port`, while it holds.
    pub fn learned(host: &str, port: u16) -> Option<Learned> {
        pod_relay::quic_road::dial::learned(&crate::context::process(), host, port)
    }

    /// The process learned `learned` of the UDP of `host:port`.
    pub fn learn(host: &str, port: u16, learned: Learned) {
        pod_relay::quic_road::dial::learn(&crate::context::process(), host, port, learned)
    }

    /// A session of `config` over QUIC to the UDP port `port`, with `token`.
    /// The race never calls it under strict ECH ([`super::setting`]); a test
    /// that calls it asks for QUIC itself.
    pub async fn session(config: &WsClientConfig, token: &str, port: u16) -> Result<RelaySession, ConnectError> {
        let ctx = crate::context::of(&config.proxy);
        pod_relay::quic_road::dial::session(&ctx, &config.pod(), token, Offer { port, sealed: None }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule of the roads under each choice of ECH (T-1259): strict
    /// races no QUIC, whatever PODSSH_QUIC says, and says so only where
    /// QUIC would have raced; the other choices leave the variable as it is
    /// and say nothing. The TCP roads take each choice in pod-tls's `open`.
    #[test]
    fn strict_ech_holds_quic_back_and_says_so_where_it_would_race() {
        let relay = Relay { host: "relay.test".into(), port: 8443 };
        // (ech, PODSSH_QUIC, explicit, offered, direct, the context's word, a line)
        type Row<'a> = (Ech, Option<&'a str>, bool, Option<u16>, bool, Option<&'a str>, bool);
        #[rustfmt::skip]
        let rows: &[Row] = &[
            (Ech::Strict, None,        true,  Some(8443), true,  Some("no"),  true),
            (Ech::Strict, Some("yes"), false, None,       true,  Some("no"),  true),
            (Ech::Strict, Some("no"),  true,  Some(8443), true,  Some("no"),  false),
            (Ech::Strict, None,        true,  None,       true,  Some("no"),  false),
            (Ech::Strict, None,        false, Some(8443), true,  Some("no"),  false),
            (Ech::Strict, Some("yes"), true,  Some(8443), false, Some("no"),  false),
            (Ech::Strict, Some("udp"), true,  Some(8443), true,  Some("no"),  false),
            (Ech::Yes,    None,        true,  Some(8443), true,  None,        false),
            (Ech::Yes,    Some("yes"), true,  Some(8443), true,  Some("yes"), false),
            (Ech::Auto,   None,        true,  Some(8443), true,  None,        false),
            (Ech::No,     Some("auto"),true,  Some(8443), true,  Some("auto"),false),
        ];
        for &(ech, var, explicit, offered, direct, word, said) in rows {
            let row = format!("{ech:?} {var:?} explicit {explicit} offered {offered:?} direct {direct}");
            assert_eq!(setting(var.map(str::to_string), ech).as_deref(), word, "{row}");
            let line = held_back(&relay, explicit, offered, var, ech, direct);
            assert_eq!(line.is_some(), said, "{row}: {line:?}");
            if let Some(line) = line {
                assert!(line.starts_with("relay.test: QUIC (UDP port "), "{line}");
                assert!(line.contains("PODSSH_ECH=strict sends no plain hello"), "{line}");
            }
            // The context's word is one that pod-relay takes: under strict, none.
            let taken = Choice::parse(setting(var.map(str::to_string), ech).as_deref(), QUIC_ENV);
            if ech == Ech::Strict {
                assert_eq!(taken, Ok(Choice::No), "{row}");
                assert_eq!(taken.unwrap().port(explicit, offered, relay.port), None, "{row}: no port under strict");
            }
        }
    }
}
