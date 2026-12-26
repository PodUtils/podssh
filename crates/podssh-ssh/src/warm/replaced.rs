//! The open sessions that are not as a new one would be ([`Open::kind`]).

use super::*;

/// Close the open channels that are not of `kind`, for others in their
/// place, unless somebody waits or none could be opened now.
pub(super) fn replaced<O: Open>(shared: &Shared<O>, kind: u32) {
    let mut state = shared.lock();
    if !state.waiters.is_empty() || state.quiet.is_some_and(|until| Instant::now() < until) {
        return;
    }
    let (keep, old) = std::mem::take(&mut state.spares).into_iter().partition(|(k, _)| *k == kind);
    state.spares = keep;
    let old: VecDeque<Kinded<O::Channel>> = old;
    if !old.is_empty() {
        // The server may count them a moment longer.
        state.ended = Some(Instant::now());
    }
    drop(state);
    old.into_iter().for_each(|(_, channel)| O::close(channel));
}
