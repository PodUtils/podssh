//! What the life of a machine's process needs of the engine that holds the
//! connection. The life (`life.rs`, `takeover.rs`) owns the name, the local
//! stream and the hand-over; the engine owns the connection, the commands
//! and the tunnels.

use std::future::Future;
use std::pin::Pin;

use serde_json::Value;

use super::log::Log;
use super::place::Home;
use super::registry::{Machine, Tunnel};
use super::slots::Slots;
use super::status::{MachineStatus, TunnelStatus};
use super::wire::Talk;

pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What a machine's process is started with.
pub struct Plan {
    pub home: Home,
    pub machine: Machine,
    pub tunnels: Vec<Tunnel>,
    pub slots: Slots,
    pub log: Log,
}

pub trait Engine: Send + Sync + 'static {
    /// Start to connect, and go on for ever. The tunnels wait for
    /// `serve_tunnels`, as the process before may still hold their ports.
    fn start(plan: Plan) -> Self
    where
        Self: Sized;

    fn status(&self) -> MachineStatus;
    fn tunnels(&self) -> Vec<TunnelStatus>;

    /// Until the first connection is up; an error when it is refused for good.
    fn connected(&self) -> Later<'_, Result<(), String>>;

    /// Serve the standing tunnels, now and after each new connection.
    fn serve_tunnels(&self);

    /// Take no new connection of a tunnel and free each port; done once they
    /// are free. The connections that are open go on.
    fn hold_tunnels(&self) -> Later<'_, ()>;

    /// The entry of this machine was changed: use the new one, and drop the
    /// connection where its key or its way is another.
    fn change(&self, machine: Machine, tunnels: Vec<Tunnel>);

    /// The commands and streams that run, those of the tunnels included.
    fn busy(&self) -> usize;

    /// A client whose first request the life does not know: `exec` and the
    /// others. It is counted as busy by the engine while it runs.
    fn client(&self, talk: Talk, first: Value) -> Later<'_, ()>;

    /// The end: close the connection in order.
    fn end(&self) -> Later<'_, ()>;
}
