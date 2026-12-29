//! What a client of a warm machine holds beside its channel: the place of its
//! session or its stream, its connection, and the last look at the lock.

use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::warm::sessions::{self, Russh};
use podssh_ssh::warm::upstream::{self, Refused};

use super::gate::Gate;
use super::inner::Used;
use super::link::ssh::Work;
use super::link::Conn;
use super::pool::{Ssh, WarmConn};

/// A connection with work is asked every 3 s: with no byte for this long it
/// does not answer.
const SILENT: Duration = Duration::from_secs(5);

/// How long `conn` answers nothing, with work on it.
fn silence(conn: &WarmConn) -> Option<Duration> {
    Some(conn.last_heard().elapsed()).filter(|quiet| *quiet > SILENT)
}

/// The place of a session, as its client holds it, and its connection.
pub(super) struct Held {
    pub _place: sessions::Place<Russh<Ssh>>,
    pub _inner: Option<Used>,
    pub conn: Arc<WarmConn>,
    pub gate: Arc<Gate>,
}

impl upstream::Place for Held {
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
