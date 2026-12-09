//! The two legs of `podssh relay rank` (T-1176, GitHub #401): beside each
//! session to the target, one that dials no target (`?dial=lazy`, as the
//! background rank of Q89). The target leg is what the target adds to the
//! time to its first byte, round by round; the client leg is the rest. It decided the session in the owner's matrix where
//! the client leg did not. The rank is kept for one target; a session to
//! another target is told so.

use std::collections::BTreeMap;

use podssh_relay::rank::{self, Figures};
use podssh_relay::relay::RelayList;

/// The pings of a probe of the client leg: its upgrade is the figure, so one
/// ping is enough.
pub(crate) const CLIENT_PINGS: usize = 1;

/// The two legs of a host, in ms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Two {
    /// The time to open a session that dials no target: this host to the
    /// relay.
    pub client: f64,
    /// What the target adds to the time to its first byte: the relay to the
    /// target and back.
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

/// One round of a host: of the session to the target, its connect and TLS
/// (`pre`) and its time from the connect to the target's first byte
/// (`first`); of the session beside it that dialed no target, its upgrade
/// (`up`), the relay's answer with no dial. All in ms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Round {
    pub pre: f64,
    pub first: f64,
    pub up: f64,
}

impl Round {
    /// A round from both upgrades: the relay's own answer is at most the
    /// faster of the two. On some hosts the one with no dial is the slower,
    /// and the client leg passed the time to open (T-1215).
    pub(crate) fn of(pre: f64, first: f64, lazy_up: f64, full_up: f64) -> Round {
        Round { pre, first, up: lazy_up.min(full_up) }
    }
}

/// The two legs from a host's rounds, each the median of its rounds. The
/// first byte holds the relay's dial of the target wherever the relay
/// answers its upgrade; a live run of 2026-12-09 found relays that answer
/// it before the dial ends, so that a difference of the upgrades said 0
/// for a target an ocean away. Only what follows each session's own TLS is
/// compared: the second of two connections to a host opens faster (a warm
/// path through the proxy and the relay's edge), by 60 to 200 ms in that
/// run, so the whole opens of two sessions do not compare. The client leg
/// is the connect and TLS of the one and the upgrade of the other. Never
/// below 0.
pub(crate) fn two(rounds: &[Round]) -> Option<Two> {
    let client: Vec<f64> = rounds.iter().map(|r| r.pre + r.up).collect();
    let target: Vec<f64> = rounds.iter().map(|r| r.first - r.pre - r.up).collect();
    Some(Two { client: median(&client)?, target: median(&target)?.max(0.0) })
}

/// `hosts` in the order of the manual: the share of probes that failed,
/// then the median time to open, then its p95; a run of hosts whose medians
/// are each within the tie (50 ms or 10 %) of the run's fastest goes in the
/// order of their client leg, so that a tie goes to the host nearer to this
/// one. Each run is measured from its fastest host, which keeps the order
/// transitive: pod-relay's `rank::order` and a tie-break of neighbours let a
/// chain of ties put a host 60 ms and 25 % faster behind slower ones (T-1216).
/// A host with no figure of its legs stays after those that have one in its run.
pub(crate) fn order(mut hosts: Vec<Figures>, legs: &Legs) -> Vec<Figures> {
    let later = |v: Option<f64>| v.unwrap_or(f64::INFINITY);
    hosts.sort_by(|a, b| {
        a.failed_share()
            .total_cmp(&b.failed_share())
            .then(later(a.open_p50_ms).total_cmp(&later(b.open_p50_ms)))
            .then(later(a.open_p95_ms).total_cmp(&later(b.open_p95_ms)))
    });
    let near = |f: &Figures| legs.get(&f.host).map_or(f64::INFINITY, |t| t.client);
    let mut i = 0;
    while i < hosts.len() {
        let mut j = i + 1;
        while j < hosts.len() && tied(&hosts[i], &hosts[j]) {
            j += 1;
        }
        // A stable sort: hosts of one client leg, or of none, keep their order.
        hosts[i..j].sort_by(|a, b| near(a).total_cmp(&near(b)));
        i = j;
    }
    hosts
}

/// Whether `b` is in the run of `a`, the run's fastest: the same share that
/// failed, and a median within the tie of `a`'s, as pod-relay's rule says.
fn tied(a: &Figures, b: &Figures) -> bool {
    if (a.failed_share() - b.failed_share()).abs() > f64::EPSILON {
        return false;
    }
    match (a.open_p50_ms, b.open_p50_ms) {
        (Some(a), Some(b)) => (a - b).abs() < rank::TIE_MS.max(rank::TIE_SHARE * a.max(b)),
        _ => false,
    }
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
