//! A session channel that opens with the login (podssh's patch,
//! vendor/patches/russh/): the CHANNEL_OPEN goes right behind the signed
//! request of a key that the server is known to take, so that its answer
//! comes with the login's and not a round trip after it. A server reads its
//! packets in order, and is logged in when it reads the open.
//!
//! Where the login is refused, the server met an open before a login. Only
//! servers that are known to go on then get one: OpenSSH's answers it with
//! UNIMPLEMENTED, which the client passes over, and russh's passes it over.
//! Dropbear, Go's x/crypto/ssh and others end the connection. Nor does it go
//! where a compression starts with the login, as the server would inflate it.
//!
//! The application asks for no such thing: with
//! [`Config::session_with_login`](super::Config::session_with_login), its
//! first [`Handle::channel_open_session`](super::Handle::channel_open_session)
//! gets the channel that is on its way, or opens one as always.

use std::sync::{Mutex, PoisonError};

use super::{ChannelRef, Session, WindowSizeRef};
use crate::ChannelId;
use crate::channels::QueueReceiver;
use crate::compression::Compression;

/// Whether the server of this identification goes on after a CHANNEL_OPEN
/// before the login.
fn goes_on(id: &[u8]) -> bool {
    [&b"SSH-2.0-OpenSSH_"[..], b"SSH-2.0-podssh_", b"SSH-2.0-russh_"]
        .iter()
        .any(|known| id.starts_with(known))
}

/// The application's side: the channel that is on its way.
#[derive(Default)]
pub(super) struct OnItsWay(Mutex<Option<(QueueReceiver, WindowSizeRef)>>);

impl OnItsWay {
    pub(super) fn put(&self, channel: (QueueReceiver, WindowSizeRef)) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(channel);
    }

    pub(super) fn take(&self) -> Option<(QueueReceiver, WindowSizeRef)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl Session {
    /// Write the open behind the request that was just written, for
    /// `channel`; dropped where it cannot go, and its receiver hears so.
    pub(super) fn open_with_login(&mut self, channel: ChannelRef) -> Result<(), crate::Error> {
        let plain = self.common.encrypted.as_ref().is_some_and(|enc| {
            matches!(enc.client_compression, Compression::None)
                && matches!(enc.server_compression, Compression::None)
        });
        if plain && goes_on(&self.common.remote_sshid) {
            let id = self.write_channel_open(b"session", |_| Ok(()))?;
            self.channels.insert(id, channel);
            self.opened_with_login = Some(id);
        }
        Ok(())
    }
}

/// The login was refused: the server passed the open over.
pub(super) fn refused(
    opened: &mut Option<ChannelId>,
    counted: &mut std::collections::HashMap<ChannelId, crate::ChannelParams>,
    channels: &mut std::collections::HashMap<ChannelId, ChannelRef>,
) {
    if let Some(id) = opened.take() {
        counted.remove(&id);
        channels.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::tests::{TestHandler, keyboard_interactive_session};
    use super::super::{Msg, auth};
    use super::*;
    use crate::keys::{Algorithm, PrivateKey, PrivateKeyWithHashAlg};
    use crate::msg;

    /// The numbers of the packets that wait to go out.
    fn sent(session: &mut Session) -> Vec<u8> {
        let enc = session.common.encrypted.as_mut().unwrap();
        let (mut at, mut out) = (0, Vec::new());
        while at + 4 < enc.write.len() {
            out.push(enc.write[at + 4]);
            at += 4 + u32::from_be_bytes(enc.write[at..at + 4].try_into().unwrap()) as usize;
        }
        enc.write.clear();
        out
    }

    fn failure() -> Vec<u8> {
        let mut packet = vec![msg::USERAUTH_FAILURE];
        packet.extend_from_slice(&9u32.to_be_bytes());
        packet.extend_from_slice(b"publickey\0");
        packet
    }

    #[tokio::test]
    async fn the_open_goes_behind_the_signed_request_where_the_server_goes_on() {
        let zlib = Compression::new(&crate::compression::ZLIB_LEGACY);
        #[rustfmt::skip]
        let table = [
            ("SSH-2.0-OpenSSH_9.6p1 Ubuntu-3", Compression::None, true),
            ("SSH-2.0-podssh_1.1.0", Compression::None, true),
            ("SSH-2.0-dropbear_2025.89", Compression::None, false),
            ("SSH-2.0-Go", Compression::None, false),
            ("SSH-2.0-OpenSSH_9.6", zlib, false),
        ];
        for (id, compression, goes) in table {
            let (mut session, _sender, _replies) = keyboard_interactive_session();
            session.common.remote_sshid = id.into();
            session.common.encrypted.as_mut().unwrap().server_compression = compression;
            let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
            let method = auth::Method::PublicKeyDirect { key: PrivateKeyWithHashAlg::new(Arc::new(key), None) };
            let (queue, mut heard) = crate::channels::queue(4);
            let msg = Msg::AuthenticateAndOpen { user: "u".into(), method, channel_ref: ChannelRef::new(queue) };
            session.handle_msg(msg).unwrap();
            let packets = sent(&mut session);
            assert_eq!(packets.first(), Some(&msg::USERAUTH_REQUEST), "{id}");
            assert_eq!(packets.get(1), goes.then_some(&msg::CHANNEL_OPEN), "{id}");
            // A refused login forgets it, and the application hears so.
            session.process_packet(&mut TestHandler, &failure()).await.unwrap();
            assert!(heard.recv().await.is_none(), "{id}");
            assert!(session.channels.is_empty() && session.common.encrypted.as_ref().unwrap().channels.is_empty());
        }
    }
}
