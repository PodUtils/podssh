//! A connection of russh's client as the opener of [`super::sessions`].

use std::future::Future;
use std::task::{Context, Poll};

use futures_util::future::BoxFuture;
use russh::client::{Handle, Msg};
use russh::{Channel, ChannelMsg};

use super::sessions::{NotOpened, Open};
use crate::handler::Client;
use crate::unopened::Unopened;

/// A connection of russh as the opener.
pub struct Russh<H>(pub H);

impl<H> Open for Russh<H>
where
    H: std::ops::Deref<Target = Handle<Client>> + Send + Sync,
{
    type Channel = Channel<Msg>;

    fn open(&self) -> BoxFuture<'_, Result<Channel<Msg>, NotOpened>> {
        Box::pin(async {
            let (opened, said) = crate::refusal::open(self.0.channel_open_session()).await;
            let e = match opened {
                Ok(channel) => return Ok(channel),
                Err(e) => e,
            };
            Err(match crate::unopened::read(&e, &self.0).await {
                Unopened::Refused(reason) => NotOpened::Refused(crate::refusal::join(&reason, said.as_deref())),
                other => NotOpened::Ended(other.words("a session", false)),
            })
        })
    }

    fn poll_closed(channel: &mut Channel<Msg>, cx: &mut Context<'_>) -> Poll<()> {
        loop {
            let message = std::pin::pin!(channel.wait()).poll(cx);
            match std::task::ready!(message) {
                None | Some(ChannelMsg::Close | ChannelMsg::Eof) => return Poll::Ready(()),
                // Nothing else of a channel with no request is news.
                Some(_) => {}
            }
        }
    }

    fn ended(&self) -> bool {
        self.0.is_closed()
    }

    /// The size of its messages, which is fixed when it opens.
    fn kind(&self) -> u32 {
        self.0.packet_size()
    }

    fn close(channel: Channel<Msg>) {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let _ = channel.close().await;
            });
        }
    }
}
