//! A channel that this side closed: its reader hears the end once the peer
//! answered the close, at the client and at the server. Before podssh's
//! patch (vendor/patches/russh/) the answer was passed over, as the channel
//! was gone from the count already; its queue stayed for as long as the
//! connection, and a reader waited on it for as long.
#![allow(clippy::unwrap_used, clippy::expect_used)] // as in the test suite

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;

use crate::cert::PublicKeyOrCertificate;
use crate::keys::{Algorithm, PrivateKey};
use crate::{Channel, client, server};

struct Near;

impl client::Handler for Near {
    type Error = crate::Error;

    async fn check_server_key(&mut self, _: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

/// Lets anyone in, and gives each session channel to the test; whether it
/// answers a close itself.
struct Far(mpsc::UnboundedSender<Channel<server::Msg>>, bool);

impl server::Handler for Far {
    type Error = crate::Error;

    fn answers_close(&mut self, _channel: crate::ChannelId) -> bool {
        self.1
    }

    async fn auth_none(&mut self, _user: &str) -> Result<server::Auth, Self::Error> {
        Ok(server::Auth::Accept)
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<server::Msg>,
        reply: server::ChannelOpenHandle,
        _session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        let _ = self.0.send(channel);
        Ok(())
    }
}

/// Whether the reader of `channel` hears the end of it within 3 s.
async fn ends<S>(mut channel: Channel<S>) -> bool
where
    S: From<(crate::ChannelId, crate::ChannelMsg)> + Send + Sync + 'static,
{
    channel.close().await.unwrap();
    let read = async { while channel.wait().await.is_some() {} };
    tokio::time::timeout(Duration::from_secs(3), read).await.is_ok()
}

type Given = mpsc::UnboundedReceiver<Channel<server::Msg>>;

/// A client logged in to a server that answers a close itself or not, and
/// the channels that the server is given.
async fn both(answers: bool) -> (client::Handle<Near>, Given) {
    let (near, far) = tokio::io::duplex(1 << 16);
    let (give, given) = mpsc::unbounded_channel();
    let config = server::Config {
        keys: vec![PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap()],
        ..Default::default()
    };
    tokio::spawn(async move { server::run_stream(Arc::new(config), far, Far(give, answers)).await.unwrap().await });
    let mut handle = client::connect_stream(Arc::default(), near, Near).await.unwrap();
    assert!(handle.authenticate_none("anyone").await.unwrap().success());
    (handle, given)
}

#[tokio::test]
async fn the_reader_of_a_channel_that_this_side_closed_hears_its_end() {
    for answers in [false, true] {
        let (handle, mut given) = both(answers).await;
        let near = handle.channel_open_session().await.unwrap();
        let mut far = given.recv().await.unwrap();
        // A server that answers itself closes once its reader heard of it.
        tokio::spawn(async move {
            while let Some(message) = far.wait().await {
                if matches!(message, crate::ChannelMsg::Close) {
                    let _ = far.close().await;
                }
            }
        });
        assert!(ends(near).await, "the client closed it, {answers}");
        let _near = handle.channel_open_session().await.unwrap();
        assert!(ends(given.recv().await.unwrap()).await, "the server closed it, {answers}");
    }
}

/// A connection that stays and closes thousands of channels first keeps
/// nothing of them, neither in the count nor in the table of queues.
#[tokio::test]
async fn nothing_stays_of_ten_thousand_channels_that_this_side_closed_first() {
    use super::tests::{TestHandler, keyboard_interactive_session};

    let (mut session, _sender, _replies) = keyboard_interactive_session();
    session.common.encrypted.as_mut().unwrap().state = crate::session::EncryptedState::Authenticated;
    for _ in 0..10_000 {
        let enc = session.common.encrypted.as_mut().unwrap();
        let id = enc.new_channel(1024, 1024);
        enc.channels.get_mut(&id).unwrap().confirmed = true;
        let (queue, _reader) = crate::channels::queue(1);
        session.channels.insert(id, crate::channels::ChannelRef::new(queue));
        session.close(id).unwrap();
        let mut answer = vec![crate::msg::CHANNEL_CLOSE];
        answer.extend_from_slice(&u32::from(id).to_be_bytes());
        session.process_packet(&mut TestHandler, &answer).await.unwrap();
        session.common.encrypted.as_mut().unwrap().write.clear();
    }
    let counted = session.common.encrypted.as_ref().unwrap().channels.len();
    assert_eq!((counted, session.channels.len()), (0, 0));
}
