//! Which relay hosts to use, in what order: `pod-relay` of PodUtils/podcrates
//! (T-684), with podssh's variables and the limits that its process uses;
//! and the budget of a session at the user's own relay, which may be larger
//! than the default relay's (T-1084, GitHub #373).

use std::sync::atomic::{AtomicBool, Ordering};

pub use pod_relay::relay::*;

/// Environment variable that replaces the relay: `host`, `host:port`, or an
/// ordered list of them separated by commas.
pub const RELAY_ENV: &str = "PODSSH_RELAY";

/// Lowers the byte budget, for a relay with smaller caps or a test; it never
/// raises it.
pub const SESSION_BUDGET_ENV: &str = "PODSSH_SESSION_BUDGET";

/// The `max_session_bytes` of a relay with no cap of a session: `podssh relay
/// serve --max-session-mib unlimited` publishes the largest whole number, so
/// that a client of an older build reads a cap above its own and keeps its
/// own budget (T-1084).
pub const UNLIMITED: u64 = u64::MAX;

/// Whether the relay of the process's sessions is the user's own, as
/// [`adopt`] found it at the last session that the contract's road opened.
/// One process names one list of relays, so one flag holds for its sessions.
static OWN: AtomicBool = AtomicBool::new(false);

/// The byte budget, with `env` (the value of [`SESSION_BUDGET_ENV`]) lowering
/// it, under the limits of the relay that the process uses ([`budget_under`]).
pub fn byte_budget(env: Option<&str>) -> u64 {
    budget_under(env, &crate::pool::in_use(), OWN.load(Ordering::Relaxed))
}

/// Whether `host` is of podssh's default deployment: its host, or another
/// host of its pool's parent domain. `pod-relay` takes the cap that it
/// publishes, and no line says it.
pub fn default_deployment(host: &str) -> bool {
    host.eq_ignore_ascii_case(default_relay_host()) || crate::pool::same_deployment(default_relay_host(), host)
}

/// The cap of a session that a relay `published`, where the relay is the
/// user's own: a host of a list that the user named (`--relay-host`,
/// `PODSSH_RELAY`; `explicit`) that is not of the default deployment. `None`
/// for each other relay, and where nothing was published.
pub fn own_cap(explicit: bool, host: &str, published: Option<u64>) -> Option<u64> {
    published.filter(|_| explicit && !default_deployment(host))
}

/// The byte budget under `limits`, with `env` lowering it. pod-relay's rule
/// (`byte_budget_under`: the compiled-in budget, or less under a smaller
/// cap), except at the user's own relay (`own`) whose cap is above the
/// default relay's: there the budget is the same margin under that cap, or
/// three quarters of it when that is more, and no cap at all where it
/// published [`UNLIMITED`]. The default deployment's cap is in `limits` as
/// `pod-relay` took it: with none published, 64 MiB.
pub fn budget_under(env: Option<&str>, limits: &crate::pool::Limits, own: bool) -> u64 {
    let cap = match limits.max_session_bytes {
        Some(cap) if own && cap > session_byte_cap() => cap,
        _ => return byte_budget_under(env, limits),
    };
    let budget = if cap == UNLIMITED {
        UNLIMITED
    } else {
        // The margin of the default relay's budget: the bytes in flight
        // that the relay counted and podssh did not yet read.
        let margin = session_byte_cap() - SESSION_BYTE_BUDGET;
        cap.saturating_sub(margin).max(three_quarters(cap))
    };
    lowered(env, budget)
}

/// `budget`, lowered by `env`, as pod-relay reads [`SESSION_BUDGET_ENV`]: a
/// whole number of bytes, 1 MiB at least; any other value is ignored.
fn lowered(env: Option<&str>, budget: u64) -> u64 {
    env.and_then(|v| v.trim().parse::<u64>().ok()).filter(|n| *n >= 1 << 20).map_or(budget, |n| n.min(budget))
}

