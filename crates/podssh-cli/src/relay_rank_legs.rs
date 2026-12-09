//! The two legs of `podssh relay rank` (T-1176, GitHub #401): the time to
//! the relay alone, measured by a session that dials no target
//! (`?dial=lazy`, as the background rank of Q89), beside the time of a
//! whole session to the target. Their difference is the target leg, which
//! decided the session in the owner's matrix where the client leg did not.
//! The rank is kept for one target; a session to another target is told so.

use std::collections::BTreeMap;

use podssh_relay::rank::{self, Figures, Probe};
use podssh_relay::relay::RelayList;

/// The pings of a probe of the client leg: its open is the figure, so one
/// ping is enough.
pub(crate) const CLIENT_PINGS: usize = 1;

/// The client leg's p50 of each host, in ms, by the host's `HOST:PORT`.
pub(crate) type ClientLegs = BTreeMap<String, f64>;

/// The p50 of the opens of `probes`, the probes of a host's client leg.
pub(crate) fn client_p50(host: &str, probes: &[Probe]) -> Option<f64> {
    rank::figures(host, probes).open_p50_ms
}

/// The target leg: the whole session's p50 less the client leg's, never
/// below 0 (two medians of different probes can cross).
pub(crate) fn target_leg(total: Option<f64>, client: Option<f64>) -> Option<f64> {
    Some((total? - client?).max(0.0))
}

/// `hosts` in pod-relay's order (by the whole session: the share that failed,
/// then the p50 and the p95), with each run of hosts that the rule cannot
/// tell apart put in the order of their client leg: a tie of the totals goes
/// to the host nearer to this one. A host with no client figure stays after
/// the ones that have one in its tie.
pub(crate) fn order(hosts: Vec<Figures>, client: &ClientLegs) -> Vec<Figures> {
    let mut out = rank::order(hosts);
    let leg = |f: &Figures| client.get(&f.host).copied().unwrap_or(f64::INFINITY);
    let tie = |a: &Figures, b: &Figures| !rank::before(a, b) && !rank::before(b, a);
    for i in 1..out.len() {
        let mut j = i;
        while j > 0 && tie(&out[j - 1], &out[j]) && leg(&out[j]) < leg(&out[j - 1]) {
            out.swap(j - 1, j);
            j -= 1;
        }
    }
    out
}

/// The two legs of a host's line: `, client leg 90 ms, target leg 210 ms`,
/// or the client leg alone where the session did not open.
pub(crate) fn words(host: &Figures, client: &ClientLegs) -> String {
    let near = client.get(&host.host).copied();
    match (near, target_leg(host.open_p50_ms, near)) {
        (Some(c), Some(t)) => format!(", client leg {c:.0} ms, target leg {t:.0} ms"),
        (Some(c), None) => format!(", client leg {c:.0} ms"),
        _ => String::new(),
    }
}

/// The legs of each host of a rank's JSON object: `client_p50_ms` and
/// `target_leg_ms`, null where they were not measured.
pub(crate) fn add_to_json(doc: &mut serde_json::Value, client: &ClientLegs) {
    let Some(hosts) = doc["hosts"].as_array_mut() else { return };
    for host in hosts {
        let name = host["host"].as_str().unwrap_or_default().to_string();
        let near = client.get(&name).copied();
        let total = host["open_p50_ms"].as_f64();
        host["client_p50_ms"] = serde_json::json!(near);
        host["target_leg_ms"] = serde_json::json!(target_leg(total, near));
    }
}

/// The `-v` line of a session to `target` on the default list where the rank
/// that orders it was made for another target: its order is the other
/// target's, and `relay rank --target` measures one for this one. A rank
/// for each target is pod-relay's, asked of podcrates.
pub(crate) fn target_note(relays: &RelayList, target: &str) -> Option<String> {
    if relays.explicit || podssh_relay::rank_list::order_now(&relays.primary().host) != "rank" {
        return None;
    }
    note_for(target, &rank::load()?.target)
}

/// The words of [`target_note`] once a rank orders the list.
fn note_for(target: &str, ranked: &str) -> Option<String> {
    if ranked.is_empty() || ranked.eq_ignore_ascii_case(target) {
        return None;
    }
    Some(format!(
        "the relay hosts are in the order of a rank made for {ranked}, not for {target}; \
         podssh relay rank --target {target} makes one for it"
    ))
}

#[cfg(test)]
#[path = "relay_rank_legs_tests.rs"]
mod tests;
