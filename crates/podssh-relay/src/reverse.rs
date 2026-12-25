//! The node and the operator of the reverse road (feature `pair`): `pod-relay`
//! of PodUtils/podcrates (T-684). A runner takes podssh's context
//! (`crate::context`). What a node keeps across its sockets is one
//! `NodeState` for the process ([`node_state`]), as one node runs in a
//! process; its lines go where podssh sends them: the line of the spares to
//! the sink of [`spares::tell`], the line of a relay's close to the budget's
//! sink (`crate::session::budget`). The callers of an exit, with the relay
//! role's denies and their counts, are podssh's (`exit_caller`, T-721).

use std::sync::{Arc, OnceLock};

use pod_core::{Event, Events};

pub use pod_relay::reverse::*;

// The callers of a node's exit (T-721): the role's denies, a grant of the
// exit, and each caller's counts.
#[cfg(feature = "serve")]
pub mod exit_caller;
pub mod exit_count;
pub mod legs;
pub mod node;
pub mod spares;
pub mod tcp;

/// The node of the process.
static NODE: OnceLock<Arc<NodeState>> = OnceLock::new();

/// What the node of the process keeps across its sockets and its pairs.
pub fn node_state() -> Arc<NodeState> {
    NODE.get_or_init(|| Arc::new(NodeState::new(Arc::new(Lines)))).clone()
}

/// The most bytes of a session in one frame of the reverse road, each way:
/// `pod_session::SLOW_CHUNK`, 8 KiB, on each link (T-1119). The far end
/// takes a frame whole, so at 1 Mbit/s a key's echo behind a frame of 64
/// KiB waits 524 ms, and 66 ms behind one of 8 KiB; neither end of a node's
/// session measures the link before its first frame, and 8 KiB costs a fast
/// link under 1% of its bytes.
pub const CHUNK: usize = crate::session::SLOW_CHUNK;

/// The settings of a node's socket, with the node of the process: give each
/// runner these, so that its upgrade, its rotations and its lines are the
/// process's, and its frames are of [`CHUNK`] at most. A binary that takes
/// the node's place at a handover takes these again.
///
/// The crate's renewal of the pair is off: `podssh node` renews its own, with
/// its lines, its store and the rotation of its stop token (`node_expiry`),
/// and a temporary node must end with its pair. A runner with neither turns
/// it on.
pub fn settings() -> Settings {
    Settings { node: node_state(), chunk: CHUNK, renew: false, ..Settings::default() }
}

/// The limits of an operator's session to a node: the crate's, with frames
/// of [`CHUNK`] at most. Give each operator these, not the crate's default.
pub fn limits() -> OperatorLimits {
    OperatorLimits { chunk: CHUNK, ..OperatorLimits::default() }
}

/// The node's lines, as podssh said them.
struct Lines;

impl Events for Lines {
    fn event(&self, event: Event) {
        match event.kind {
            pod_relay::reverse::spares::EVENT => spares::say(&event.text),
            _ => crate::session::budget::say(&event.text),
        }
    }
}

#[cfg(test)]
#[path = "reverse_tests.rs"]
mod tests;
