//! The reply to a request on a session's channel, and how long it may take.
//!
//! RFC 4254 gives a refusal no reason, and a server may never answer: silence
//! ends the wait. On a road that takes seconds for each message, as the last
//! fallbacks do, a request and its reply take longer than a server on a fast
//! one ever needs. The connection's first key exchange measured that road, so
//! its time is the measure here, and of no other connection.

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
    let limit = limit(channel.first_exchange());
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
    use std::sync::Arc;

    use russh::keys::{Algorithm, PrivateKey};
    use russh::server;

    use super::*;
    use crate::log::Log;
    use crate::options::{Agent, Hop, LogLevel, Options, StrictHostKeyChecking};

    /// A fast road keeps its 30 s; one whose key exchange took half a minute
    /// has the time of three more; none waits for ever.
    #[test]
    fn a_slow_road_has_a_longer_wait_and_an_end() {
        let wait = |ms| limit(Duration::from_millis(ms)).as_secs();
        assert_eq!((wait(0), wait(300), wait(25_000), wait(40_000)), (30, 30, 105, 150));
        assert_eq!((wait(3_600_000), limit(Duration::MAX)), (600, MOST));
    }

    /// A server that opens a session and gives no answer to a request on it.
    struct Silent;

    impl server::Handler for Silent {
        type Error = russh::Error;

        async fn auth_none(&mut self, _user: &str) -> Result<server::Auth, Self::Error> {
            Ok(server::Auth::Accept)
        }

        async fn channel_open_session(
            &mut self,
            _channel: Channel<server::Msg>,
            reply: server::ChannelOpenHandle,
            _session: &mut server::Session,
        ) -> Result<(), Self::Error> {
            reply.accept().await;
            Ok(())
        }
    }

    /// A connection to a server that begins after `late`.
    async fn connection(late: Duration) -> crate::Connection {
        let (client_end, server_end) = tokio::io::duplex(1 << 16);
        let mut config = server::Config::default();
        config.keys.push(PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("a host key"));
        tokio::spawn(async move {
            tokio::time::sleep(late).await;
            if let Ok(session) = server::run_stream(Arc::new(config), server_end, Silent).await {
                let _ = session.await;
            }
        });
        let hop = Hop { user: Some("podtest".into()), host: "slow.test".into(), port: 22, tls: false };
        let mut opts = Options::new(hop.clone(), "podtest".into());
        opts.connect_timeout = Duration::from_secs(60);
        opts.strict_host_key_checking = StrictHostKeyChecking::No;
        opts.agent = Agent::Off;
        opts.batch_mode = true;
        let log = Arc::new(Log::new(LogLevel::Quiet));
        crate::run::connect(client_end, &hop, true, &opts, &log).await.map_err(|e| e.to_string()).expect("logged in")
    }

    /// Two machines of one process, the slow one first and still there: each
    /// has the wait of its own road.
    #[tokio::test]
    async fn a_slow_machine_gives_its_wait_to_no_other_one() {
        let (slow, fast) = (connection(Duration::from_secs(5)).await, connection(Duration::ZERO).await);
        let open = async |on: &crate::Connection| on.channel_open_session().await.expect("a session");
        let (mut slow, mut fast) = (open(&slow).await, open(&fast).await);
        let waits = (limit(slow.first_exchange()), limit(fast.first_exchange()));
        assert!(waits.0 >= Duration::from_secs(45) && waits.1 < Duration::from_secs(42), "{waits:?}");
        // And the wait itself ends by its own channel's measure.
        tokio::time::pause();
        for (channel, wait) in [(&mut slow, waits.0), (&mut fast, waits.1)] {
            channel.exec(true, "true").await.expect("sent");
            assert_eq!(reply(channel, &mut Vec::new()).await, Ok(Reply::Silent(wait)));
        }
    }
}
