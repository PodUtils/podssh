//! The end-to-end channel of the road that this process checks, as `podssh
//! verify-access` reports it (T-1077): the node's key once the channel
//! checked it, and when; or the line and the code of a channel that failed,
//! in the words of `crate::channel::judged`. The command checks its roads
//! one after the other, so one road at a time: each starts with [`clear`].
//! Each other command writes here and reads nothing.

use std::sync::Mutex;
use std::time::Instant;

use podssh_relay::e2e;
use podssh_relay::identity::PublicKey;

/// What the channel of the road told.
struct Peer {
    /// The node's key, as its fingerprint, and when the channel checked it.
    key: Option<(String, Instant)>,
    /// The first failure that says more than a cut: its code and its line.
    failed: Option<(i32, String)>,
}

static PEER: Mutex<Peer> = Mutex::new(Peer { key: None, failed: None });

fn lock() -> std::sync::MutexGuard<'static, Peer> {
    PEER.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A new road: nothing told yet.
pub(crate) fn clear() {
    *lock() = Peer { key: None, failed: None };
}

/// The channel checked the node's `key`, and took it.
pub(crate) fn saw(key: &PublicKey) {
    lock().key = Some((key.to_string(), Instant::now()));
}

/// The channel's end, passed on as it came; a failure that says more than
/// a cut is kept, the first of the road.
pub(crate) fn ended(end: Result<PublicKey, e2e::Error>) -> Result<PublicKey, e2e::Error> {
    if let Err(e) = &end {
        keep(&mut lock().failed, e);
    }
    end
}

/// Keep `e` in `slot` when it says more than a cut, and nothing came first.
fn keep(slot: &mut Option<(i32, String)>, e: &e2e::Error) {
    if let (None, Some((fault, line))) = (&slot, crate::channel::judged(e, None)) {
        *slot = Some((fault.code(), line));
    }
}

/// The node's key that the channel took on this road, and when.
pub(crate) fn key() -> Option<(String, Instant)> {
    lock().key.clone()
}

/// The channel's failure on this road: its code and its line.
pub(crate) fn failed() -> Option<(i32, String)> {
    lock().failed.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refusal of the node is kept with its code; a cut says no more than
    /// the layer, and is not; the first failure of a road stays.
    #[test]
    fn a_refusal_is_kept_and_a_cut_is_not() {
        let mut slot = None;
        keep(&mut slot, &e2e::Error::Cut);
        assert!(slot.is_none());
        keep(&mut slot, &e2e::Error::NodeKey("the node has another key".into()));
        let (code, line) = slot.clone().expect("a refusal of the node's key is kept");
        assert_eq!(code, crate::exitmap::sysexits::EX_NOPERM);
        assert!(line.contains("refused the node: the node has another key"), "{line}");
        keep(&mut slot, &e2e::Error::Tampered);
        assert_eq!(slot.map(|(code, _)| code), Some(crate::exitmap::sysexits::EX_NOPERM), "the first stays");
    }
}
