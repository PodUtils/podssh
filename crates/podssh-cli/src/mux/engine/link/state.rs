//! What a link says of itself: the part of a machine's row in the status
//! that the connection knows.

use std::time::SystemTime;

/// The machine's `state` in the contract.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Phase {
    /// A dial runs, or waits for its slot, and nothing is connected.
    #[default]
    Connecting,
    Up,
    /// A connection exists, and the machine does not answer on it.
    Silent,
    /// Nothing is connected, and the next try has a time.
    Down,
    /// The machine refused, and only a change will help.
    Refused,
}

impl Phase {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Phase::Connecting => "connecting",
            Phase::Up => "up",
            Phase::Silent => "silent",
            Phase::Down => "down",
            Phase::Refused => "refused",
        }
    }
}

/// The state of a link. A field with no value is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct State {
    pub phase: Phase,
    /// The start of the connection that new work gets.
    pub since: Option<SystemTime>,
    /// Since when nothing answers, while a connection exists.
    pub silent_since: Option<SystemTime>,
    pub round_trip_ms: Option<u64>,
    /// Connections lost since the start.
    pub drops: u64,
    /// Tries that failed since the last connection.
    pub failed_tries: u32,
    pub waiting_reason: Option<String>,
    pub reason_code: Option<&'static str>,
    pub dial_exit_code: Option<i32>,
    pub retry_at: Option<SystemTime>,
    /// 0 is the first way, each other a fallback.
    pub way: usize,
    pub dial_ms: Option<u64>,
    pub login_ms: Option<u64>,
    /// The number of the connection that new work gets, 0 with none.
    pub generation: u64,
    /// Connections that exist, those that only finish their work too.
    pub connections: usize,
    pub retiring: bool,
}

impl State {
    pub(crate) fn connected(&self) -> bool {
        matches!(self.phase, Phase::Up | Phase::Silent)
    }

    /// Why new work waits at `now`, in words.
    pub(crate) fn why(&self, now: SystemTime) -> String {
        let reason = self.waiting_reason.as_deref();
        let since = |at: SystemTime| now.duration_since(at).unwrap_or_default().as_secs();
        match self.phase {
            Phase::Up => "the connection is checked".to_string(),
            Phase::Connecting if self.reason_code == Some("dial_queued") => reason.unwrap_or("connecting").to_string(),
            Phase::Connecting => match reason {
                Some(reason) => format!("connecting (try {}); last problem: {reason}", self.failed_tries + 1),
                None => "connecting".to_string(),
            },
            Phase::Silent => {
                let silent = self.silent_since.map(since).unwrap_or_default();
                format!("no answer for {silent} s: {}", reason.unwrap_or_default())
            }
            Phase::Down | Phase::Refused => {
                let reason = reason.unwrap_or("not connected");
                match self.retry_at.and_then(|at| at.duration_since(now).ok()) {
                    Some(wait) => format!("{reason}; the next try is in {} s", wait.as_secs()),
                    None => reason.to_string(),
                }
            }
        }
    }
}
