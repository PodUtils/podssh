//! The keys' file read again at a refused key (T-1189). sshd reads
//! `authorized_keys` for each connection; serve reads it at the start and at
//! SIGHUP, so a key added later was refused with no hint. Now a key that no
//! line lists makes serve look at the file's modification time: when it
//! changed since the last read, the file is read again, once a second at
//! most, as a SIGHUP reads it. A file that did not change is not read.
//! Sessions run at once, so one lock holds the clock and the time seen, and
//! a session that finds it taken is refused as before (the next one reads).

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use podssh_ssh::server::Keys;

use crate::serve_keys::Sources;

/// The least time between two reads that a refused key asks for.
const EVERY: Duration = Duration::from_secs(1);

/// When the file was last looked at, and the time it showed.
struct Seen {
    at: Option<Instant>,
    time: Option<SystemTime>,
}

/// The newest modification time of `files`, none when no file has one.
fn newest(files: &[PathBuf]) -> Option<SystemTime> {
    files.iter().filter_map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok()).max()
}

/// The check of one refused key: `read` runs when at least [`EVERY`] has
/// passed since the last look and the files' time is not the one seen. A
/// time taken at the start is the baseline; a read that fails keeps the
/// time, so that the same broken file is not read at each refusal.
pub(crate) struct Watch {
    files: Vec<PathBuf>,
    seen: Mutex<Seen>,
}

impl Watch {
    /// A watch of `files`, with their time now as the one seen. A change
    /// between the start's read and this look is left to SIGHUP.
    pub(crate) fn new(files: Vec<PathBuf>) -> Watch {
        let time = newest(&files);
        Watch { files, seen: Mutex::new(Seen { at: None, time }) }
    }

    /// Whether a read is due at `now`: the last look is a second old, and
    /// the files' time is not the one seen. The time seen then becomes this.
    pub(crate) fn due(&self, now: Instant) -> bool {
        let mut seen = self.seen.lock().unwrap_or_else(|p| p.into_inner());
        if seen.at.is_some_and(|at| now.saturating_duration_since(at) < EVERY) {
            return false;
        }
        seen.at = Some(now);
        let time = newest(&self.files);
        if time == seen.time {
            return false;
        }
        seen.time = time;
        true
    }
}

/// `keys` that read `sources` again at a refused key; the keys as they are
/// where nothing comes from a file (a gateway, `--authorized-key` alone).
pub(crate) fn watched(keys: Keys, sources: &Sources) -> Keys {
    let files: Vec<PathBuf> = sources.files().iter().map(|(f, _)| f.clone()).collect();
    if files.is_empty() || sources.table().is_some() || sources.approval().is_some() {
        return keys;
    }
    let (watch, sources) = (Watch::new(files), sources.clone());
    keys.with_again(move || {
        if !watch.due(Instant::now()) {
            return None;
        }
        // The lines passed over were said at the start: not again here.
        sources.read_at(&mut std::io::sink(), true).ok()
    })
}

#[cfg(test)]
#[path = "serve_keys_watch_tests.rs"]
mod tests;
