//! The bound of the node's first answer on the DERP road (T-1208). pod-derp
//! gives a link 6 s at each server and then tries the next server of the
//! list, so a node that is offline held a run for 6 s and a connection for
//! each server of Tailscale's fleets, with no line. Here the first link has
//! [`FIRST_ANSWER`] in all: then the road fails with a true line, and the
//! order of `node://NAME` tries its next road; `derp:TICKET`, whose one road
//! it is, ends. A link after a loss keeps pod-derp's own bounds: a resume of
//! `node://NAME` has its own, and the session lives at the node meanwhile.
//! Apart from `derp.rs`, for the length of that file.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use podssh_relay::derp::{Dialer, Link, Server};
use podssh_relay::session::client::{self, Outcome};
use podssh_relay::session::resume::{self, Next, Note};
use podssh_relay::session::{Ask, Ended, Hearing, OsEntropy, Settings};
use podssh_ws::text::said;
use tokio::io::{AsyncRead, AsyncWrite};

/// How long the DERP road waits for the node to answer its first link. A
/// live node's whole login took under 1.5 s; this lets the home server
/// have its full 6 s and a second server most of its own.
pub(crate) const FIRST_ANSWER: Duration = Duration::from_secs(15);

/// The line of a node that said nothing through `servers` in `limit`.
pub(crate) fn silent(servers: &[Server], limit: Duration) -> String {
    let through = match servers {
        [] => "its DERP server".to_string(),
        [home] => home.to_string(),
        [home, ..] => format!("{home} or the servers after it"),
    };
    format!("the node did not answer through {through} in {} s: it may be offline", limit.as_secs())
}

/// `link` in `limit`: its own answer, or the line of [`silent`].
pub(crate) async fn within<L, F>(link: F, limit: Duration, servers: &[Server]) -> Result<L, String>
where
    F: Future<Output = Result<L, String>>,
{
    match tokio::time::timeout(limit, link).await {
        Ok(answer) => answer,
        Err(_) => Err(silent(servers, limit)),
    }
}

/// The first link of `dialer` to its node, which the node answered in
/// `limit`; else why not. The attempt that ran out is dropped, which
/// resets its link and frees the dialer for the next.
pub(crate) async fn first_link(dialer: &Dialer, limit: Duration) -> Result<Link, String> {
    within(async { dialer.link().await.map_err(|e| said(&e)) }, limit, dialer.servers()).await
}

/// [`first_link`] in [`FIRST_ANSWER`]: the bound of each first link of a run.
pub(crate) async fn first(dialer: &Dialer) -> Result<Link, String> {
    first_link(dialer, FIRST_ANSWER).await
}

/// pod-derp's `carry_heard` from a `first` link that the caller got with
/// [`first_link`]: the layer's handshake on it, then a new link after each
/// lost one, until the session ends.
pub(crate) async fn carry<A, N>(
    dialer: &Dialer,
    first: Link,
    app: A,
    settings: Settings,
    note: N,
    hearing: Arc<Hearing>,
) -> Result<Outcome, String>
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
    N: FnMut(Note),
{
    let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.map_err(|e| said(&e))?;
    let client = client.with_hearing(hearing);
    let connect = |_: &Ended| async move {
        match dialer.link().await {
            Ok(link) => Next::Link(link),
            Err(why) => Next::Retry(said(&why)),
        }
    };
    Ok(resume::run(client, app, connect, note, &mut OsEntropy).await)
}

#[cfg(test)]
#[path = "derp_wait_tests.rs"]
mod tests;
