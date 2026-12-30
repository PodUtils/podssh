//! The health of a node's roads on the iroh road's runner (T-1075), for
//! `podssh status`: the iroh road from its endpoint's own status of its home
//! relays, and the pair's road and the DERP road beside it as on their
//! other runners (`node_health`). A node's alone: `podssh chat --listen`
//! runs the same roads and keeps no file.

use iroh::{Endpoint, Watcher as _};
use tokio::task::JoinHandle;

use crate::node_health::{self, Look, State, DERP, PAIR};

/// The watch of the home relays; it ends when this is dropped.
pub(crate) struct Watch(Option<JoinHandle<()>>);

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(task) = self.0.take() {
            task.abort();
        }
    }
}

/// Keep the roads of the node `label` (none for chat), and follow the iroh
/// road's home relays until the endpoint closes. `udp`: the endpoint keeps
/// UDP sockets for direct paths, as its probe at the start found.
pub(crate) fn start(node: bool, label: &str, endpoint: &Endpoint, udp: bool) -> Watch {
    if !node {
        return Watch(None);
    }
    node_health::keep(label);
    let endpoint = endpoint.clone();
    Watch(Some(tokio::spawn(async move {
        let mut watcher = endpoint.home_relay_status();
        let closed = endpoint.closed();
        tokio::pin!(closed);
        let mut now = watcher.get();
        loop {
            let looks: Vec<Look> = now
                .iter()
                .map(|status| Look {
                    host: status.url().host_str().unwrap_or_default().to_string(),
                    connected: status.is_connected(),
                    error: status.last_error().map(|e| pod_core::text::one_line(&podssh_ws::text::said(&e))),
                })
                .collect();
            node_health::iroh_look(&looks, udp);
            now = tokio::select! {
                () = &mut closed => return,
                next = watcher.updated() => match next {
                    Ok(next) => next,
                    // The endpoint is gone: its relays change no more.
                    Err(_) => return,
                },
            };
        }
    })))
}

/// The pair's road's lines, its health told beside them for a node; chat's
/// lines alone.
pub(crate) fn pair_say(node: bool, label: &str, say: crate::node_expiry::Say) -> crate::node_expiry::Say {
    match node {
        true => node_health::pair_say(label, say),
        false => say,
    }
}

/// The pair's road ended for good: its line, and its state.
pub(crate) fn pair_ended<S: Fn(String)>(say: &S, why: &str) {
    node_health::tell(PAIR, State::Ended, Some(why));
    say(format!("the pair's road ended: {why}; the iroh road goes on"));
}

/// The DERP road did not come online: it is not retried, so it ended.
pub(crate) fn derp_ended<S: Fn(String)>(say: &S, why: &str) {
    node_health::tell(DERP, State::Ended, Some(why));
    say(format!("the DERP road: {why}; the other roads go on"));
}
