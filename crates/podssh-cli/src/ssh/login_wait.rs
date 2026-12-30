//! A cold login can race the node back to its relay. Only the dial is repeatable.
//! Once a link is handed to its caller the command's delivery is that caller's concern.

use std::future::Future;
use std::time::Duration;

use podssh_ws::ConnectError;
use tokio::time::{sleep, timeout, Instant};

/// The last measured return was at 30 s. Leave time for the road to answer.
const DEFAULT: Duration = Duration::from_secs(45);

tokio::task_local! {
    static COMMAND_END: Instant;
}

/// Keep the command's timeout in charge of its own diagnostic and exit code.
/// A cold dial uses the same deadline for its notice and retry schedule.
pub(crate) async fn command_timeout<T>(
    limit: Duration,
    work: impl Future<Output = T>,
) -> Result<T, tokio::time::error::Elapsed> {
    let end = Instant::now() + limit;
    tokio::time::timeout_at(end, COMMAND_END.scope(end, work)).await
}

#[derive(Clone, Copy)]
pub(crate) struct LoginWait {
    road: Option<(Instant, Duration)>,
    command_end: Option<Instant>,
}

impl LoginWait {
    /// A probe or a mux with its own backoff owns its schedule.
    pub(crate) const ONCE: Self = Self { road: None, command_end: None };

    pub(super) fn enabled(self) -> bool {
        self.road.is_some()
    }

    pub(super) fn new(connect: Option<Duration>) -> Self {
        Self {
            road: Some((Instant::now(), connect.unwrap_or(DEFAULT))),
            command_end: COMMAND_END.try_with(|end| *end).ok(),
        }
    }

    pub(super) async fn until<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        match self.road {
            Some((start, bound)) => {
                let left = bound.checked_sub(start.elapsed())?;
                timeout(left, work).await.ok()
            }
            None => Some(work.await),
        }
    }

    /// Keep the original absence diagnostic when the next attempt runs out of time.
    pub(super) async fn dial<T, E, F: Future<Output = Result<T, E>>>(
        self,
        mut attempt: impl FnMut(bool) -> F,
        absent: impl Fn(&E) -> bool,
        timed_out: impl FnOnce(Duration) -> E,
        say: impl FnOnce(u64),
    ) -> Result<T, E> {
        let Some((start, bound)) = self.road else { return attempt(false).await };
        let window = self.command_end.map_or(bound, |end| end.saturating_duration_since(start).min(bound));
        let mut next = start;
        let mut pause = Duration::from_secs(11).min(window / 2);
        let mut last = None;
        let mut notice = Some(say);
        loop {
            match self.until(attempt(last.is_some())).await {
                Some(Err(e)) if absent(&e) => {
                    last.get_or_insert(e);
                }
                Some(result) => return result,
                None => return Err(last.unwrap_or_else(|| timed_out(bound))),
            }
            let now = Instant::now();
            let left = bound.saturating_sub(start.elapsed());
            let remaining = window.saturating_sub(start.elapsed());
            if !remaining.is_zero() {
                if let Some(say) = notice.take() {
                    say(remaining.as_secs_f64().ceil() as u64);
                }
            }
            // Space the starts even for an instant NOT_HERE. A slow search still
            // leaves room for another dial after the node's measured 30 s return.
            next = (next + pause).max(now + Duration::from_secs(1));
            // If the command ends first, let its timer report the timeout.
            let delay = next.duration_since(now);
            sleep(if window < bound && delay >= remaining { left } else { delay.min(left) }).await;
            if start.elapsed() >= bound {
                return Err(last.unwrap());
            }
            pause = (2 * pause).min(Duration::from_secs(60));
        }
    }
}

pub(super) fn notice(log: &podssh_ssh::Log, shown: &str, seconds: u64) {
    log.info(&format!("{shown}: waiting up to {seconds} s for the node to reconnect"));
}

pub(super) fn pair_offline(error: &ConnectError) -> bool {
    matches!(error, ConnectError::Refused { status: 503, body, .. }
        if matches!(body.trim(), "reverse: node offline" | "reverse: node unavailable"))
}

pub(super) fn offline_close(end: &podssh_relay::reverse::Outcome) -> bool {
    matches!(end, podssh_relay::reverse::Outcome::NeverReady { code: Some(1011), reason }
        if matches!(reason.as_str(), "node offline" | "node unavailable"))
}
