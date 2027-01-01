//! The log of a dial and of its connection, and its error lines, kept for the
//! cause of a failure.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use podssh_ssh::{Log, LogLevel};

use crate::ssh::resolve::Resolved;

/// The lines of a dial that are kept, the last ones.
const LINES: usize = 8;

/// The error lines of a dial or of a road, for the cause of its failure.
#[derive(Clone, Default)]
pub(super) struct Lines(Arc<Mutex<Vec<String>>>);

impl Lines {
    pub(super) fn hear(&self, level: LogLevel, line: &str) {
        if level <= LogLevel::Error {
            let mut lines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if lines.len() == LINES {
                lines.remove(0);
            }
            lines.push(line.to_string());
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
    }

    pub(super) fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The log that the options of `resolved` name.
pub(super) fn log_of(resolved: &Resolved) -> Log {
    let level = resolved.options.log_level;
    match &resolved.log_file {
        // The caller checked the file; if it went since, stderr takes the lines.
        Some(path) => Log::to_file(level, path).unwrap_or_else(|_| Log::new(level)),
        None => Log::new(level),
    }
}

/// The log of a try and of its connection, which `lines` hears too. The
/// first try speaks at once, as a person may wait for it. A later one says
/// nothing before `open`: the same failure again is no news.
pub(super) fn log_for(resolved: &Resolved, first: bool, lines: &Lines, open: &Arc<AtomicBool>) -> Arc<Log> {
    let (lines, open, inner) = (lines.clone(), open.clone(), log_of(resolved));
    if first {
        return Arc::new(inner.heard_by(move |level, line| lines.hear(level, line)));
    }
    Arc::new(Log::new(LogLevel::Quiet).heard_by(move |level, line| {
        lines.hear(level, line);
        if !open.load(Ordering::SeqCst) {
            return;
        }
        match level {
            LogLevel::Quiet | LogLevel::Fatal | LogLevel::Error => inner.error(line),
            LogLevel::Info => inner.info(line),
            LogLevel::Verbose => inner.verbose(line),
            _ => inner.debug(line),
        }
    }))
}
