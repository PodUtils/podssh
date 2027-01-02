//! How long a copy waits for its way after a break (T-1309). The limit is a
//! time with no new byte, not a count of tries: five tries are over in half a
//! minute, and a line can be away for some. `--retry-for` sets it for `cp`,
//! `mv` and `scp`; a copy of `edit`, `job` and `sftp` keeps the count, as a
//! person waits there.

use std::sync::Mutex;
use std::time::Duration;

use tokio::time::Instant;

use super::resume::TRIES;
use super::transfer::Failed;
use crate::exitmap::Fault;

/// The time of a run that names none.
pub const DEFAULT: Duration = Duration::from_secs(300);

/// The longest wait between two tries: a line that is back is soon found.
const LONGEST: Duration = Duration::from_secs(10);

static LIMIT: Mutex<Option<Duration>> = Mutex::new(None);

/// The run's time; `None` counts [`TRIES`] instead.
pub(super) fn set(limit: Option<Duration>) {
    *LIMIT.lock().unwrap_or_else(|e| e.into_inner()) = limit;
}

/// One more try: how long to wait before it, and which one it is.
pub(super) struct Try {
    pub pause: Duration,
    /// "try 3, for 4:40 more", or "3 of 5".
    pub said: String,
}

#[derive(Debug)]
pub(super) struct Patience {
    limit: Option<Duration>,
    tries: u32,
    /// The first break since a byte moved.
    since: Option<Instant>,
}

impl Patience {
    pub(super) fn new() -> Patience {
        Patience::of(*LIMIT.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn of(limit: Option<Duration>) -> Patience {
        Patience { limit, tries: 0, since: None }
    }

    /// A byte moved: the time and the count begin again.
    pub(super) fn moved(&mut self) {
        (self.tries, self.since) = (0, None);
    }

    /// Whether a try since then moved none.
    pub(super) fn waits(&self) -> bool {
        self.tries > 0
    }

    /// The next try, or none when the time or the count is over.
    pub(super) fn next(&mut self) -> Option<Try> {
        self.tries += 1;
        let pause = podssh_relay::open::backoff(self.tries.min(TRIES)).min(LONGEST);
        let Some(limit) = self.limit else {
            let said = format!("{} of {TRIES}", self.tries);
            return (self.tries <= TRIES).then_some(Try { pause, said });
        };
        let waited = self.since.get_or_insert_with(Instant::now).elapsed();
        let left = limit.checked_sub(waited).filter(|left| !left.is_zero())?;
        let secs = left.as_secs();
        Some(Try {
            pause: pause.min(left),
            said: format!("try {}, for {}:{:02} more", self.tries, secs / 60, secs % 60),
        })
    }

    /// The failure of a copy whose way did not come back: with a time as the
    /// limit it is no fault of the copy, and the same command goes on (75).
    pub(super) fn over(&self, mut failed: Failed) -> Failed {
        if let Some(limit) = self.limit {
            failed.fault = Fault::TimedOut;
            failed.message.push_str(&format!("; no new byte in {}", super::words::limit(limit)));
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line that is away for less than the limit is waited for, whatever the
    /// count of tries; a byte that moved begins the time again.
    #[tokio::test(start_paused = true)]
    async fn the_limit_is_a_time_with_no_new_byte() {
        let mut way = Patience::of(Some(Duration::from_secs(120)));
        let began = Instant::now();
        let mut tries = 0;
        while let Some(next) = way.next() {
            assert!(next.pause <= LONGEST);
            tokio::time::sleep(next.pause).await;
            tries += 1;
        }
        assert!(tries > TRIES, "{tries}");
        assert_eq!(began.elapsed().as_secs(), 120);
        assert_eq!(way.over(Failed::new(Fault::SessionFault, "gone".into())).fault, Fault::TimedOut);
        way.moved();
        assert!(way.next().is_some());
        // With no time, as `edit` has it: the count, and the fault stays.
        let mut counted = Patience::of(None);
        assert_eq!((0..9).filter(|_| counted.next().is_some()).count(), TRIES as usize);
        assert_eq!(counted.over(Failed::new(Fault::SessionFault, "x".into())).fault, Fault::SessionFault);
    }
}
