//! Which leg gives the end of a session and how long to wait for it.
//! A slow road such as a bucket sets its own bound once for the process.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use podssh_relay::reverse::Outcome;
use podssh_relay::session::resume::Note;
use tokio::task::JoinHandle;

use crate::layered::lock;

/// The bound of each road but a slower one's.
const LEG_END: Duration = Duration::from_secs(12);
/// The bound that a road set, in milliseconds; 0 for none.
static SET_MS: AtomicU64 = AtomicU64::new(0);

/// The last leg of each session of this process may take `wait` to end.
pub(crate) fn set(wait: Duration) {
    SET_MS.store(u64::try_from(wait.as_millis()).unwrap_or(u64::MAX), Ordering::SeqCst);
}

/// The bound now.
pub(crate) fn now() -> Duration {
    match SET_MS.load(Ordering::SeqCst) {
        0 => LEG_END,
        ms => Duration::from_millis(ms),
    }
}

type Leg = JoinHandle<Outcome>;
type Slot = Mutex<Option<Leg>>;

/// A spare waits for a greeting. If the active link speaks first, the
/// spare sends no OPEN and its node can wait the whole handshake time.
pub(crate) struct Legs {
    pub active: Slot,
    beside: Slot,
}

impl Legs {
    pub fn new(first: Leg) -> Self {
        Self { active: Mutex::new(Some(first)), beside: Mutex::new(None) }
    }

    /// Where the next handle goes, and the lost leg whose Close can
    /// forbid a resume. Only one attempt runs at a time.
    pub fn opening(&self, moving: bool) -> (&Slot, Option<Leg>) {
        // A new attempt means the last candidate did not take the session.
        lock(&self.beside).take();
        if moving {
            (&self.beside, None)
        } else {
            (&self.active, lock(&self.active).take())
        }
    }

    /// The layer confirms which link took the session after the handshake.
    pub fn note(&self, note: &Note) {
        if matches!(note, Note::Moved { .. } | Note::Resumed { .. })
            && let Some(handle) = lock(&self.beside).take()
        {
            *lock(&self.active) = Some(handle);
        }
    }
}
