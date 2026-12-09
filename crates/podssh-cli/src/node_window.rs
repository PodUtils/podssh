//! The end of a node's `409` window (T-1193, GitHub #409): a node run by hand
//! that never came online and meets the relay's `409` ends `first_conflict`
//! after the first one. The crate's loop (`pod_relay::reverse::node`) says
//! "connecting again, for N s more" and then sleeps its backoff, up to 45 s,
//! with no bound by the time left; until the crate bounds it, this stop
//! (given to `reverse::run` beside the upgrade's) resolves at the deadline,
//! and [`end`] gives that end as the crate's `Exit::NameInUse`, not as a stop.
//! A service keeps the crate's wait (T-1154), and so does a node that was
//! online once: its `409` is a lost socket's, bounded by `rejoin` (T-261).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use podssh_relay::reverse::Exit;
use tokio::sync::Notify;

use crate::node_conflict::RunKind;

/// What the pair's road's lines have said so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Road {
    /// When the first `409` of the present run of them came.
    pub first_409: Option<Instant>,
    /// The road was online at some time of this process.
    pub was_online: bool,
}

/// The time left of the window at `now`; none while no deadline stands: a
/// service, a road that was online, or no `409` yet.
pub(crate) fn left(kind: RunKind, window: Duration, road: Road, now: Instant) -> Option<Duration> {
    if kind == RunKind::Service || road.was_online {
        return None;
    }
    road.first_409.map(|at| window.saturating_sub(now.saturating_duration_since(at)))
}

static ROAD: Mutex<Road> = Mutex::new(Road { first_409: None, was_online: false });
static CHANGED: Notify = Notify::const_new();
static EXPIRED: AtomicBool = AtomicBool::new(false);

fn road() -> MutexGuard<'static, Road> {
    // A thread that panicked with the lock leaves the facts as they were.
    ROAD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What a line of the pair's road changed: the first `409` (none once the
/// road is online) and whether it is online (`node_health::pair_say`).
pub(crate) fn note(first_409: Option<Instant>, online: bool) {
    let mut now = road();
    let next = Road { first_409, was_online: now.was_online || online };
    if *now != next {
        *now = next;
        CHANGED.notify_waiters();
    }
}

/// Resolves at the deadline of the window; never for a run that has none.
async fn expired(kind: RunKind, window: Duration) {
    loop {
        // Registered before the facts are read: a change in between wakes it.
        let changed = CHANGED.notified();
        tokio::pin!(changed);
        changed.as_mut().enable();
        let facts = *road();
        match left(kind, window, facts, Instant::now()) {
            None => changed.await,
            Some(rest) if rest.is_zero() => {
                EXPIRED.store(true, Ordering::SeqCst);
                return;
            }
            Some(rest) => {
                tokio::select! {
                    () = changed => {}
                    () = tokio::time::sleep(rest) => {}
                }
            }
        }
    }
}

/// The stop of the pair's road of a node: the upgrade's (`node_upgrade::stop`),
/// or the end of the `409` window of a node in a terminal.
pub(crate) async fn stop() {
    let (kind, window) = (RunKind::of_process(), podssh_relay::reverse::settings().first_conflict);
    tokio::select! {
        () = crate::node_upgrade::stop() => {}
        () = expired(kind, window) => {}
    }
}

/// `exit` of the pair's road, with the window's end told as `NameInUse`.
pub(crate) fn end(exit: Exit) -> Exit {
    match exit {
        Exit::Stopped if EXPIRED.load(Ordering::SeqCst) => Exit::NameInUse,
        other => other,
    }
}

#[cfg(test)]
#[path = "node_window_tests.rs"]
mod tests;
