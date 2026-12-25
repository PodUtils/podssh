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

/// Lets anyone in, and gives each session channel to the test.
struct Far(mpsc::UnboundedSender<Channel<server::Msg>>);

impl server::Handler for Far {
    type Error = crate::Error;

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

#[tokio::test]
async fn the_reader_of_a_channel_that_this_side_closed_hears_its_end() {
    let (near, far) = tokio::io::duplex(1 << 16);
    let (give, mut given) = mpsc::unbounded_channel();
    let config = server::Config {
        keys: vec![PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap()],
        ..Default::default()
    };
    tokio::spawn(async move { server::run_stream(Arc::new(config), far, Far(give)).await.unwrap().await });
    let mut handle = client::connect_stream(Arc::default(), near, Near).await.unwrap();
    assert!(handle.authenticate_none("anyone").await.unwrap().success());

    let near = handle.channel_open_session().await.unwrap();
    let _far = given.recv().await.unwrap();
    assert!(ends(near).await, "the client closed it");
    let _near = handle.channel_open_session().await.unwrap();
    assert!(ends(given.recv().await.unwrap()).await, "the server closed it");
}
