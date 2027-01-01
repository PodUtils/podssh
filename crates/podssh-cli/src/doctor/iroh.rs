//! The iroh road, in a build with the feature `iroh` (T-162, T-165): whether
//! a UDP socket binds here, whether each relay of the list answers `/ping`
//! through the proxy, and whether a datagram to the home relay comes back,
//! as the road's own probe finds it before it takes UDP (T-359). The first
//! relay that answers and takes the endpoint's upgrade is the home relay, as
//! for a node (T-1377); an endpoint with no UDP path has no other way in, so
//! with no such relay, the road has none.

use std::time::Duration;

use iroh::RelayUrl;
use pod_iroh::relays::{self, Source};
use podssh_ws::Trust;

use super::diagnosis::{met_of, Met, Of};
use super::Report;

/// A bind says only that a socket binds: whether a datagram leaves is the
/// line `iroh UDP out`.
pub(super) fn udp(report: &mut Report<'_>) {
    match pod_iroh::probe::udp() {
        Ok(addr) => report.ok("bind UDP", format!("bound {addr} and closed it, sending nothing")),
        Err(e) => report
            .ok("bind UDP", format!("refused: {}; the iroh road then uses its relay alone", podssh_ws::text::said(&e))),
    }
}

/// How long the probe's endpoint may take to close.
const CLOSE_LIMIT: Duration = Duration::from_secs(3);

/// The road's own probe of UDP: an endpoint on the home relay, as `podssh
/// ssh` makes it, with a key of its own that no file keeps, and the answer
/// that the road would take. Each answer is `ok`, as the relay alone is a
/// road that works; an endpoint that cannot start is the road's failure.
async fn udp_out(report: &mut Report<'_>, home: RelayUrl, trust: &Trust) {
    let opened = match crate::iroh_way::options() {
        Ok(mut options) => {
            options.relays = vec![home];
            options.trust = trust.clone();
            pod_iroh::endpoint::open(&options).await.map_err(|e| podssh_ws::text::said(&e))
        }
        Err(why) => Err(why),
    };
    match opened {
        Ok(opened) => {
            report.ok("iroh UDP out", opened.udp.to_string());
            let _ = tokio::time::timeout(CLOSE_LIMIT, opened.endpoint.close()).await;
        }
        Err(e) => report.fail("iroh UDP out", podssh_ws::text::said(&e)),
    }
}

/// `/ping` of each relay, in the order of the list, with the limit that the
/// road's own choice of a home relay gives each one; then the home relay.
pub(super) async fn relay(report: &mut Report<'_>, trust: &Trust) {
    let (list, source) = match crate::iroh_way::relays(None) {
        Ok(chosen) => chosen,
        Err(why) => {
            report.fail("iroh relays", why);
            return;
        }
    };
    let from = match source {
        // The net's relay members lead the table where they named an iroh relay (T-720).
        Source::Table if crate::relay_deployments::net_iroh_relays().is_empty() => "the built-in list".to_string(),
        Source::Table => "the net's relay members, then the built-in list".to_string(),
        Source::Variable | Source::Flag => relays::ENV.to_string(),
    };
    let mut home = None;
    let way = crate::iroh_way::way();
    for relay in &list {
        // The port too, when the URL gives one: two relays may share a host.
        let host = relay.host_str().unwrap_or_default();
        let label = match relay.port() {
            Some(port) => format!("iroh relay {host}:{port}"),
            None => format!("iroh relay {host}"),
        };
        // What its TLS met, beside the line, for the diagnosis (T-604).
        match relays::ping_kept(relay, trust, &way, relays::PING_LIMIT).await {
            Ok(pong) => {
                report.handshake(Of::Iroh, host, Met::Completed);
                let ms = pong.elapsed.as_millis();
                // A relay that wants a token is passed over, as the road does (T-1377): no
                // fault of this host, so it does not fail the run.
                if let Err(why) = crate::iroh_way::takes_upgrade(relay, trust, &way).await {
                    let why =
                        format!("/ping answered in {ms} ms, but the relay takes no session of this podssh: {why}");
                    report.unknown(&label, why);
                    continue;
                }
                report.ok(&label, format!("/ping answered in {ms} ms, certificate verified ({})", pong.way));
                home.get_or_insert_with(|| relay.clone());
            }
            // Each relay that does not answer is a fallback of the road that
            // does not work here.
            Err(missed) => {
                report.handshake(Of::Iroh, host, met_of(missed.cut));
                report.fail(&label, missed.why);
            }
        }
    }
    match home {
        Some(relay) => {
            report.ok("iroh home relay", format!("{relay}: the first of {from} that answered and takes a session"));
            udp_out(report, relay, trust).await;
        }
        None => report.fail("iroh home relay", format!("no relay of {from} takes a session")),
    }
}
