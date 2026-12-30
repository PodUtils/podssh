//! What a client of a warm machine holds beside its channel: the place of its
//! session or its stream, its connection, and the last look at the lock.

use std::sync::{Arc, Weak};
use std::time::Duration;

use podssh_ssh::warm::sessions::{self, Russh};
use podssh_ssh::warm::upstream::{self, Refused};

use super::gate::Gate;
use super::inner::Used;
use super::link::ssh::Work;
use super::link::{Conn, Link};
use super::pool::{Ssh, WarmConn, Warmer};
use super::sent::{Receipt, Sent};

/// A connection with work is asked every 3 s: with no byte for this long it
/// does not answer.
const SILENT: Duration = Duration::from_secs(5);

/// How long `conn` answers nothing, with work on it.
fn silence(conn: &WarmConn) -> Option<Duration> {
    Some(conn.last_heard().elapsed()).filter(|quiet| *quiet > SILENT)
}

/// The place of a session, as its client holds it, and its connection.
pub(super) struct Held {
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
    fn admit(&mut self) -> Result<(), Refused> {
        let link = self.link.clone();
        let conn = self.conn.clone();
        let quiet = Box::new(move || {
            // The replacement connection can answer while this one waits for its road.
            !link.upgrade().is_some_and(|link| link.takes(&conn)) || silence(&conn).is_some()
        });
        self.receipt = Some(self.sent.admit(self.id.take(), quiet).ok_or_else(|| {
            Refused::new("not_running", upstream::Kind::Refused, "the mux is ending; nothing was sent")
        })?);
        Ok(())
    }

    fn started(&self) {
        if let Some(receipt) = &self.receipt {
            receipt.started();
        }
    }

    fn over(&self) {
        if let Some(receipt) = &self.receipt {
            receipt.over();
        }
    }

    fn silence(&self) -> Option<Duration> {
        silence(&self.conn)
    }

    fn allows(&self) -> Result<(), Refused> {
        self.gate.check()
    }
}

/// The place of a stream, which the connection counts as work.
pub(super) struct Stream {
    pub _work: Work,
    pub conn: Arc<WarmConn>,
    pub gate: Arc<Gate>,
}

impl upstream::Place for Stream {
    fn silence(&self) -> Option<Duration> {
        silence(&self.conn)
    }

    fn allows(&self) -> Result<(), Refused> {
        self.gate.check()
    }
}
