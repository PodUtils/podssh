//! How an open channel comes to a client that waits.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::{live, Given, Kinded, Open, Shared};

/// A new channel, for the first client that still waits, else kept, where
/// no more are open ahead than were asked for: many clients that go at once
/// would leave the server's limit used up by sessions of nobody.
pub(super) fn deliver<O: Open>(shared: &Arc<Shared<O>>, channel: Kinded<O::Channel>) {
    let mut state = shared.lock();
    if state.over.is_some() {
        drop(state);
        return O::close(channel.1);
    }
    state.again = None;
    state.spares.push_back(channel);
    drop(state);
    hand_out(shared);
    while let Some(more) = shared.above(shared.ahead.load(Ordering::Relaxed)) {
        O::close(more);
    }
}

/// Each open channel to a client that waits, in their order.
pub(super) fn hand_out<O: Open>(shared: &Arc<Shared<O>>) {
    loop {
        let (waiter, channel) = {
            let mut state = shared.lock();
            state.waiters.retain(|w| !w.give.is_closed());
            if state.waiters.is_empty() {
                return;
            }
            let Some(channel) = live(&mut state.spares, O::poll_closed) else { return };
            let Some(waiter) = state.waiters.pop_front() else { return };
            state.held += 1;
            (waiter, channel)
        };
        // A client that went at this moment: `Given` puts the channel back.
        let _ = waiter.give.send(Ok(Given { channel: Some(channel), shared: shared.clone() }));
    }
}
