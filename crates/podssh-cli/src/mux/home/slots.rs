//! At most four dials at once in a home: each dial holds one of four file
//! locks from its start until the login is done. The system frees the lock
//! of a holder that died, so no dead process keeps a place.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pod_core::lock::{FileLock, Mode};

use crate::mux::engine::link::{self, BoxFuture};

/// The dials of a home at once.
pub const MOST: usize = 4;
const STEP: Duration = Duration::from_millis(60);

/// The longest pause before something that ended is started again.
pub const PAUSE_MOST: Duration = Duration::from_secs(30);

/// The pause before the next start after `failures` short runs.
pub fn pause(failures: u32) -> Duration {
    (Duration::from_millis(200) * failures.saturating_mul(failures)).min(PAUSE_MOST)
}

/// The places of a home.
#[derive(Debug, Clone)]
pub struct Slots {
    files: Vec<PathBuf>,
}

/// One place, given back when it drops.
#[derive(Debug)]
pub struct Ticket {
    _lock: Option<FileLock>,
}

impl Slots {
    /// Those of the home at `dir`.
    pub fn of(dir: &Path) -> Slots {
        Slots { files: (1..=MOST).map(|n| dir.join(format!("dial-{n}.lock"))).collect() }
    }

    /// A place now, or none. Where the home takes no lock at all, a dial
    /// goes on without one: a machine that nobody dials helps nobody.
    pub fn try_take(&self) -> Option<Ticket> {
        // Not each process from the first file, as they start together.
        let first = std::process::id() as usize;
        let mut broken = 0;
        for at in 0..self.files.len() {
            match FileLock::try_lock(&self.files[(first + at) % self.files.len()], Mode::Exclusive) {
                Ok(Some(lock)) => return Some(Ticket { _lock: Some(lock) }),
                Ok(None) => {}
                Err(_) => broken += 1,
            }
        }
        (broken == self.files.len()).then_some(Ticket { _lock: None })
    }

    /// A place, waiting as long as it takes; `queued` is called once when
    /// the four others are taken (`dial_queued`).
    pub async fn take(&self, queued: impl FnOnce()) -> Ticket {
        if let Some(ticket) = self.try_take() {
            return ticket;
        }
        queued();
        loop {
            tokio::time::sleep(STEP).await;
            if let Some(ticket) = self.try_take() {
                return ticket;
            }
        }
    }
}

impl link::Slots for Slots {
    fn take(&self) -> BoxFuture<'_, link::Ticket> {
        Box::pin(async { Box::new(self.take(|| {}).await) as link::Ticket })
    }
}
