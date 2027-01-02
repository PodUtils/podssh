//! What the handler of a gateway holds of a pair of channels: where its
//! requests go, and the upstream's replies to them.

use std::sync::Arc;
use std::time::Duration;

use russh::{client, ChannelWriteHalf};
use tokio::sync::mpsc;

/// How long the handler waits for the upstream's reply to a request: the
/// client's connection waits with it.
pub(in crate::server::gateway) const REPLY_LIMIT: Duration = Duration::from_secs(20);

/// One session channel of the client and its channel at the upstream.
pub(in crate::server::gateway) struct Pair {
    /// Where the handler sends each request of the client.
    pub(in crate::server::gateway) up: Arc<ChannelWriteHalf<client::Msg>>,
    pub(super) replies: mpsc::Receiver<bool>,
}

/// What the upstream said to a request.
pub(in crate::server::gateway) enum Reply {
    Yes,
    No,
    /// No reply within [`REPLY_LIMIT`], or the channel is gone: the order of
    /// the replies is lost, so the pair must close.
    Lost(String),
}

impl Pair {
    /// Each reply that came with no request is a fault of the upstream:
    /// passed over before a request, so that it answers no later one.
    pub(in crate::server::gateway) fn forget_stray(&mut self) {
        while self.replies.try_recv().is_ok() {}
    }

    /// The reply to the request whose sending gave `sent`.
    pub(in crate::server::gateway) async fn reply(&mut self, sent: Result<(), russh::Error>) -> Reply {
        if let Err(e) = sent {
            return Reply::Lost(format!("the upstream's channel is gone ({})", podssh_ws::text::said(&e)));
        }
        match tokio::time::timeout(REPLY_LIMIT, self.replies.recv()).await {
            Ok(Some(true)) => Reply::Yes,
            Ok(Some(false)) => Reply::No,
            Ok(None) => Reply::Lost("the upstream's channel closed".into()),
            Err(_) => Reply::Lost(format!("the upstream did not answer within {} s", REPLY_LIMIT.as_secs())),
        }
    }
}

/// What the client hears of a reply of the upstream.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Heard {
    /// A line on its stderr.
    pub(crate) line: Option<String>,
    /// The end of its own request: true where its program runs, false where
    /// it was refused, which ends the channel.
    pub(crate) started: Option<bool>,
}

/// Matches the upstream's replies to the requests that went in one flight.
pub(crate) trait Answers: Send {
    fn upload_meter(&self) -> Option<crate::warm::upstream::Meter>;
    fn answer(&mut self, yes: bool) -> Heard;
}
