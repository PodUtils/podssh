//! A node's channel held for the binary that takes its place (T-668):
//! `pod-e2e`'s, with the holds of this process, which each road of a node
//! shares ([`holds`]), and the move of a channel's pipe at a handover
//! ([`Movable`] of `pod-session`'s `Pipe`).

pub use pod_e2e::hold::*;

use std::future::Future;
use std::sync::{Arc, OnceLock};

use crate::session::pipe::Pipe;

use crate::session::handover::{Movable, Moving};
use crate::session::SessionId;

/// The holds of the channels of this process: each node takes them
/// (`ends::Node::holds`), so a handover finds the channel of each road.
/// They know pod-relay's targets from the first call: a channel that this
/// process serves through its own handler (`Routes::open_with`) holds a
/// `Prefixed<Stream>`, whose socket only pod-relay's taker can take out;
/// without it each such move fails with "its target is no TCP connection".
pub fn holds() -> Arc<Holds> {
    static HOLDS: OnceLock<Arc<Holds>> = OnceLock::new();
    HOLDS
        .get_or_init(|| {
            let holds = Arc::new(Holds::default());
            // A build with no pairs has no target of pod-relay to move.
            #[cfg(feature = "pair")]
            holds.take_with(pod_relay::reverse::tcp::socket);
            holds
        })
        .clone()
}

/// `task`, the channel's task of a session that the layer opens now, with a
/// hold of this process that a handover finds by the layer's id of the
/// session ([`Holds::holding`]).
pub fn holding<F>(task: F) -> impl Future<Output = ()>
where
    F: Future<Output = ()>,
{
    holds().holding(task)
}

/// The layer's side of a session's pipe to its channel: the channel stops
/// between two messages, and moves with its TCP target. One that runs no
/// channel in this process (a pipe that copies a target as it is) does not.
impl Movable for Pipe {
    fn move_out(self, id: SessionId) -> Moving {
        holds().move_out(self, id)
    }
}

/// The side of a flow of UDP, which no channel of this process runs under.
impl Movable for tokio::io::DuplexStream {
    fn move_out(self, id: SessionId) -> Moving {
        holds().move_out(self, id)
    }
}
