//! A far end's sessions handed to the binary that takes its place (T-668):
//! `pod-session` of PodUtils/podcrates. The move of a target is podssh's
//! trait: the pipe to the end-to-end channel (`crate::e2e::hold`) is
//! tokio's `DuplexStream`, which cannot take a trait of another crate; and
//! a target of `--no-e2e`, the stream of `pod-relay`'s dial with the bytes
//! that the check of an sshd gave back.

use pod_session::SessionId;

pub use pod_session::handover::*;

/// A target that the binary after this one can take: a TCP connection, or
/// the channel above one. One that cannot says why.
pub trait Movable: Sized + Send + 'static {
    fn move_out(self, id: SessionId) -> Moving;
}

impl Movable for tokio::net::TcpStream {
    fn move_out(self, id: SessionId) -> Moving {
        pod_session::handover::Movable::move_out(self, id)
    }
}

/// The target of a node with no channel: `pod-relay`'s own taker moves
/// plain TCP whose given-back bytes the layer read already, and refuses a
/// stream through a proxy (TLS, a Unix socket, a command) with its kind.
#[cfg(feature = "pair")]
impl Movable for pod_core::Prefixed<pod_proxy::Stream> {
    fn move_out(self, _id: SessionId) -> Moving {
        let taken = pod_relay::reverse::tcp::socket(Box::new(self));
        Box::pin(async move {
            match taken {
                pod_e2e::hold::Socket::Moved(socket) => Ok(Moved { socket, channel: None }),
                pod_e2e::hold::Socket::Refused(why) => Err(why),
                pod_e2e::hold::Socket::Other(_) => Err("its target is no TCP connection".to_string()),
            }
        })
    }
}
