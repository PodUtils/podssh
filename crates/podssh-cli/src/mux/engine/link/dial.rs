//! The one dial of a link: its step, and its try over one way.

use super::*;

impl<D: Dialer> Actor<D> {
    /// The next step of the dial; never, with none.
    pub(super) async fn dialing(dial: &mut Option<Dial<D::Conn>>) -> Stepped<D::Conn> {
        match dial {
            None => std::future::pending().await,
            Some(Dial { step: Step::Queued(slot), .. }) => Stepped::Slot(slot.await),
            Some(Dial { step: Step::Runs { since, try_ }, .. }) => {
                let result = try_.await;
                Stepped::Done { since: *since, result }
            }
        }
    }

    /// The try over `way`, within the limit; its place is given back at its
    /// end.
    pub(super) fn try_(&self, way: usize, ticket: Ticket) -> BoxFuture<'static, Result<D::Conn, DialFailed>> {
        let (dialer, limit) = (self.dialer.clone(), self.settings.dial_limit);
        Box::pin(async move {
            let dialed = dialer.dial(way);
            let result = if limit.is_zero() {
                dialed.await
            } else {
                tokio::time::timeout(limit, dialed).await.unwrap_or_else(|_| {
                    Err(DialFailed {
                        code: "dial_timeout",
                        kind: Kind::Retry,
                        text: format!("no connection within {} s", limit.as_secs()),
                        exit_code: None,
                    })
                })
            };
            drop(ticket);
            result
        })
    }
}