/// At a session that `relay` opened on the contract's road, from a list that
/// the user named when `explicit`: where `relay` is the user's own
/// ([`own_cap`]) and its offer kept within a day published a cap of a
/// session (`limits.max_session_bytes` of its `/relays.json`), the process's
/// limits take that cap, above or below the default's, and its budgets go
/// by it ([`byte_budget`]). Else the process keeps the limits that pod-relay
/// set at the open. No read of the offer here: it would be a connection
/// beside the session's. The cap taken, for the line of `-v`.
pub fn adopt(explicit: bool, relay: &Relay) -> Option<u64> {
    let published = crate::forward_layer::kept::kept_now(relay).and_then(|offer| offer.max_session_bytes);
    let cap = own_cap(explicit, &relay.host, published);
    OWN.store(cap.is_some(), Ordering::Relaxed);
    let cap = cap?;
    crate::pool::set_in_use(crate::pool::Limits { max_session_bytes: Some(cap), ..crate::pool::in_use() });
    Some(cap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::Limits;

    const MIB: u64 = 1 << 20;

    fn capped(cap: Option<u64>) -> Limits {
        Limits { max_session_bytes: cap, ..Limits::default() }
    }

    /// One table for the rule (T-1084): `(env, cap, own, budget)`. A cap
    /// above the default is taken only at the user's own relay; a smaller
    /// one lowers the budget wherever it is; none, or none taken, keeps
    /// pod-relay's 60 MiB under the default relay's 64; the variable only
    /// lowers.
    #[test]
    fn the_budget_of_each_relay_and_cap() {
        let default = SESSION_BYTE_BUDGET;
        let cases: [(Option<&str>, Option<u64>, bool, u64); 13] = [
            (None, None, false, default),
            (None, None, true, default),
            (None, Some(64 * MIB), true, default),
            (None, Some(256 * MIB), false, default),
            (None, Some(256 * MIB), true, 252 * MIB),
            (None, Some(4096 * MIB), true, 4092 * MIB),
            (None, Some(65 * MIB), true, 61 * MIB),
            (None, Some(UNLIMITED), true, UNLIMITED),
            (None, Some(UNLIMITED), false, default),
            (None, Some(32 * MIB), false, 28 * MIB),
            (None, Some(32 * MIB), true, 28 * MIB),
            (Some("104857600"), Some(256 * MIB), true, 100 * MIB),
            (Some("not a number"), Some(UNLIMITED), true, UNLIMITED),
        ];
        for (env, cap, own, budget) in cases {
            assert_eq!(budget_under(env, &capped(cap), own), budget, "{env:?} {cap:?} own {own}");
        }
    }

    /// Each budget stays under its cap, and a larger cap never gets a
    /// smaller budget, at the user's own relay as at another.
    #[test]
    fn each_budget_is_under_its_cap_and_grows_with_it() {
        for own in [false, true] {
            let mut last = 0;
            for mib in [1, 4, 16, 63, 64, 65, 128, 1024, 4096] {
                let budget = budget_under(None, &capped(Some(mib * MIB)), own);
                assert!(budget < mib * MIB, "{mib} MiB, own {own}: {budget}");
                assert!(budget >= last, "{mib} MiB, own {own}: {budget} under {last}");
                last = budget;
            }
        }
    }

    /// The user's own relay is a host of a list that the user named, not of
    /// the default deployment; nothing published is nothing taken.
    #[test]
    fn the_own_relay_is_named_and_not_the_default_deployment() {
        let cap = Some(256 * MIB);
        assert_eq!(own_cap(true, "relay.example.org", cap), cap);
        assert_eq!(own_cap(true, "203.0.113.7", cap), cap);
        assert_eq!(own_cap(false, "relay.example.org", cap), None, "the default list");
        assert_eq!(own_cap(true, default_relay_host(), cap), None, "the default host, named");
        let upper = default_relay_host().to_ascii_uppercase();
        assert_eq!(own_cap(true, &upper, cap), None);
        for host in crate::pool::seed() {
            assert_eq!(own_cap(true, host, cap), None, "{host}, of the default pool");
        }
        assert_eq!(own_cap(true, "relay.example.org", None), None, "no cap published");
    }
}
