//! The two legs of `podssh relay rank` (T-1176, GitHub #401): beside each
//! session to the target, one that dials no target (`?dial=lazy`, as the
//! background rank of Q89). The target leg is what the target adds to the
//! time to its first byte, round by round; the client leg is the rest. Their
//! medians, and the order by them, are pod-relay's (`rank::legs`,
//! `rank::order`); this module makes each round and says the legs. A rank is
//! kept for each target; a session whose order is another target's is told.

use podssh_relay::rank::{Figures, Order, Round};
use podssh_relay::relay::RelayList;

/// The pings of a probe of the client leg: its upgrade is the figure, so one
/// ping is enough.
pub(crate) const CLIENT_PINGS: usize = 1;

/// One round of a host, in ms: of the session to the target, its connect and
/// TLS (`pre`) and its time from the connect to the target's first byte
/// (`first`); the relay's own answer is the faster of the two upgrades, that
/// of the session beside it with no dial (`lazy_up`) and its own (`full_up`).
/// On some hosts the one with no dial is the slower, and the client leg
/// passed the time to open (T-1215).
pub(crate) fn round_of(pre: f64, first: f64, lazy_up: f64, full_up: f64) -> Round {
    Round { pre_ms: pre, first_ms: first, up_ms: lazy_up.min(full_up) }
}

/// The two legs of a host's line: `, client leg 90 ms, target leg 210 ms`;
/// nothing where they were not measured.
pub(crate) fn words(host: &Figures) -> String {
    match (host.client_leg_ms, host.target_leg_ms) {
        (Some(client), Some(target)) => format!(", client leg {client:.0} ms, target leg {target:.0} ms"),
        _ => String::new(),
    }
}

/// The figure that orders `made`, as the manual says: the two legs where each
/// host that opened has both, else the median time to open. pod-relay's word
/// is the legs' alone, so a rank with no legs (a target that does not speak
/// first, the background rank) is not said to be by the client leg (T-1281).
pub(crate) fn basis_word(made: &podssh_relay::rank::Entry) -> String {
    let opened = || made.hosts.iter().filter(|h| h.opened > 0);
    let both = opened().all(|h| h.client_leg_ms.is_some() && h.target_leg_ms.is_some());
    match both && opened().next().is_some() {
        true => made.basis().word().to_string(),
        false => "median time to open".to_string(),
    }
}

/// Each host of a rank's JSON object with `client_leg_ms` and
/// `target_leg_ms`: the cache leaves out a leg that was not measured, and a
/// reader of `--json` finds null there, as before.
pub(crate) fn null_legs(doc: &mut serde_json::Value) {
    let Some(hosts) = doc["hosts"].as_array_mut() else { return };
    for host in hosts {
        let Some(each) = host.as_object_mut() else { continue };
        for key in ["client_leg_ms", "target_leg_ms"] {
            each.entry(key).or_insert(serde_json::Value::Null);
        }
    }
}

/// The `-v` line of a session to `target` on the default list whose order
/// is of a rank made for another target: whose it is, and how to make one
/// for this target. pod-relay's own note of it is not said (`send_notes`):
/// this one names both targets.
pub(crate) fn target_note(relays: &RelayList, target: &str) -> Option<String> {
    if relays.explicit || !podssh_relay::rank_list::enabled() {
        return None;
    }
    let kept = podssh_relay::rank::load()?;
    let egress = podssh_relay::rank_list::egress_for(&relays.primary().host);
    match crate::relay_rank::ordering(&kept, target, &egress, crate::pairs::now_ms())? {
        (Order::Other, ranked, _) => note_for(target, &ranked),
        (Order::Own, ..) => None,
    }
}

/// The words of [`target_note`] once a rank of `ranked` orders the list.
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
