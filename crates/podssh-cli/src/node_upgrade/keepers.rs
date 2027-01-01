//! The keepers of a node's sessions, one for each kind of target, filled
//! with the sessions that the binary before this one handed over (T-668).

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use crate::net::door::older;
use pod_core::Prefixed;
use podssh_relay::e2e::{ends, hold};
use podssh_relay::session::handover::{Handed, Movable, Moved};
use podssh_relay::session::keep::Keeper;
use podssh_relay::session::pipe::Pipe;
use podssh_relay::session::SessionId;
use podssh_ws::dial::Stream;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

use super::{lock, say, HandOver, KEEPER, TAKEN};

impl<A> HandOver for Keeper<A>
where
    A: AsyncRead + AsyncWrite + Unpin + Send + Movable,
{
    fn hand_over(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<Handed>> + '_>> {
        Box::pin(self.hand_over_with(A::move_out))
    }
}

/// A keeper for the sessions of a node whose `restore` makes each target
/// from what moved; filled with the sessions that the binary before this
/// one handed over, and kept for the next handover.
fn keeper_with<A, R>(deadline: Duration, restore: R) -> Arc<Keeper<A>>
where
    A: AsyncRead + AsyncWrite + Unpin + Send + Movable,
    R: FnMut(SessionId, Moved) -> Result<A, String>,
{
    let keeper = Arc::new(Keeper::new(deadline).with_tell(podssh_relay::session::budget::told()));
    if let Some(handed) = lock(&TAKEN).take() {
        // The door says why it ended a session, once.
        for line in keeper.take_over(handed, restore).into_iter().filter(|line| !line.ends_with(older::SHUT)) {
            say(line);
        }
        // The sessions that wait with no link are forgotten at their
        // deadline, also when no new link comes to start the node's own sweep.
        podssh_relay::session::keep::sweep(&keeper, &AtomicBool::new(false));
    }
    *lock(&KEEPER) = Some(keeper.clone());
    keeper
}

/// The connection of a target, back in this binary's runtime.
fn connection(socket: std::net::TcpStream) -> Result<TcpStream, String> {
    socket.set_nonblocking(true).map_err(|e| format!("its connection: {}", podssh_ws::text::said(&e)))?;
    TcpStream::from_std(socket).map_err(|e| format!("its connection: {}", podssh_ws::text::said(&e)))
}

/// The keeper of a node whose sessions run the end-to-end channel.
pub(crate) fn channel_keeper(node: &ends::Node, deadline: Duration) -> Arc<Keeper<Pipe>> {
    let (node, ended) = (node.clone(), Arc::new(older::Ended::default()));
    let noted = ended.clone();
    let keeper = keeper_with(deadline, move |id, moved: Moved| {
        let channel = moved.channel.ok_or("it ran no end-to-end channel, which this node runs")?;
        // A binary that did not say what let the session in (T-1319).
        let channel = older::judged(channel, moved.socket.peer_addr().ok(), &node, id, &noted)?;
        hold::resume(id, &channel, connection(moved.socket)?, &crate::net::door::moved(&node, id))
    });
    if let Some(line) = ended.line() {
        say(line);
    }
    keeper
}

/// The keeper of a node of `--no-e2e`, whose sessions reach their target as
/// it is.
pub(crate) fn tcp_keeper(deadline: Duration) -> Arc<Keeper<Prefixed<Stream>>> {
    keeper_with(deadline, |_, moved: Moved| match moved.channel {
        Some(_) => Err("it ran the end-to-end channel, which --no-e2e turns off".to_string()),
        // Only plain TCP with no byte given back moves, so none is lost here.
        None => connection(moved.socket).map(|tcp| Prefixed::new(Vec::new(), Stream::Tcp(tcp))),
    })
}

/// The keeper of a node whose sessions' targets do not move (UDP flows):
/// each handed session ends at its resume, with why.
pub(crate) fn pipe_keeper<A: AsyncRead + AsyncWrite + Unpin + Send + Movable>(deadline: Duration) -> Arc<Keeper<A>> {
    keeper_with(deadline, |_, _| Err("this node's targets do not move".to_string()))
}
