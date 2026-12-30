//! The bound of the node's answer on the DERP road (T-1208, T-1263). pod-derp
//! gives a link 6 s at each server and then tries the next server of the
//! list, so a node that is offline held a run for 6 s and a connection for
//! each server of Tailscale's fleets. Each dialer of podssh is made with
//! pod-derp's own bound of [`FIRST_ANSWER`] across its servers: then the road
//! fails with pod-derp's line, and the order of `node://NAME` tries its next
//! road; `derp:TICKET`, whose one road it is, ends. pod-derp says each server
//! missed as an event, which goes to `-v`; a `NOT_HERE` of the ticket's own
//! server ends the attempt at once. A link after a loss has the same bound,
//! and the layer asks again after its backoff while the session lives at the
//! node. `ConnectTimeout` takes the bound when it is the smaller (T-1278).
//! Apart from `derp.rs`, for the length of that file.

use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Failure};
use podssh_relay::derp::dial::Dial;
use podssh_relay::derp::{self, Dialer, Link, Server, Ticket};
use podssh_relay::session::client::{self, Outcome};
use podssh_relay::session::resume::{self, Next, Note};
use podssh_relay::session::{Ask, Ended, Hearing, OsEntropy, Settings};
use podssh_ws::text::said;
use tokio::io::{AsyncRead, AsyncWrite};

/// How long the DERP road waits for the node to answer a link, across the
/// servers. A live node's whole login took under 1.5 s; this lets the home
/// server have its full 6 s and a second server most of its own.
pub(crate) const FIRST_ANSWER: Duration = Duration::from_secs(15);

/// The dialer of the node of `ticket` over `servers` by `dial`, each link
/// in `bound` across the servers; its events, each server missed among them,
/// go to `say`.
pub(crate) fn bounded(
    ticket: &Ticket,
    servers: &[Server],
    dial: Dial,
    say: derp::Say,
    bound: Duration,
) -> Result<Dialer, String> {
    let dialer = Dialer::with_servers(ticket, servers.to_vec(), dial, derp::events(say), derp::names());
    dialer.map(|dialer| dialer.with_bound(bound)).map_err(|e| said(&e))
}

/// The bound of the DERP road's wait for the node (T-1278): the smaller of
/// the road's own [`FIRST_ANSWER`] and `ConnectTimeout`, and which of them
/// it is, so that the line past it says who ended the wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bound {
    pub limit: Duration,
    /// `ConnectTimeout` of the run, when it was given: it set `limit` when
    /// it is the smaller; else the road's own bound did.
    pub connect: Option<Duration>,
}

impl Bound {
    /// The road's own bound, for a road that no `ConnectTimeout` reaches.
    // The record's DERP legs take it, in a build with the iroh road alone.
    #[cfg_attr(not(feature = "iroh"), allow(dead_code))]
    pub(crate) const OWN: Bound = Bound { limit: FIRST_ANSWER, connect: None };

    /// The bound under `connect`, the run's `ConnectTimeout` when given. A
    /// tie is the road's own: `ConnectTimeout` was no shorter.
    pub(crate) fn of(connect: Option<Duration>) -> Bound {
        match connect {
            Some(connect) if connect < FIRST_ANSWER => Bound { limit: connect, connect: Some(connect) },
            _ => Bound { limit: FIRST_ANSWER, connect },
        }
    }

    /// Whether `ConnectTimeout` is what bounds the wait.
    pub(crate) fn by_connect_timeout(&self) -> bool {
        self.connect.is_some_and(|connect| connect < FIRST_ANSWER)
    }

    /// pod-derp's `line` of a failure of `class`, and, when the bound ended
    /// the wait (the class `Timeout`), which bound it was.
    pub(crate) fn tagged(&self, class: Class, line: String) -> String {
        if class != Class::Timeout {
            return line;
        }
        match self.connect {
            Some(_) if self.by_connect_timeout() => format!("{line} (ConnectTimeout)"),
            Some(connect) => {
                let (own, set) = (FIRST_ANSWER.as_secs(), connect.as_secs());
                format!("{line} (the road's own bound of {own} s; ConnectTimeout is {set} s)")
            }
            None => line,
        }
    }

    /// pod-derp's timeout line when the whole login deadline wins the timer race.
    pub(crate) fn expired(&self, first: &Server) -> String {
        let seconds = self.limit.as_secs();
        self.tagged(
            Class::Timeout,
            format!(
                "the node did not answer through {first} or the servers after it in {seconds} s: it may be offline"
            ),
        )
    }

    fn said(&self, failure: &Failure) -> String {
        self.tagged(failure.class, said(failure))
    }
}

/// The first link of `dialer` to its node, which the node answered in the
/// dialer's bound; else pod-derp's one line of why not: the bound ran out
/// ("it may be offline", with the bound that ran out: `bound`), the node is
/// not at its home server (`NOT_HERE`), or no server took the link. The
/// attempt that ran out is dropped, which resets its link and frees the
/// dialer for the next.
pub(crate) async fn first(dialer: &Dialer, bound: Bound) -> Result<Link, String> {
    dialer.link().await.map_err(|e| bound.said(&e))
}

/// pod-derp's `carry_heard` from a `first` link that the caller got with
/// [`first`]: the layer's handshake on it, then a new link after each lost
/// one, until the session ends.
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
    let client = crate::ssh::transport::carriage::begins(client.with_hearing(hearing), &settings);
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
