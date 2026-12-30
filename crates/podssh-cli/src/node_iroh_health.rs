//! The iroh road of a node, from its relay to its health (T-1075, T-1377):
//! the choice of a home relay, one attempt of an endpoint there, and the
//! watch of the endpoint's connection to it, for the node's lines, its
//! record and `podssh status`. A lost relay does not end the endpoint, whose
//! own loop dials it again: the direct paths and the sessions stay.

use std::time::Duration;

use iroh::{Endpoint, RelayUrl, Watcher as _};
use pod_iroh::{
    ticket,
    version::{self, Offline},
    Options,
};

use crate::exitmap::Fault;
use crate::node_health::start::Start;
use crate::node_health::{self, Look, IROH};
use crate::node_record::{Say, Tell};
use crate::relay_settings::Refusal;

/// How long an endpoint may take to have a home relay: with none, no client
/// can reach it.
const ONLINE_LIMIT: Duration = Duration::from_secs(30);

/// The home relay: the first of `relays` that answers `/ping` and takes the
/// upgrade, as the ping alone names a relay that then refuses the endpoint
/// for its 30 s. The last that answers is not asked, since nothing comes
/// after it, and its refusal of this iroh keeps its own notice (T-348). With
/// none, all of them, for iroh's own probes. Then why each was passed over.
async fn candidates(relays: &[RelayUrl], trust: &podssh_ws::Trust, way: &pod_ws::Way) -> (Vec<RelayUrl>, Vec<String>) {
    let mut remaining = relays;
    let mut missed = Vec::new();
    while !remaining.is_empty() {
        let (home, failures) = pod_iroh::relays::home(remaining, trust, way).await;
        remaining = &remaining[failures.len()..];
        missed.extend(failures);
        let Some((relay, rest)) = remaining.split_first() else { break };
        if rest.is_empty() {
            return (home, missed);
        }
        match crate::iroh_way::takes_upgrade(relay, trust, way).await {
            Ok(()) => return (home, missed),
            Err(why) => missed.push(why),
        }
        remaining = rest;
    }
    (relays.to_vec(), missed)
}

/// One attempt of the road, [`attempt`]. After one that failed, the next
/// begins behind the relay that it took.
pub(crate) async fn connect(
    options: &mut Options,
    relays: &mut [RelayUrl],
    way: &pod_ws::Way,
    say: &Say,
    first: bool,
) -> Result<(Endpoint, RelayUrl, bool), Refusal> {
    let connected = attempt(options, relays, way, say, first).await;
    let took = relays.iter().position(|relay| Some(relay) == options.relays.first());
    if let (Err(_), Some(index)) = (&connected, took) {
        relays.rotate_left(index + 1);
    }
    connected
}

/// An endpoint with a home relay of `relays`, that relay, and whether the
/// endpoint keeps UDP for direct paths. The `first` attempt says what it
/// found on its way.
async fn attempt(
    options: &mut Options,
    relays: &[RelayUrl],
    way: &pod_ws::Way,
    say: &Say,
    first: bool,
) -> Result<(Endpoint, RelayUrl, bool), Refusal> {
    let trust = &options.trust;
    let (home, missed) = candidates(relays, trust, way).await;
    options.relays = home;
    if first && !missed.is_empty() {
        say(format!("iroh relays passed over: {}", missed.join("; ")));
    }
    let opened = Box::pin(pod_iroh::endpoint::open(options)).await.map_err(|e| {
        let message = podssh_ws::text::said(&e);
        match &e {
            // A proxy's name that does not resolve now may resolve later.
            pod_iroh::endpoint::BindError::Proxy(why)
                if why.starts_with("could not resolve") || why.ends_with("has no address") =>
            {
                Refusal { message, code: Fault::RelayUnreachable.code() }
            }
            pod_iroh::endpoint::BindError::Iroh(_) => Refusal { message, code: Fault::RelayUnreachable.code() },
            _ => Refusal::config(message),
        }
    })?;
    if first {
        for line in std::iter::once(opened.udp.to_string()).chain(opened.quic_lines()) {
            say(line);
        }
    }
    let endpoint = opened.endpoint;
    let remedy = crate::iroh_way::REMEDY;
    let refused = match version::online(&endpoint, ONLINE_LIMIT, trust, way, remedy).await {
        Ok(()) => None,
        Err(Offline::Refused(notice)) => Some(notice),
        Err(Offline::TimedOut) => version::refusal(&options.relays, trust, way, remedy).await,
    };
    if let Some(relay) = endpoint.home_relay_status().get().iter().find(|s| s.is_connected()).map(|s| s.url().clone()) {
        return Ok((endpoint, relay, opened.udp.keeps_udp()));
    }
    let message = refused.unwrap_or_else(|| {
        let last =
            endpoint.home_relay_status().get().iter().find_map(|s| s.last_error().map(|e| podssh_ws::text::said(&e)));
        let why = last.or_else(|| missed.into_iter().next()).unwrap_or_else(|| "no home connection".into());
        format!(
            "no iroh relay answered within {} s ({why}); podssh doctor checks the way to them",
            ONLINE_LIMIT.as_secs()
        )
    });
    let _ = tokio::time::timeout(super::node_iroh::CLOSE_LIMIT, endpoint.close()).await;
    Err(Refusal { message, code: Fault::RelayUnreachable.code() })
}

/// Tell each change of the endpoint's connection to its home relays, until
/// the endpoint is gone.
pub(crate) async fn follow(endpoint: &Endpoint, mut relay: RelayUrl, udp: bool, start: &Start, tell: &Tell, say: &Say) {
    let mut watcher = endpoint.home_relay_status();
    let mut now = watcher.get();
    loop {
        let looks: Vec<Look> = now
            .iter()
            .map(|s| Look {
                host: s.url().host_str().unwrap_or_default().to_string(),
                connected: s.is_connected(),
                error: s.last_error().map(|e| pod_core::text::one_line(&podssh_ws::text::said(&e))),
            })
            .collect();
        node_health::iroh_look(&looks, udp);
        if let Some(home) = now.iter().find(|s| s.is_connected()) {
            if home.url() != &relay {
                relay = home.url().clone();
                tell.relay(relay.clone());
                say(format!("the home relay changed; the ticket is now {}", ticket::of(endpoint, &relay)));
            }
            start.change(IROH, true, &format!("online at the iroh relay {relay}"));
        } else {
            let why = looks.iter().find_map(|l| l.error.as_deref()).unwrap_or("its connection ended");
            start.change(IROH, false, &format!("the iroh relay {}: {why}", relay.host_str().unwrap_or_default()));
        }
        now = match watcher.updated().await {
            Ok(next) => next,
            // The endpoint is gone: its relays change no more.
            Err(_) => return,
        };
    }
}
