//! What an owner of several pools asks of each, as the demand grows and
//! falls: more or fewer sessions ahead, one that is open now, and the end of
//! a pool that nobody uses.

use std::sync::atomic::Ordering;

use super::{live, Open, Place, Sessions, Shared, AHEAD_MOST};

impl<O: Open> Shared<O> {
    pub(super) fn above(&self, most: usize) -> Option<O::Channel> {
        let mut state = self.lock();
        (state.spares.len() > most).then(|| state.spares.pop_back()).flatten().map(|(_, channel)| channel)
    }
}

impl<O: Open> Sessions<O> {
    /// Keep `ahead` sessions open from now on; those above it close.
    pub fn set_ahead(&self, ahead: usize) {
        let ahead = ahead.min(AHEAD_MOST);
        let more = self.shared.ahead.swap(ahead, Ordering::Relaxed) > ahead;
        while let Some(spare) = more.then(|| self.shared.above(ahead)).flatten() {
            O::close(spare);
        }
        self.shared.look.notify_one();
    }

    /// A session that is open now, with no wait and no place in the line.
    pub fn spare(&self) -> Option<(O::Channel, Place<O>)> {
        let mut state = self.shared.lock();
        if state.over.is_some() {
            return None;
        }
        let (_, channel) = live(&mut state.spares, O::poll_closed)?;
        state.held += 1;
        drop(state);
        self.shared.look.notify_one();
        Some((channel, Place(self.shared.clone())))
    }

    /// No session comes any more, but only where nobody has one or waits:
    /// whether that is so.
    pub fn end_unused(&self, why: &str) -> bool {
        let mut state = self.shared.lock();
        let unused = state.held == 0 && state.waiters.iter().all(|w| w.give.is_closed());
        if unused {
            state.over.get_or_insert_with(|| why.to_string());
        }
        drop(state);
        self.shared.look.notify_one();
        if unused {
            self.shared.done.notify_waiters();
        }
        unused
    }
}
