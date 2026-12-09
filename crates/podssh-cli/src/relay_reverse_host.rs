//! A relay host that does not serve the reverse road (T-1160, GitHub #394):
//! `POST /v1/pair` there answers `503` with `reverse: unavailable`, which
//! `pod-relay` keeps as `PairError::NotIssued`. This turns that answer into
//! one line that says what the host lacks and where to go, with exit 69.
//! No `/health` is asked first: a run makes one outbound connection (rule 2
//! of `AGENTS.md`), so the relay's own answer is the check.

use podssh_relay::pair::PairError;

use crate::exitmap::Fault;
use crate::relay_settings::Refusal;

/// The words of the relay's `503` body that name the missing road.
const WORDS: &str = "reverse: unavailable";

/// Whether `e` is the `503` of a host with no reverse road.
pub(crate) fn not_served(e: &PairError) -> bool {
    matches!(e, PairError::NotIssued { detail } if detail.contains(WORDS))
}

/// The line for `host`. It names no other host: the list of relay hosts is
/// pod-services' data, and `relay status` reads each one's `/health`.
pub(crate) fn line(host: &str) -> String {
    format!(
        "{host} does not serve the reverse road (pairs and nodes); use a relay host whose /health says \
         reverse.enabled (podssh relay status shows it)"
    )
}

/// The refusal of a pairing call that failed at `host`: the line above for a
/// host with no reverse road (69), else the call's own words and code.
pub(crate) fn refusal_at(e: &PairError, host: &str) -> Refusal {
    match not_served(e) {
        true => Refusal { message: line(host), code: Fault::RelayUnreachable.code() },
        false => crate::pairs::refusal(e),
    }
}

/// What `relay status` adds to a host's line, from its `/health`: whether
/// pairs are made there. The crate's line already says "its reverse road is
/// off", so only the pairs follow it.
pub(crate) fn status_words(reverse: Option<bool>) -> &'static str {
    match reverse {
        Some(true) => "; reverse road on, pairs: yes",
        Some(false) => "; pairs: no",
        None => "",
    }
}

#[cfg(test)]
#[path = "relay_reverse_host_tests.rs"]
mod tests;
