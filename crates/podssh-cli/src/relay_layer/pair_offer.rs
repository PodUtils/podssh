//! What a pair's relay published for the reverse road (`limits` of its
//! `/relays.json`): how much it holds for a slow receiver, and its cap of a
//! session. Each end of the resumable layer keeps that much in flight, so a
//! stream is as fast as its path and not 768 KiB for each round trip.
//!
//! The document is read before the first socket at the relay, never beside
//! it, at most once a day for each host, as the offer of the layer is
//! (`super`), and never from the default relay, which the user did not name:
//! there only what a session of the forward road left in the cache counts.
//! With nothing read, each stream keeps the window that every relay holds.

use std::sync::atomic::{AtomicU32, Ordering};

use podssh_relay::pair::OperatorPart;
use podssh_relay::relay::{reverse_cap, reverse_move_bytes, reverse_queue, reverse_window, Relay};
use podssh_relay::reverse::{OperatorConfig, Wire};
use podssh_relay::session::resume::Next;
use podssh_relay::session::Settings;
use podssh_ws::Trust;
use tokio::time::Instant;

/// Whether a run may read the document of `host` for a pair: a host of the
/// default deployment is none that the user named.
fn asks(host: &str) -> bool {
    !podssh_relay::open::offline() && !podssh_relay::relay::default_deployment(host)
}

/// Read what `relay` offers, unless a read of the last day is kept. A
/// failure says nothing: the session goes on with the window of every relay.
/// It gives the time from which the caller's own connection counts.
pub(crate) async fn read(relay: &Relay, trust: &Trust) -> Instant {
    if asks(&relay.host) && podssh_relay::forward_layer::kept::kept_now(relay).is_none() {
        // On the heap: the future holds a TLS connection.
        let _ = Box::pin(crate::relay_layer::unasked(relay, trust)).await;
    }
    let ctx = podssh_relay::context::process();
    let window = reverse_window(reverse_queue(&ctx, relay), reverse_cap(&ctx, relay));
    WINDOW.store(u32::try_from(window).unwrap_or(u32::MAX), Ordering::Relaxed);
    Instant::now()
}

/// The link after a move: over the pair's one relay again, so it goes on with
/// the pace of the link before.
pub(crate) fn same<L>(next: Next<L>, moving: bool) -> Next<L> {
    match next {
        Next::Link(link) if moving => Next::SameRelay(link),
        next => next,
    }
}

/// The layer's window at the relay that [`read`] looked at last.
static WINDOW: AtomicU32 = AtomicU32::new(0);

/// The cap of an SSH window on the pair's road (T-662): the layer's window
/// there, so that SSH's own window does not hold a stream under what the
/// layer carries. In a run with pairs at several relays it is the last
/// one's: the layer bounds what waits at each relay, whatever SSH allows.
pub(crate) fn ssh_cap() -> u32 {
    WINDOW.load(Ordering::Relaxed).max(podssh_ssh::pace::Road::Pair.cap())
}

/// [`read`] for the relay of `part`, where the session has a pair.
pub(crate) async fn read_of(part: Option<&OperatorPart>, trust: &Trust) {
    if let Some(part) = part {
        read(&part.relay, trust).await;
    }
}

/// `settings` of a client whose links are the legs of `config`: a relay's,
/// or a carrier's, which publishes nothing.
pub(crate) fn of_legs(settings: Settings, config: &OperatorConfig<'_>) -> Settings {
    match config.wire {
        Wire::Carrier(_) => settings,
        _ => fitted(settings, config.relay),
    }
}

/// `settings` of a client that races `pair`'s road with others. A link at the
/// relay of a net's `member` may hold less than the pair's: the window is
/// then that of every relay. With no pair, no relay bounds a link.
pub(crate) fn of_roads(settings: Settings, pair: Option<&OperatorConfig<'_>>, member: bool) -> Settings {
    match pair {
        Some(pair) if !member => of_legs(settings, pair),
        Some(_) => settings,
        None => settings.off_the_pair(),
    }
}

/// `settings` of a client whose links all go to `relay`: the window that it
/// published, and the move under its cap.
pub(crate) fn fitted(settings: Settings, relay: &Relay) -> Settings {
    let ctx = podssh_relay::context::process();
    fitted_to(settings, reverse_queue(&ctx, relay), reverse_cap(&ctx, relay))
}

/// [`fitted`] for a relay that published `queue` and `cap`.
fn fitted_to(settings: Settings, queue: Option<u64>, cap: Option<u64>) -> Settings {
    let settings = match queue {
        Some(_) if !settings.has_own_window() => settings.with_pair_window(reverse_window(queue, cap)),
        _ => settings,
    };
    match cap {
        Some(cap) if cap > 0 => Settings { move_bytes: reverse_move_bytes(Some(cap)), ..settings },
        _ => settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use podssh_relay::relay::UNLIMITED;

    const MIB: u64 = 1 << 20;

    /// A pair reads the document of a relay that the user named, and none of
    /// the default deployment.
    #[test]
    fn only_a_relay_that_the_user_named_is_asked() {
        assert!(asks("relay.example.org"));
        assert!(!asks(podssh_relay::relay::default_relay_host()));
        for host in podssh_relay::pool::seed() {
            assert!(!asks(host), "{host}");
        }
    }

    /// One rule for what a relay published: the window is three quarters of
    /// its queue, under an eighth of its cap, and the move is under the cap;
    /// nothing published changes nothing.
    #[test]
    fn a_client_follows_what_the_relay_published() {
        let given = crate::layered::settings();
        for (queue, cap, window, moves) in [
            (None, None, given.pair_window, given.move_bytes),
            (Some(8 * MIB), None, 6 << 20, given.move_bytes),
            (Some(8 * MIB), Some(UNLIMITED), 6 << 20, 0),
            (Some(8 * MIB), Some(16 * MIB), 2 << 20, 12 * MIB),
            (Some(MIB), None, given.pair_window, given.move_bytes),
            (None, Some(UNLIMITED), given.pair_window, 0),
        ] {
            let fitted = fitted_to(given, queue, cap);
            assert_eq!((fitted.pair_window, fitted.move_bytes), (window, moves), "{queue:?} {cap:?}");
            assert_eq!(fitted.window, Some(window), "{queue:?} {cap:?}");
            assert!(fitted.replay_capacity >= window, "{queue:?} {cap:?}: the replay holds the window");
        }
    }
}
