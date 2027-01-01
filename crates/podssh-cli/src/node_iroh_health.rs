//! The iroh road of a node, from its relay to its health (T-1075, T-1377):
//! the choice of a home relay, one attempt of an endpoint there, and the
//! watch of the endpoint's connection to it, for the node's lines, its
//! record and `podssh status`. A lost relay does not end the endpoint, whose
//! own loop dials it again: the direct paths and the sessions stay.

use std::time::Duration;

use iroh::{Endpoint, RelayUrl, Watcher as _};
use pod_iroh::relays::{ping, PING_LIMIT};
use pod_iroh::version::{self, Offline};
use pod_iroh::{ticket, Options};

use crate::exitmap::Fault;
use crate::node_health::start::{over_its_limit, Start, LOAD};
use crate::node_health::{self, Look, IROH};
use crate::node_record::{Say, Tell};
use crate::relay_settings::Refusal;

/// How long an endpoint may take to have a home relay: with none, no client
/// can reach it.
const ONLINE_LIMIT: Duration = Duration::from_secs(30);

/// pod-iroh reports ordinary HTTP refusals in Unknown, with the host and
/// the transport's status before any server-controlled body.
fn definite(relay: &RelayUrl, answer: &version::Answer) -> Option<String> {
    match answer {
        version::Answer::Takes => None,
        version::Answer::Refuses(words) => Some(version::notice(relay, words, crate::iroh_way::REMEDY)),
        version::Answer::Unknown(words) => {
            let host = relay.host_str()?.trim_end_matches('.');
            let status = words.strip_prefix(&format!("{host}: the relay refused the session: HTTP "))?;
            matches!(status.split(':').next(), Some("401" | "403" | "404")).then(|| words.clone())
        }
    }
}

/// Whether `/ping` failed because the relay counts this address's requests. A
/// `503` is as often a relay that starts again: an endpoint dials it at once.
fn busy_ping(relay: &RelayUrl, why: &str) -> bool {
    let host = relay.host_str().unwrap_or_default();
    why.strip_prefix(&format!("{host}: /ping answered HTTP "))
        .is_some_and(|s| s.split_whitespace().next() == Some("429"))
}

/// How long the first round goes on to a next relay after one whose endpoint
/// had its whole time: a node with no other road says its end then, and the
/// one who started it is not left waiting.
const FIRST_MOST: Duration = Duration::from_secs(90);

/// The iroh road's way to a home relay: each round tries its relays again.
pub(crate) struct Finder<'a> {
    pub options: Options,
    pub relays: Vec<RelayUrl>,
    pub way: pod_ws::Way,
    pub say: &'a Say,
    /// `-v`: a relay that the proxy setting rules out is said, once.
    pub verbose: bool,
    /// The first round says each relay that it passes over; the ones after
    /// it leave that to `podssh status`.
    pub later: bool,
    /// The lines of UDP and of QUIC were said, once a run.
    pub udp_said: bool,
}

/// An endpoint with its home relay, and whether it keeps UDP sockets.
type Home = (Endpoint, RelayUrl, bool);

