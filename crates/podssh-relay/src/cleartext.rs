//! The cleartext road on the relay's port, last (T-326): `pod-relay` of
//! PodUtils/podcrates (T-684), over podssh's context and its variable.
//!
//! **`PODSSH_ECH=strict` holds the road back** (T-1275), whatever the
//! variable says ([`setting`]): the road's ground is a TLS that failed on
//! the way, and a refusal of strict is the client's own; and in cleartext
//! each hop reads the host and the target, which strict keeps out of a
//! plain hello. The `ws://` forms of the forwarders go with it ([`on`]).

use std::time::Duration;

use podssh_ws::{ProxyChoice, RelaySession};

pub use pod_relay::cleartext::*;

use crate::open::Tried;
use crate::relay::Relay;

/// The variable that turns the cleartext road off, the forwarders' `ws://`
/// form with it.
pub const CLEARTEXT_ENV: &str = "PODSSH_CLEARTEXT";

/// Whether the road is on: unset, empty or yes; no turns it off; another
/// word is refused, with why.
pub fn on_from(value: Option<&str>) -> Result<bool, String> {
    pod_relay::cleartext::on_from(value, CLEARTEXT_ENV)
}

/// [`on_from`] of this process's variable, after [`setting`].
pub fn on() -> Result<bool, String> {
    on_from(setting(std::env::var(CLEARTEXT_ENV).ok(), podssh_ws::ech::choice()).as_deref())
}

/// The words of `PODSSH_CLEARTEXT` that pod-relay's context takes, from the
/// variable `var` under the process's choice of ECH `ech`: `no` under
/// strict; else the variable as it is.
pub fn setting(var: Option<String>, ech: podssh_ws::ech::Choice) -> Option<String> {
    use podssh_ws::ech::Choice;
    match ech {
        Choice::Strict => Some("no".into()),
        Choice::Auto | Choice::Yes | Choice::No => var,
    }
}

/// The road after the TLS road failed with `attempts`, as the process's
/// context takes it; `notes` hears each step. With the session, the
/// attempt of each host of this road, `road: Road::Cleartext`.
pub async fn last(
    hosts: &[Relay],
    attempts: &[Tried],
    path: &str,
    notes: &mut (dyn FnMut(&str) + Send),
) -> (Option<(Relay, RelaySession)>, Vec<Tried>) {
    pod_relay::cleartext::last(&crate::context::process(), hosts, attempts, path, notes).await
}

/// The road to `tried`, in order, each with the cause of its TLS failure
/// ([`tls_cause`]), as [`last`] takes it.
pub async fn over(
    tried: Vec<(Relay, String)>,
    path: &str,
    notes: &mut (dyn FnMut(&str) + Send),
) -> (Option<(Relay, RelaySession)>, Vec<Tried>) {
    pod_relay::cleartext::over(&crate::context::process(), tried, path, notes).await
}

/// One host in cleartext through `proxy`: the mint of a token of one
/// session, then the upgrade at `path` with it, each step within `step`.
pub async fn attempt(
    relay: &Relay,
    path: &str,
    proxy: &ProxyChoice,
    step: Duration,
) -> Result<RelaySession, pod_relay::OpenError> {
    pod_relay::cleartext::attempt(&crate::context::of(proxy), relay, path, step).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use podssh_ws::ech::Choice;

    /// T-1275: strict holds the road back whatever the variable says; each
    /// other choice leaves the variable's word, a bad one too, which the road
    /// then says in a line.
    #[test]
    fn strict_ech_holds_the_cleartext_road_back() {
        for var in [None, Some(""), Some("yes"), Some("no"), Some("maybe")] {
            let var = var.map(str::to_string);
            assert_eq!(setting(var.clone(), Choice::Strict).as_deref(), Some("no"), "{var:?}");
            assert_eq!(on_from(setting(var.clone(), Choice::Strict).as_deref()), Ok(false), "{var:?}");
            for other in [Choice::Auto, Choice::Yes, Choice::No] {
                assert_eq!(setting(var.clone(), other), var, "{other:?} {var:?}");
            }
        }
    }
}
