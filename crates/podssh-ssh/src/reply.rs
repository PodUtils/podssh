//! The reply to a request on a session's channel, and how long it may take.
//!
//! RFC 4254 gives a refusal no reason, and a server may never answer: silence
//! ends the wait. On a road that takes seconds for each message, as the last
//! fallbacks do, a request and its reply take longer than a server on a fast
//! one ever needs. The key exchange measured that road just before, with no
//! person in it, so its time is the measure here.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use russh::client::Msg;
use russh::{Channel, ChannelMsg};

/// How long a server on a fast road may take.
const LEAST: Duration = Duration::from_secs(30);
/// The longest wait on any road.
const MOST: Duration = Duration::from_secs(600);
/// A key exchange takes two to three round trips, and a request one, behind
/// what goes before it on a road that carries one message at a time.
const EXCHANGES: u32 = 3;

/// The longest key exchange of this process, in ms.
static EXCHANGE: AtomicU64 = AtomicU64::new(0);

/// The key exchange of a connection took `time`.
pub(crate) fn exchanged(time: Duration) {
    EXCHANGE.fetch_max(u64::try_from(time.as_millis()).unwrap_or(u64::MAX), Ordering::Relaxed);
}

/// How long a reply may take after a key exchange of `exchange`.
fn limit(exchange: Duration) -> Duration {
    LEAST.saturating_add(exchange.saturating_mul(EXCHANGES)).min(MOST)
}

/// What came of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reply {
    Yes,
    No,
    /// Nothing came for so long: the server may do what was asked all the same.
    Silent(Duration),
}

/// The reply to a request sent with `want_reply`. Messages that arrive first
/// are kept for the pump.
pub(crate) async fn reply(channel: &mut Channel<Msg>, early: &mut Vec<ChannelMsg>) -> Result<Reply, String> {
    let limit = limit(Duration::from_millis(EXCHANGE.load(Ordering::Relaxed)));
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        match tokio::time::timeout_at(deadline, channel.wait()).await {
            Err(_) => return Ok(Reply::Silent(limit)),
            Ok(None) => return Err("the server closed the session".into()),
            Ok(Some(ChannelMsg::Success)) => return Ok(Reply::Yes),
            Ok(Some(ChannelMsg::Failure)) => return Ok(Reply::No),
            Ok(Some(ChannelMsg::WindowAdjusted { .. })) => {}
            Ok(Some(other)) => early.push(other),
        }
    }
}

/// [`reply`], where silence counts as a refusal: for what the session can do
/// without, and the `sftp` subsystem of [`crate::sftp`].
pub(crate) async fn wait_reply(channel: &mut Channel<Msg>, early: &mut Vec<ChannelMsg>) -> Result<bool, String> {
    Ok(reply(channel, early).await? == Reply::Yes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fast road keeps its 30 s; one whose key exchange took half a minute
    /// has the time of three more; none waits for ever.
    #[test]
    fn a_slow_road_has_a_longer_wait_and_an_end() {
        let wait = |ms| limit(Duration::from_millis(ms)).as_secs();
        assert_eq!((wait(0), wait(300), wait(25_000), wait(40_000)), (30, 30, 105, 150));
        assert_eq!((wait(3_600_000), limit(Duration::MAX)), (600, MOST));
    }
}
