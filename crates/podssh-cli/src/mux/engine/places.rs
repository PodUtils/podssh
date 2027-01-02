//! What a client of a warm machine holds beside its channel: the place of its
//! session or its stream, its connection, and the last look at the lock.

use std::sync::{Arc, Weak};
use std::time::Duration;

use futures_util::future::BoxFuture;
use podssh_ssh::warm::sessions::{self, Russh};
use podssh_ssh::warm::upstream::{self, Refused};

use super::gate::Gate;
use super::inner::Used;
use super::link::ssh::Work;
use super::link::Link;
use super::pool::{Ssh, WarmConn, Warmer};
use super::sent::{Receipt, Sent};
use super::silent::{kept, silence};
use crate::mux::home::pending::{Pending, Written};

/// The place of a session, as its client holds it, and its connection.
pub(super) struct Held {
    /// Its id on its way to the disk, and there.
    pub written: Option<Written>,
    pub pending: Option<Pending>,
    pub deadline: Option<tokio::time::Instant>,
    pub _command: super::pool::answered::Command,
    pub id: Option<String>,
    pub sent: Arc<Sent>,
    pub link: Weak<Link<Warmer>>,
    pub receipt: Option<Receipt>,
    pub _place: sessions::Place<Russh<Ssh>>,
    pub _inner: Option<Used>,
    pub conn: Arc<WarmConn>,
    pub gate: Arc<Gate>,
}

impl upstream::Place for Held {
    fn upload_meter(&self) -> Option<upstream::Meter> {
        let ssh = self._inner.as_ref().map_or(&self.conn.ssh, |used| &used.inner.ssh);
        ssh.0.upload_meter()
    }

    fn ready(&mut self) -> BoxFuture<'_, Result<(), Refused>> {
        Box::pin(async {
            if let Some(written) = self.written.take() {
                self.pending = Some(written.done().await?);
            }
            Ok(())
        })
    }

    fn admit(&mut self) -> Result<(), Refused> {
        if self.deadline.is_some_and(|at| at <= tokio::time::Instant::now()) {
            return Err(expired());
        }
        // A client can hold a lease while the mux replaces its connection.
        if !self.link.upgrade().is_some_and(|link| link.takes(&self.conn))
            || self.conn.ssh.is_closed()
            || self._inner.as_ref().is_some_and(|used| !self.conn.inners.takes(used))
        {
            return Err(Refused::new(
                "connection_lost",
                upstream::Kind::Retry,
                "the connection changed before dispatch",
            ));
        }
        let link = self.link.clone();
        let conn = self.conn.clone();
        let quiet = Box::new(move || {
            // The replacement connection can answer while this one waits for its road.
            !link.upgrade().is_some_and(|link| link.takes(&conn)) || silence(&conn).is_some()
        });
        self.receipt = Some(self.sent.admit(self.id.take(), quiet).ok_or_else(|| {
            Refused::new("not_running", upstream::Kind::Refused, "the mux is ending; nothing was sent")
        })?);
        if let Some(pending) = &mut self.pending {
            pending.admitted = true;
        }
        Ok(())
    }

    fn started(&self) {
        if let Some(receipt) = &self.receipt {
            receipt.started();
        }
    }

    fn over(&self) {
        if let Some(receipt) = &self.receipt {
            if let Some(pending) = &self.pending {
                pending.over();
            }
            receipt.over();
        }
    }

    fn silence(&self) -> Option<Duration> {
        silence(&self.conn)
    }

    fn kept(&self) -> Option<String> {
        kept(&self.conn)
    }

    fn check(&self) -> BoxFuture<'_, Result<upstream::Permission, Refused>> {
        Box::pin(self.gate.permission())
    }

    fn allows(&self) -> Result<(), Refused> {
        self.gate.check()
    }
}

pub(super) fn expired() -> Refused {
    Refused::new("sessions_full", upstream::Kind::Retry, "the command was still waiting to be sent at its deadline")
}

pub(super) fn ending() -> Refused {
    Refused::new("not_running", upstream::Kind::Refused, "the mux is ending")
}

/// The place of a stream, which the connection counts as work.
pub(super) struct Stream {
    pub sent: Arc<Sent>,
    pub _work: Work,
    pub conn: Arc<WarmConn>,
    pub gate: Arc<Gate>,
}

impl upstream::Place for Stream {
    fn silence(&self) -> Option<Duration> {
        silence(&self.conn)
    }

    fn kept(&self) -> Option<String> {
        kept(&self.conn)
    }

    fn check(&self) -> BoxFuture<'_, Result<upstream::Permission, Refused>> {
        Box::pin(async {
            let permission = self.gate.permission().await?;
            if self.sent.is_shut() {
                return Err(ending());
            }
            Ok(permission)
        })
    }

    fn allows(&self) -> Result<(), Refused> {
        if self.sent.is_shut() {
            return Err(ending());
        }
        self.gate.check()
    }
}

/// A far listener can bind after the caller has left. Keep its receipt until a reply.
pub(super) struct Listener {
    pub sent: Arc<Sent>,
    pub gate: Arc<Gate>,
    pub receipt: Option<Receipt>,
}

impl upstream::Place for Listener {
    fn check(&self) -> BoxFuture<'_, Result<upstream::Permission, Refused>> {
        Box::pin(self.gate.permission())
    }

    fn admit(&mut self) -> Result<(), Refused> {
        self.receipt = Some(self.sent.admit(None, Box::new(|| false)).ok_or_else(ending)?);
        Ok(())
    }

    fn over(&self) {
        if let Some(receipt) = &self.receipt {
            receipt.over();
        }
    }
}
