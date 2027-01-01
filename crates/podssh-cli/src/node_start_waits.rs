//! The waits between two attempts of a road that does not stand (T-1377): the
//! doubling one of each road, and the floor of a server that refuses for load.

use std::time::Duration;

/// How long a road leaves a server alone that refused it for load, at least.
pub(crate) const LOAD: Duration = Duration::from_secs(60);

/// A road that ran for this long stood: its next wait is the first one again.
/// One that comes and goes at once keeps its longer waits.
pub(crate) const STOOD: Duration = Duration::from_secs(300);

/// Whether the words of a failed connect hold a server's status of overload,
/// as pod-ws writes a refused upgrade. A proxy's own refusal is none.
pub(crate) fn refused_for_load(words: &str) -> bool {
    let status = words.split_once("refused the session: HTTP ").map_or("", |(_, rest)| rest);
    let digits = status.split(|c: char| !c.is_ascii_digit()).next().unwrap_or_default();
    matches!(digits, "429" | "503")
}

/// The wait between two attempts of a road that does not stand: 2 s, as a
/// short cut is the common one, then twice as long each time, to 5 minutes.
pub(crate) struct Pause(Duration);

impl Default for Pause {
    fn default() -> Self {
        Self(Duration::from_secs(2))
    }
}

impl Pause {
    #[cfg(feature = "iroh")]
    pub async fn wait(&mut self) {
        self.wait_at_least(Duration::ZERO).await;
    }

    pub async fn wait_at_least(&mut self, minimum: Duration) {
        // Draw again even at the cap. A server floor is never jittered down.
        let half = (self.0 / 2).max(minimum.min(Duration::from_secs(150)));
        let millis = half.as_millis() as u64;
        let delay = Duration::from_millis(rand::random_range(millis..=2 * millis)).max(minimum);
        match tokio::time::Instant::now().checked_add(delay) {
            Some(at) => tokio::time::sleep_until(at).await,
            None => std::future::pending().await,
        }
        self.0 = (self.0 * 2).min(Duration::from_secs(300));
    }
}
