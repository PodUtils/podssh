//! A session whose caller bounds the dial and the first greeting of each road.

use podssh_relay::session::{
    client::{self, Client, Outcome, Rewound},
    resume::{self, Next, Note},
    Ended, OsEntropy,
};
use std::future::Future;
use tokio::io::{AsyncRead, AsyncWrite};

/// The caller races on demand and does not offer a move in the background.
pub(crate) async fn run<L, A, C, F, N>(client: Client<L>, app: A, connect: C, note: N) -> Outcome
where
    L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    A: AsyncRead + AsyncWrite + Unpin + Send,
    C: FnMut(&Ended) -> F,
    F: Future<Output = Next<L>>,
    N: FnMut(Note),
{
    let (_, offers) = tokio::sync::mpsc::channel(1);
    resume::run_with_offers(client, app, connect, note, &mut OsEntropy, Some(resume::Roads::new(offers))).await
}

/// Keep the first bytes for the handshake. The greeting has its own clock
/// even when the link took most of its dial timeout to open.
pub(crate) async fn greeted<L: AsyncRead + Unpin>(link: L) -> Next<Rewound<L>> {
    match client::greeted(link).await {
        Ok(greeted) => match greeted.unheard() {
            Some(why) => Next::Retry(why.to_string()),
            None => Next::Link(greeted.rewound()),
        },
        Err(e) => Next::Retry(podssh_ws::text::said(&e)),
    }
}
