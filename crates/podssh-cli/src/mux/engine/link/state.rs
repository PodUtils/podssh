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
    /// Nobody used it for its limit: who wants it gets a new connection.
    Idle,
    /// The time of the machine is over (`--valid-until`).
    Expired,
}

impl Phase {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Phase::Connecting => "connecting",
            Phase::Up => "up",
            Phase::Silent => "silent",
            Phase::Down => "down",
            Phase::Refused => "refused",
            Phase::Idle => "idle",
            Phase::Expired => "expired",
        }
    }
}

/// A connection whose road is away, and which comes back by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waits {
    /// Its generation.
    pub connection: u64,
    pub since: SystemTime,
    /// When it ends at the latest, where its road knows it.
    pub until: Option<SystemTime>,
    /// The commands and streams on it.
    pub work: usize,
}

/// A connection that ended beside another one, or with settings that a change
/// replaced: the phase tells nothing of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ended {
    pub connection: u64,
    /// The commands and streams that it took along.
    pub work: usize,
    pub why: String,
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
    /// Since when a dial runs that hangs: nothing came up for some seconds.
    pub hangs_since: Option<SystemTime>,
    pub retry_at: Option<SystemTime>,
    /// 0 is the first way, each other a fallback.
    pub way: usize,
    pub dial_ms: Option<u64>,
    pub login_ms: Option<u64>,
    /// The number of the connection that new work gets, 0 with none.
    pub generation: u64,
    /// Connections that exist, those that only finish their work too.
    pub connections: usize,
    /// Their generations.
    pub generations: Vec<u64>,
    /// Those that wait for their road.
    pub waits: Vec<Waits>,
    /// The last ones that [`Ended`], and how many there were in all.
    pub ends: Vec<Ended>,
    pub ended: usize,
    pub retiring: bool,
}

impl State {
    pub(crate) fn connected(&self) -> bool {
        matches!(self.phase, Phase::Up | Phase::Silent)
    }

    /// There was no connection yet.
    pub(crate) fn is_first(&self) -> bool {
        self.generation == 0 && self.drops == 0 && self.connections == 0
    }

    /// Why new work waits at `now`, in words.
    pub(crate) fn why(&self, now: SystemTime) -> String {
        let reason = self.waiting_reason.as_deref();
        let since = |at: SystemTime| now.duration_since(at).unwrap_or_default().as_secs();
        match self.phase {
            Phase::Up => "the connection is checked".to_string(),
            Phase::Connecting if self.reason_code == Some("dial_queued") => reason.unwrap_or("connecting").to_string(),
            Phase::Connecting => {
                let hangs = self.hangs_since.map(|at| format!(", no answer for {} s", since(at))).unwrap_or_default();
                match reason {
                    Some(reason) => {
                        format!("connecting (try {}{hangs}); last problem: {reason}", self.failed_tries + 1)
                    }
                    None => format!("connecting{hangs}"),
                }
            }
            Phase::Silent => {
                let silent = self.silent_since.map(since).unwrap_or_default();
                format!("no answer for {silent} s: {}", reason.unwrap_or_default())
            }
            Phase::Down | Phase::Refused | Phase::Idle | Phase::Expired => {
                let reason = reason.unwrap_or("not connected");
                match self.retry_at.and_then(|at| at.duration_since(now).ok()) {
                    Some(wait) => format!("{reason}; the next try is in {} s", wait.as_secs()),
                    None => reason.to_string(),
                }
            }
        }
    }
}
