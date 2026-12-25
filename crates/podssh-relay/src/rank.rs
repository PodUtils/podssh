//! The rank of the relay hosts as measured from this host (T-606):
//! `pod-relay` of PodUtils/podcrates (T-684), kept in podssh's cache.

pub use pod_relay::rank::*;
use pod_relay::rank_store;

/// The rank of the cache, when one is kept.
pub fn load() -> Option<Rank> {
    pod_relay::rank::load(&crate::context::cache())
}

/// Change the rank of the cache under the lock of its file, so that no
/// session loses the change of another. It can wait 2 s for the lock: a task
/// calls it on a thread that may block.
pub fn update(change: impl FnOnce(&mut Rank)) -> Result<(), String> {
    let wait = rank_store::Wait::Up(rank_store::LOCK_WAIT);
    rank_store::update(&crate::context::cache(), wait, change).map(|_| ())
}

/// Forget the rank of the cache; why it was kept, when it was.
pub fn forget() -> Result<(), String> {
    pod_relay::rank::forget(&crate::context::cache())
}
