//! The one SSH connection of a mux, as the engine holds it: the hops to the
//! host, logged in on any road of `podssh ssh`. Today the engine ends when
//! it does; a link that connects again takes the place of this file's
//! [`Conn::open`] and [`Conn::closed`], and gives the pool a new one.

use std::ops::Deref;
use std::sync::Arc;

use podssh_ssh::{Connection, Log};

use crate::ssh::resolve::Resolved;

/// The connection to the host, with the hops that carry it.
#[derive(Clone)]
pub(super) struct Conn {
    hops: Arc<Vec<Connection>>,
    last: usize,
}

impl Deref for Conn {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.hops[self.last]
    }
}

impl Conn {
    /// Connect and log in; each failure is said on `log`.
    pub(super) async fn open(resolved: &Resolved, log: &Arc<Log>) -> Option<Conn> {
        let hops = crate::job::far::connect(resolved, log).await?;
        let last = hops.len().checked_sub(1)?;
        Some(Conn { hops: Arc::new(hops), last })
    }

    /// A connection that the link made.
    pub(super) fn of(hops: Arc<Vec<Connection>>) -> Conn {
        let last = hops.len() - 1;
        Conn { hops, last }
    }

    /// Until the connection has ended.
    pub(super) async fn closed(&self) {
        podssh_ssh::local::closed(self).await;
    }

    /// Say goodbye on each hop.
    pub(super) async fn end(&self) {
        podssh_ssh::run::disconnect_all(&self.hops).await;
    }
}
