//! The opener of the session channels: the one future that opens them for the
//! clients that wait and ahead of the next ones, and what each answer of the
//! server means for them.

use std::future::Future;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use futures_util::stream::{FuturesUnordered, StreamExt};
use tokio::time::Instant;

use super::kinds::replaced;
use super::{end, live, Given, Kinded, NotOpened, Open, Shared, PROBE, QUIET, SETTLE};

/// The first pause before an open is asked again within [`SETTLE`]; each
/// next one doubles, up to the most.
const AGAIN: Duration = Duration::from_millis(5);
const AGAIN_MOST: Duration = Duration::from_millis(160);

/// How often, and how far apart, the connection is asked whether it ended
/// once a channel that nobody used closed.
const ENDED_ASKS: u32 = 10;
const ENDED_STEP: Duration = Duration::from_millis(10);
/// The opener: as many opens under way as clients wait and spares lack,
/// within the server's limit.
pub(super) async fn run<O: Open>(opener: O, shared: Arc<Shared<O>>) {
    let mut opening = FuturesUnordered::new();
    let mut probed = Instant::now();
    // A channel that closed can be the connection's end, which russh says a
    // moment later: it is asked a few times then, and at no other time.
    let mut asks = 0;
    loop {
        // One that came back from a client that gave up.
        hand_out(&shared);
        let now = Instant::now();
        let mut wake = None;
        if asks > 0 {
            if opener.ended() {
                return end(&shared, "the connection ended");
            }
            asks -= 1;
            wake = Some(now + ENDED_STEP);
        }
        let kind = opener.kind();
        replaced(&shared, kind);
        let start = {
            let mut state = shared.lock();
            if state.over.is_some() {
                return;
            }
            if let Some(at) = state.raise(now) {
                wake = Some(wake.map_or(at, |wake: Instant| wake.min(at)));
            }
            let ahead = match state.quiet {
                Some(until) if now < until => {
                    wake = Some(wake.map_or(until, |wake: Instant| wake.min(until)));
                    0
                }
                _ => shared.ahead.load(Ordering::Relaxed),
            };
            let wanted = (state.waiters.len() + ahead).saturating_sub(state.spares.len() + opening.len());
            let open = state.held + state.spares.len() + opening.len();
            let mut room = state.most.map_or(usize::MAX, |most| most.saturating_sub(open));
            // One that takes a refusal for its answer gets the server's own.
            let now_or_never = state.waiters.iter().filter(|w| w.now).count();
            room = room.max(now_or_never.saturating_sub(opening.len()));
            // At the limit with somebody waiting: one try above it now and
            // then.
            if room == 0 && !state.waiters.is_empty() && opening.is_empty() {
                if now >= probed + PROBE {
                    room = 1;
                } else {
                    let at = probed + PROBE;
                    wake = Some(wake.map_or(at, |wake: Instant| wake.min(at)));
                }
            }
            match state.again {
                Some((at, _)) if now < at => {
                    wake = Some(wake.map_or(at, |wake: Instant| wake.min(at)));
                    0
                }
                _ => wanted.min(room),
            }
        };
        for _ in 0..start {
            let open = opener.open();
            opening.push(async move { open.await.map(|channel| (kind, channel)) });
        }
        tokio::select! {
            Some(outcome) = opening.next(), if !opening.is_empty() => match outcome {
                Ok(channel) => deliver(&shared, channel),
                Err(NotOpened::Ended(why)) => return end(&shared, &why),
                Err(NotOpened::Refused(why)) => {
                    probed = Instant::now();
                    refused(&shared, why, opening.len());
                }
            },
            () = shared.look.notified() => {}
            () = until(wake) => {}
            () = one_closed(&shared) => {
                asks = ENDED_ASKS;
            }
        }
    }
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Until the server closed one of the open channels, which then goes.
fn one_closed<O: Open>(shared: &Shared<O>) -> impl Future<Output = ()> + '_ {
    std::future::poll_fn(move |cx| {
        let mut state = shared.lock();
        let before = state.spares.len();
        state.spares.retain_mut(|(_, channel)| O::poll_closed(channel, cx).is_pending());
        match state.spares.len() < before {
            true => Poll::Ready(()),
            false => Poll::Pending,
        }
    })
}

/// A new channel, for the first client that still waits, else kept.
fn deliver<O: Open>(shared: &Arc<Shared<O>>, channel: Kinded<O::Channel>) {
    let mut state = shared.lock();
    state.again = None;
    state.spares.push_back(channel);
    drop(state);
    hand_out(shared);
}

/// Each open channel to a client that waits, in their order.
fn hand_out<O: Open>(shared: &Arc<Shared<O>>) {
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

/// The server refused an open; `opening` more are under way.
fn refused<O: Open>(shared: &Arc<Shared<O>>, why: String, opening: usize) {
    let waiter = {
        let mut state = shared.lock();
        let now = Instant::now();
        if state.ended.is_some_and(|at| now < at + SETTLE) {
            let pause = state.again.map_or(AGAIN, |(_, pause)| (pause * 2).min(AGAIN_MOST));
            state.again = Some((now + pause, pause));
            return;
        }
        let open = state.held + state.spares.len();
        if open > 0 {
            // Those that ended there and are still held here make it look
            // higher.
            state.most = Some(state.most.map_or(open, |most| most.min(open)));
            state.above = None;
            // The opens that are still under way may serve the others.
            let now_or_never = state.waiters.iter().filter(|w| w.now).count();
            let last = state.waiters.iter().rposition(|w| w.now).filter(|_| now_or_never > opening);
            last.and_then(|at| state.waiters.remove(at))
        } else {
            state.quiet = Some(now + QUIET);
            state.waiters.pop_front()
        }
    };
    if let Some(waiter) = waiter {
        let _ = waiter.give.send(Err(NotOpened::Refused(why)));
    }
}
