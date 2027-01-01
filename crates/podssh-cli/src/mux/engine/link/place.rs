//! What a link asks of its home for a dial: a place, and what it tells of the
//! dial while it holds one.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::BoxFuture;

/// A place to dial in; it is given back when dropped.
pub(crate) type Ticket = Box<dyn Place>;

pub(crate) trait Place: Send {
    /// Its start is over, and what it loads from here on is little.
    fn started(&mut self) {}

    /// It hangs: it holds nobody else up from here on.
    fn hangs(&mut self) {}

    /// The dial came to its end, and `connected` or not.
    fn ended(self: Box<Self>, _connected: bool) {}
}

impl Place for () {}

/// What a dial loads: the SSH server, where this end knows it, and the helper
/// or the relay that it goes through.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Toward {
    pub server: Option<String>,
    pub through: Option<String>,
}

impl Toward {
    pub(crate) fn shares(&self, other: &Toward) -> bool {
        self.server.is_some() && self.server == other.server || self.through.is_some() && self.through == other.through
    }
}

/// The commands that wait for the connection now.
#[derive(Clone, Default)]
pub(crate) struct Hurry(Arc<AtomicUsize>);

impl Hurry {
    pub(crate) fn is(&self) -> bool {
        self.0.load(Ordering::SeqCst) > 0
    }

    /// One more, until it drops.
    pub(crate) fn one(&self) -> Hurried {
        self.0.fetch_add(1, Ordering::SeqCst);
        Hurried(self.0.clone())
    }
}

pub(crate) struct Hurried(Arc<AtomicUsize>);

impl Drop for Hurried {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The dials that a home does at once.
pub(crate) trait Slots: Send + Sync + 'static {
    fn take(&self, toward: Toward, hurry: Hurry) -> BoxFuture<'_, Ticket>;
}
