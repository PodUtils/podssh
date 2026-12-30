//! Only a unanimous absence before a greeting allows another first race.

use super::*;
use crate::ssh::login_wait::{notice, offline_close, LoginWait};

type DerpDialers = (Option<(Dialer, bool)>, Option<crate::ssh::derp_first::Search>);

pub(super) fn derp(
    road: Option<&crate::ssh::derp::Road>,
    trust: &Trust,
    log: &Arc<Log>,
    shown: &str,
    bound: crate::ssh::derp::wait::Bound,
    wait: LoginWait,
) -> Result<DerpDialers, String> {
    let Some(road) = road else { return Ok((None, None)) };
    let make = |servers: &[_]| crate::ssh::derp::dialer(&road.ticket, servers, trust, log, shown, bound);
    let normal = make(&road.servers)?;
    let cold = if wait.enabled() { crate::ssh::derp_first::Search::new(normal.servers(), make)? } else { None };
    Ok((Some((normal, road.asked)), cold))
}

fn absent(kinds: &[Kind], lost: &[String], pair_close: bool) -> bool {
    let mut tried = false;
    for (kind, why) in kinds.iter().zip(lost) {
        if why.starts_with(probe::NOT_TRIED) {
            continue;
        }
        tried = true;
        let offline = match kind {
            Kind::Derp | Kind::Record("the DERP road of its record") => {
                why.starts_with("the node did not answer through ")
                    || why.starts_with("the node is not connected to its DERP server ")
                    || why.strip_prefix("no link to the node: ").is_some_and(|misses| {
                        misses.split("; ").all(|miss| {
                            miss.ends_with(": the node did not answer at its DERP server within 6 s")
                                || miss.ends_with(": the DERP server does not know the far end")
                        })
                    })
            }
            Kind::Pair => {
                pair_close
                    || matches!(
                        why.as_str(),
                        "the relay refused the session: HTTP 503: reverse: node unavailable"
                            | "the relay refused the session: HTTP 503: reverse: node offline"
                    )
            }
            Kind::Member => why.split_once(": ").is_some_and(|(_, reply)| {
                reply == "the relay answered 404: /v1/leg/: no node of that key is joined here"
            }),
            Kind::Transit => why.starts_with("no node met this client at the transit relay "),
            Kind::Piping => why.starts_with("no node took the hello at "),
            _ => false,
        };
        if !offline {
            return false;
        }
    }
    tried
}

impl Roads<'_> {
    pub(super) async fn login(
        &self,
        wait: LoginWait,
        shown: &str,
        log: &Log,
    ) -> Result<(client::Rewound<Road>, Vec<Kind>), String> {
        let only_derp = &AtomicBool::new(false);
        let attempt = |again| async move {
            let (list, kinds) = self.first(again);
            if !again {
                only_derp.store(kinds == [Kind::Derp], Ordering::Relaxed);
                log.verbose(&format!("connecting to {shown}: {}", order(&kinds, self.unasked())));
            }
            match in_turn(list).await {
                Ok((won, took)) => {
                    if kinds[won.at] != Kind::Derp {
                        if let Some(search) = &self.cold_derp {
                            search.close().await;
                        }
                    }
                    Ok((self.winner(won, took, &kinds, shown, log), kinds))
                }
                Err(lost) => {
                    let refused = match &self.iroh {
                        Some(iroh) if iroh.refused().await => " (the node refused this client's key on the iroh road)",
                        _ => "",
                    };
                    // The greeting sees EOF. Only the leg knows whether the relay
                    // closed before ready because no node held the pair.
                    let leg = layered::lock(&self.legs).take();
                    let offline = match leg {
                        Some(leg)
                            if kinds.iter().zip(&lost).any(|(kind, why)| {
                                *kind == Kind::Pair && why == &client::Unheard::Closed.to_string()
                            }) =>
                        {
                            leg.await.is_ok_and(|end| offline_close(&end))
                        }
                        _ => false,
                    };
                    let retry =
                        refused.is_empty() && !self.pair_final.load(Ordering::SeqCst) && absent(&kinds, &lost, offline);
                    Err((retry, format!("no road reached the node: {}{refused}", lost_words(&kinds, &lost))))
                }
            }
        };
        wait.dial(
            attempt,
            |e| e.0,
            |bound| {
                if let Some((dialer, _)) =
                    self.derp.as_ref().filter(|_| only_derp.load(Ordering::Relaxed) && self.derp_bound.limit == bound)
                {
                    let why = self.derp_bound.expired(&dialer.servers()[0]);
                    return (false, format!("no road reached the node: {}: {why}", Kind::Derp.name()));
                }
                (false, format!("no road reached the node within {} s", bound.as_secs()))
            },
            |left| notice(log, shown, left),
        )
        .await
        .map_err(|(_, why)| why)
    }
}

#[cfg(test)]
#[path = "road_login_tests.rs"]
mod tests;
