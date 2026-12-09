//! What a node does with the relay's `409` (T-1154, GitHub #391): a service
//! connects again while its pair is valid, a node in a terminal gives up
//! after the crate's 30 s (T-416), and the node says how long the relay has
//! held the slot. The crate's loop (`pod_relay::reverse::node`) owns the
//! `409`; podssh's lever is the `Settings` it passes, and its own lines.

use std::ffi::OsString;
use std::time::{Duration, Instant};

use podssh_relay::reverse::Settings;

/// How long a service connects again at a first `409`: the relay's hold
/// follows the old socket's TCP, which was still held at 10 minutes (the
/// owner's pass), so the wait is long and the pair's own end (404, 410, 403)
/// still ends it at once.
pub(crate) const SERVICE_WAIT: Duration = Duration::from_secs(3600);
/// How often the node says the age of the slot.
pub(crate) const SAY_EVERY: Duration = Duration::from_secs(60);
/// The part of the crate's line that says the relay answered `409`.
const MARK: &str = "(409)";

/// How the node runs: by hand in a terminal, or as a service that nobody
/// watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunKind {
    Terminal,
    Service,
}

impl RunKind {
    /// A run whose stderr is a terminal is a terminal's: a shell that a
    /// unit of systemd started (a desktop's terminal, a CI runner) inherits
    /// `INVOCATION_ID` too, and a person watches it. Else a service is a run
    /// that `--install` made (its words carry `--env-file`), a detached run
    /// with `--restart`, or a unit of systemd (`INVOCATION_ID`).
    pub(crate) fn of(words: &[OsString], invocation: bool, terminal: bool) -> RunKind {
        let has = |flag: &str| words.iter().any(|w| w == flag);
        match !terminal && (invocation || has("--env-file") || has("--restart")) {
            true => RunKind::Service,
            false => RunKind::Terminal,
        }
    }

    /// The kind of this process, from the words that it was started with.
    pub(crate) fn of_process() -> RunKind {
        use std::io::IsTerminal;
        let words = crate::detach::run_words().map(|w| w.as_slice()).unwrap_or(&[]);
        RunKind::of(words, std::env::var_os("INVOCATION_ID").is_some(), std::io::stderr().is_terminal())
    }

    /// `settings` with the `409` budget of this kind: a terminal keeps the
    /// crate's; a service waits [`SERVICE_WAIT`] at a first `409` and for
    /// the whole of `rejoin` after a loss of its own socket.
    pub(crate) fn settings(self, settings: Settings) -> Settings {
        match self {
            RunKind::Terminal => settings,
            RunKind::Service => {
                Settings { first_conflict: SERVICE_WAIT.max(settings.rejoin), lost_hold: settings.rejoin, ..settings }
            }
        }
    }
}

/// The span as words: "45 s", "3 min 5 s".
pub(crate) fn span(held: Duration) -> String {
    let s = held.as_secs();
    match s >= 60 {
        true => format!("{} min {} s", s / 60, s % 60),
        false => format!("{s} s"),
    }
}

/// The `409` of the pair's road: since when, and when the node last said
/// the age.
#[derive(Default)]
pub(crate) struct Conflict {
    since: Option<(Instant, i64)>,
    said: Option<Instant>,
}

impl Conflict {
    /// When the first `409` of the present run of them came; none once online.
    pub(crate) fn first(&self) -> Option<Instant> {
        self.since.map(|(at, _)| at)
    }

    /// Look at a line of the pair's road at `now` (`now_ms`: the wall clock).
    /// Returns when the first `409` came, in ms, or none while there is none;
    /// and the node's own line of the age, once a minute after the first.
    pub(crate) fn note(&mut self, line: &str, now: Instant, now_ms: i64) -> (Option<i64>, Option<String>) {
        if !line.contains(MARK) {
            // Any other line is a try with another answer: the slot is free.
            if line.starts_with("online") {
                *self = Conflict::default();
            }
            return (self.since.map(|(_, ms)| ms), None);
        }
        let (at, ms) = *self.since.get_or_insert((now, now_ms));
        let said = *self.said.get_or_insert(now);
        if now.saturating_duration_since(said) < SAY_EVERY {
            return (Some(ms), None);
        }
        self.said = Some(now);
        let held = now.saturating_duration_since(at);
        let words =
            format!("the relay has held this name for {} (409 since the first try); connecting again", span(held));
        (Some(ms), Some(words))
    }
}

#[cfg(test)]
#[path = "node_conflict_tests.rs"]
mod tests;
