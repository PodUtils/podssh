//! The two legs of `podssh relay rank` (T-1176, GitHub #401): beside each
//! session to the target, one that dials no target (`?dial=lazy`, as the
//! background rank of Q89). The difference of their upgrades is the target
//! leg, which decided the session in the owner's matrix where the client leg
//! did not; the rest of the time to open is the client leg.
//! The rank is kept for one target; a session to another target is told so.

use std::collections::BTreeMap;

use podssh_relay::rank::{self, Figures};
use podssh_relay::relay::RelayList;

/// The pings of a probe of the client leg: its upgrade is the figure, so one
/// ping is enough.
pub(crate) const CLIENT_PINGS: usize = 1;

/// The two legs of a host, in ms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Two {
    /// The whole session's median less the target leg: this host to the relay.
    pub client: f64,
    /// The relay to the target.
    pub target: f64,
}

/// The two legs of each host that a run measured, by its `HOST:PORT`.
pub(crate) type Legs = BTreeMap<String, Two>;

/// The median of `values`, the lower of the two middle ones for an even
/// count; none for none.
pub(crate) fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len().saturating_sub(1) / 2).copied()
}

/// The two legs from the median open of the whole sessions (`total`) and the
/// upgrades of the sessions that dialed the target (`full`) and of those
/// that dialed none (`lazy`). Only the upgrades differ by the target: the
/// relay answers the one after its dial, the other at once. DNS, TCP and TLS
/// are the same leg to the relay, and a first probe pays their cold costs,
/// so a difference of whole opens said the target leg was 0 where it was not
/// (a live run of 2026-12-09). Never below 0.
pub(crate) fn two(total: Option<f64>, full: &[f64], lazy: &[f64]) -> Option<Two> {
    let target = (median(full)? - median(lazy)?).max(0.0);
    Some(Two { client: (total? - target).max(0.0), target })
}

/// `hosts` in pod-relay's order (by the whole session: the share that failed,
/// then the p50 and the p95), with each run of hosts that the rule cannot
/// tell apart put in the order of their client leg: a tie of the totals goes
/// to the host nearer to this one. A host with no figure of its legs stays
/// after the ones that have one in its tie.
pub(crate) fn order(hosts: Vec<Figures>, legs: &Legs) -> Vec<Figures> {
    let mut out = rank::order(hosts);
    let near = |f: &Figures| legs.get(&f.host).map_or(f64::INFINITY, |t| t.client);
    let tie = |a: &Figures, b: &Figures| !rank::before(a, b) && !rank::before(b, a);
    for i in 1..out.len() {
        let mut j = i;
        while j > 0 && tie(&out[j - 1], &out[j]) && near(&out[j]) < near(&out[j - 1]) {
            out.swap(j - 1, j);
            j -= 1;
        }
    }
    out
}

/// The two legs of a host's line: `, client leg 90 ms, target leg 210 ms`;
/// nothing where they were not measured.
pub(crate) fn words(host: &Figures, legs: &Legs) -> String {
    match legs.get(&host.host) {
        Some(t) => format!(", client leg {:.0} ms, target leg {:.0} ms", t.client, t.target),
        None => String::new(),
    }
}

/// The legs of each host of a rank's JSON object: `client_leg_ms` and
/// `target_leg_ms`, null where they were not measured.
pub(crate) fn add_to_json(doc: &mut serde_json::Value, legs: &Legs) {
    let Some(hosts) = doc["hosts"].as_array_mut() else { return };
    for host in hosts {
        let two = legs.get(host["host"].as_str().unwrap_or_default()).copied();
        host["client_leg_ms"] = serde_json::json!(two.map(|t| t.client));
        host["target_leg_ms"] = serde_json::json!(two.map(|t| t.target));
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
