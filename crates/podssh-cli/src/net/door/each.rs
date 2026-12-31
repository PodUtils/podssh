//! `pod-relay`'s handler of the channel with a node of its own for each
//! session ([`super::seated`]).

use std::sync::Arc;
use std::time::Duration;

use podssh_relay::e2e::ends::Node;
use podssh_relay::e2e::legs::Frames;
use podssh_relay::reverse::node::Admit;
use podssh_relay::reverse::{self, Handler, Opening, Said, SessionId};
use tokio::io::DuplexStream;

/// A handler whose sessions run the channel over the sessions of `inner`.
pub struct E2e<H: Handler> {
    inner: Arc<H>,
    node: Node,
}

impl<H: Handler> E2e<H> {
    pub fn new(inner: H, node: Node) -> E2e<H> {
        E2e { inner: Arc::new(inner), node }
    }

    fn one(&self) -> reverse::E2e<Shared<H>> {
        reverse::E2e::new(Shared(self.inner.clone()), super::seated(&self.node))
    }
}

impl<H: Handler> Handler for E2e<H> {
    type Stream = DuplexStream;

    fn open(&self, id: SessionId) -> Opening<DuplexStream> {
        self.one().open(id)
    }

    fn open_admitted(&self, id: SessionId, admit: Admit) -> Opening<DuplexStream> {
        self.one().open_admitted(id, admit)
    }

    fn queue_bytes(&self) -> usize {
        self.inner.queue_bytes()
    }

    /// The sessions share the node's tokens of one leg.
    fn registers(&self, frames: Option<Frames>) {
        self.node.leases.attach(frames);
    }

    fn spent(&self, digest: &str) {
        self.node.leases.spent(digest);
    }

    fn liveness(&self, pace: Option<Duration>) {
        self.inner.liveness(pace);
    }

    fn window(&self, published: Option<usize>) {
        self.inner.window(published);
    }

    fn limits_said(&self, said: Said) {
        self.inner.limits_said(said);
    }

    fn backpressure(&self) {
        self.inner.backpressure();
    }
}

/// The inner handler, which the sessions share: `pod-relay`'s asks it for a
/// session's target alone.
struct Shared<H>(Arc<H>);

impl<H: Handler> Handler for Shared<H> {
    type Stream = H::Stream;

    fn open(&self, id: SessionId) -> Opening<H::Stream> {
        self.0.open(id)
    }
}
