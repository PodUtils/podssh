//! The waits between two attempts of a road that does not stand (T-1377): the
//! doubling one of each road, and the floor of a server that refuses for load.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

/// How long a road leaves a server alone that refused it for load, at least.
pub(crate) const LOAD: Duration = Duration::from_secs(60);

/// A road that ran for this long stood: its next wait is the first one again.
/// One that comes and goes at once keeps its longer waits.
pub(crate) const STOOD: Duration = Duration::from_secs(300);

/// Whether the words of a failed connect say that the server counts this
/// address's dials and has had enough, as pod-ws writes a refused upgrade.
#[cfg(any(test, feature = "iroh"))]
pub(crate) fn over_its_limit(words: &str) -> bool {
    status_of(words) == "429"
}

/// The status of a refused upgrade in `words`; empty where none was, and for
/// a proxy's own refusal.
fn status_of(words: &str) -> &str {
    let status = words.split_once("refused the session: HTTP ").map_or("", |(_, rest)| rest);
    status.split(|c: char| !c.is_ascii_digit()).next().unwrap_or_default()
}

/// A pair's relay that refuses for load, as the lines of its road tell it. A
/// `429` counts this address's dials, so more of them only make it longer. A
/// `503` is as often a relay that starts again and is back in seconds: the
/// road keeps its own pace until it has lasted for [`LOAD`].
#[derive(Default)]
pub(crate) struct Overload(Mutex<Option<Instant>>);

impl Overload {
    /// Whether the relay is left alone after `line`.
    pub fn rests(&self, line: &str) -> bool {
        let mut since = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match status_of(line) {
            "503" => since.get_or_insert_with(Instant::now).elapsed() >= LOAD,
            status => {
                *since = None;
                status == "429"
            }
        }
    }
}

/// The wait between two attempts of a road that does not stand: 2 s, as a
/// short cut is the common one, then twice as long each time, to 5 minutes.
pub(crate) struct Pause(pub(super) Duration);

impl Default for Pause {
    fn default() -> Self {
        Self(Duration::from_secs(2))
    }
}

impl Pause {
    pub async fn wait_at_least(&mut self, minimum: Duration) {
        match self.next(minimum) {
            Some(at) => tokio::time::sleep_until(at).await,
            None => std::future::pending().await,
        }
    }

    /// The end of the next wait; none for one past what the clock holds.
    pub(super) fn next(&mut self, minimum: Duration) -> Option<Instant> {
        // Draw again even at the cap. A server floor is never jittered down.
        let half = (self.0 / 2).max(minimum.min(Duration::from_secs(150)));
        let millis = half.as_millis() as u64;
        let delay = Duration::from_millis(rand::random_range(millis..=2 * millis)).max(minimum);
        self.0 = (self.0 * 2).min(Duration::from_secs(300));
        Instant::now().checked_add(delay)
    }
}

/// The longest wait of a road while none stands, drawn from its half up: the
/// pair's own. Nobody reaches the node then, and minutes more are an outage.
const ALONE: Duration = Duration::from_secs(45);

impl super::Start {
    /// The wait of a road before its next try, never under `minimum`, which
    /// its server asked for. It is cut short as the last road that stood goes,
    /// but for a server that wants longer than [`ALONE`]: that one answers, and
    /// the draw keeps many nodes behind one address apart.
    pub async fn wait(&self, pause: &mut Pause, minimum: Duration) {
        let began = Instant::now();
        let Some(mut at) = pause.next(minimum) else { return std::future::pending().await };
        let mut standing = self.standing.subscribe();
        loop {
            if !*standing.borrow_and_update() && minimum < ALONE {
                let most = ALONE.as_millis() as u64;
                let soon = Instant::now() + Duration::from_millis(rand::random_range(most / 2..=most));
                at = at.min(soon.max(began + minimum));
            }
            tokio::select! {
                () = tokio::time::sleep_until(at) => return,
                _ = standing.changed() => {}
            }
        }
    }
}

impl super::Start {
    /// Whether this node waits for its roads however long none answers.
    pub fn waiting(self, waits: bool) -> Self {
        Self { waits, ..self }
    }

    /// The code and the words of a start of which each road failed.
    pub(super) fn none_stood(roads: &super::Roads) -> Option<(i32, String)> {
        if roads.ready || roads.each.values().any(|road| road.failed.is_none()) {
            return None;
        }
        let mut codes = roads.each.values().filter_map(|road| road.failed);
        let code = if roads.each.len() > 1 {
            crate::exitmap::Fault::RelayUnreachable.code()
        } else {
            codes.next().unwrap_or_else(|| crate::exitmap::Fault::RelayUnreachable.code())
        };
        let why = roads.each.iter().map(|(name, r)| format!("{name}: {}", r.why.as_deref().unwrap_or("no answer")));
        Some((code, format!("no road came online: {}", why.collect::<Vec<_>>().join("; "))))
    }
}