impl Finder<'_> {
    /// One round. First the relays that answer `/ping` and take the upgrade,
    /// in the order of the list; then those whose upgrade did not tell, by
    /// the time of their ping; then the ones with no ping, in one endpoint,
    /// whose own probes find what a ping did not; last those that had enough
    /// requests of this address, a minute after they said it.
    pub(crate) async fn round(&mut self) -> Result<Home, Refusal> {
        let first = !std::mem::replace(&mut self.later, true);
        let began = tokio::time::Instant::now();
        // Whether the time of the first round still has a place for `tried`
        // relays more: one endpoint always has its turn.
        let goes_on = |tried: usize| !first || tried == 0 || began.elapsed() < FIRST_MOST;
        let (mut tried, mut unfit) = (0, 0);
        let (mut uncertain, mut unpinged, mut busy, mut missed) = (vec![], vec![], vec![], vec![]);
        let say = self.say.clone();
        let passed = move |why: &str| {
            if first {
                say(format!("an iroh relay was passed over: {why}"));
            }
        };
        for relay in self.relays.clone() {
            if let Err(why) = crate::iroh_way::proxy_fits(&self.options, &relay) {
                if first && self.verbose {
                    (self.say)(format!("iroh relay passed over: {relay}: {why}"));
                }
                unfit += 1;
                missed.push(why);
                continue;
            }
            let (trust, way) = (&self.options.trust, &self.way);
            let pong = match ping(&relay, trust, way, PING_LIMIT).await {
                Ok(pong) => pong,
                Err(why) => {
                    if first {
                        (self.say)(format!("an iroh relay did not answer: {why}"));
                    }
                    match busy_ping(&relay, &why) {
                        true => busy.push((tokio::time::Instant::now(), relay)),
                        false => unpinged.push(relay),
                    }
                    missed.push(why);
                    continue;
                }
            };
            let answer = version::ask(&relay, trust, way, version::LIMIT).await;
            match &answer {
                version::Answer::Takes if goes_on(tried) => {
                    tried += 1;
                    match self.attempt(vec![relay]).await {
                        Ok(home) => return Ok(home),
                        Err(e) => {
                            passed(&e.message);
                            missed.push(e.message);
                        }
                    }
                }
                version::Answer::Unknown(why) if over_its_limit(why) => {
                    passed(why);
                    missed.push(why.clone());
                    busy.push((tokio::time::Instant::now(), relay));
                }
                other => match definite(&relay, other) {
                    Some(why) => {
                        passed(&why);
                        missed.push(why);
                    }
                    None => uncertain.push((pong.elapsed, relay)),
                },
            }
        }
        if unfit == self.relays.len() {
            // A setting that no relay of the list goes with: no try changes it.
            return Err(Refusal::config(missed.pop().unwrap_or_default()));
        }
        uncertain.sort_by_key(|(ping, _)| *ping);
        let each = uncertain.into_iter().map(|(_, relay)| vec![relay]);
        let together = (!unpinged.is_empty()).then_some(unpinged);
        for relays in each.chain(together) {
            if !goes_on(tried) {
                break;
            }
            tried += 1;
            match self.attempt(relays).await {
                Ok(home) => return Ok(home),
                Err(e) => {
                    passed(&e.message);
                    missed.push(e.message);
                }
            }
        }
        for (at, relay) in busy {
            if !goes_on(tried) {
                break;
            }
            if first {
                let (host, secs) = (relay.host_str().unwrap_or_default(), LOAD.as_secs());
                (self.say)(format!(
                    "the iroh relay {host} had too many requests; it is tried again {secs} s after it said so"
                ));
            }
            tokio::time::sleep_until(at + LOAD).await;
            tried += 1;
            match self.attempt(vec![relay]).await {
                Ok(home) => return Ok(home),
                Err(e) => missed.push(e.message),
            }
        }
        Err(Refusal { code: Fault::RelayUnreachable.code(), message: missed.join("; ") })
    }

    /// Open one endpoint at `relays`, with the proxy of the first of them.
    async fn attempt(&mut self, relays: Vec<RelayUrl>) -> Result<Home, Refusal> {
        self.options.relays = relays;
        let (options, trust, way) = (&self.options, &self.options.trust, &self.way);
        let unreachable = |message: String| Refusal { message, code: Fault::RelayUnreachable.code() };
        // A proxy's name that does not resolve now may resolve later.
        let opened = Box::pin(pod_iroh::endpoint::open(options)).await;
        let opened = opened.map_err(|e| unreachable(podssh_ws::text::said(&e)))?;
        if !std::mem::replace(&mut self.udp_said, true) {
            // Which answer the road took of this host's UDP, once a run
            // (T-359), and an arm of QUIC not iroh's (T-665).
            for line in std::iter::once(opened.udp.to_string()).chain(opened.quic_lines()) {
                (self.say)(line);
            }
        }
        let endpoint = opened.endpoint;
        let remedy = crate::iroh_way::REMEDY;
        // A home relay that refuses this build's iroh ends the wait at once; a
        // relay that never became the home relay is asked at the limit.
        let refused = match version::online(&endpoint, ONLINE_LIMIT, trust, way, remedy).await {
            Ok(()) => None,
            Err(Offline::Refused(notice)) => Some(notice),
            Err(Offline::TimedOut) => version::refusal(&options.relays, trust, way, remedy).await,
        };
        let now = endpoint.home_relay_status().get();
        if let Some(relay) = now.iter().find(|s| s.is_connected()).map(|s| s.url().clone()) {
            return Ok((endpoint, relay, opened.udp.keeps_udp()));
        }
        let message = refused.unwrap_or_else(|| {
            let hosts: Vec<&str> = options.relays.iter().filter_map(|relay| relay.host_str()).collect();
            let last = now.iter().find_map(|s| s.last_error().map(|e| podssh_ws::text::said(&e)));
            format!(
                "no iroh relay answered within {} s ({}: {}); podssh doctor checks the way to them",
                ONLINE_LIMIT.as_secs(),
                hosts.join(", "),
                last.unwrap_or_else(|| "no home connection".into())
            )
        });
        let _ = tokio::time::timeout(super::node_iroh::CLOSE_LIMIT, endpoint.close()).await;
        Err(unreachable(message))
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A relay behind a front that restarts says 503 for some seconds: its
    /// endpoint is dialed now, and no minute passes with the node away.
    #[test]
    fn only_a_relay_that_counts_requests_is_left_alone_for_a_minute() {
        let relay = "https://example.test".parse().unwrap();
        for (status, busy) in [("429 Too Many Requests", true), ("503 Service Unavailable", false), ("404", false)] {
            assert_eq!(busy_ping(&relay, &format!("example.test: /ping answered HTTP {status}")), busy, "{status}");
        }
    }

    #[test]
    fn only_a_definite_upgrade_refusal_rules_out_a_ping_winner() {
        let relay = "https://example.test".parse().unwrap();
        for (answer, refused) in [
            ("no answer within 5 s", false),
            ("the relay refused the session: HTTP 503: HTTP 401", false),
            ("the relay refused the session: HTTP 401", true),
            ("the relay refused the session: HTTP 403: forbidden", true),
            ("the relay refused the session: HTTP 404", true),
        ] {
            let answer = version::Answer::Unknown(format!("example.test: {answer}"));
            assert_eq!(definite(&relay, &answer).is_some(), refused);
        }
    }
}
