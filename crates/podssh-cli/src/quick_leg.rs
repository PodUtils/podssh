//! The dial of the quick tunnel's relay leg (T-1158): a TCP stream to a
//! region of Cloudflare's edge on port 7844 through the relay's forward
//! road, for a node whose egress is TCP 80 and 443 alone. The relay hosts,
//! the token and the failover are those of `podssh ssh`: `PODSSH_RELAY` or
//! the settings file's `RelayHost`, else the default relays, and
//! `PODSSH_RELAY_FAILOVER`. A node has no `--relay-host`, as a pair names
//! the relay of a pair's road. The stream is the relay's session as `podssh
//! proxy` pumps it; `podssh_relay::quick::edge_relay` puts the edge's TLS
//! and a budget on it.

use std::sync::Arc;

use pod_core::{BoxFuture, Class, Connected, Dial, Failure, Stage, Target};
use podssh_relay::failover::{Mode, MODE_ENV};
use podssh_relay::open::Request;
use podssh_relay::relay::{self, RelayList};
use podssh_ws::Trust;
use tokio::time::Instant;

/// The way to the edge through the relay: its hosts, its failover and the
/// trust of its TLS.
pub(crate) struct RelayDial {
    relays: RelayList,
    failover: Mode,
    trust: Trust,
}

/// The relay leg's dial of this run, or none, with the line of why where
/// the user may want to know: `PODSSH_OFFLINE` keeps it off, and so does a
/// relay setting that does not read, whose line names it.
pub(crate) fn dial(say: &dyn Fn(String)) -> Option<Arc<dyn Dial>> {
    if podssh_relay::open::offline() {
        return None;
    }
    let off = |why: String| say(format!("the relay leg to the edge is off: {why}"));
    let relays = match crate::relay_settings::relays(None, std::env::var(relay::RELAY_ENV).ok()) {
        Ok(relays) => relays,
        Err(refusal) => {
            off(refusal.message);
            return None;
        }
    };
    let failover = match crate::relay_settings::failover(None, std::env::var(MODE_ENV).ok()) {
        Ok(mode) => mode,
        Err(refusal) => {
            off(refusal.message);
            return None;
        }
    };
    let trust = match crate::settings::ca_file(None) {
        Some(file) => Trust::File(file.into()),
        None => Trust::Default,
    };
    Some(Arc::new(RelayDial::new(relays, failover, trust)))
}

impl RelayDial {
    pub(crate) fn new(relays: RelayList, failover: Mode, trust: Trust) -> RelayDial {
        RelayDial { relays, failover, trust }
    }
}

/// The failure of an open that went no further than its path: a target that
/// the relay's path cannot carry.
fn unusable(target: &Target, why: String) -> Failure {
    Failure::new(Stage::Relay, Class::Usage, format!("{target} cannot be a target of the relay: {why}"))
}

impl Dial for RelayDial {
    fn label(&self) -> String {
        format!("the relay {}", self.relays.primary().host)
    }

    /// The relay resolves the edge's names, as it dials them.
    fn names_inside(&self) -> bool {
        true
    }

    fn dial<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(async move {
            let path = relay::forward_path(&target.host(), target.port()).map_err(|why| unusable(target, why))?;
            let shown = target.to_string();
            let request = Request {
                relays: &self.relays,
                path: &path,
                trust: &self.trust,
                target: &shown,
                rounds: 1,
                failover: self.failover,
            };
            // The race's line of a leg that gave way says the end; a note of
            // each host on the way would repeat it.
            let mut quiet = |_: &str| {};
            let opened = match tokio::time::timeout_at(deadline, podssh_relay::open(&request, &mut quiet)).await {
                Ok(Ok(opened)) => opened,
                Ok(Err(failure)) => {
                    let words = podssh_relay::open::words(&failure, &shown).join("; ");
                    return Err(Failure::new(Stage::Relay, Class::Unavailable, words));
                }
                Err(_) => {
                    let why = format!("the relay opened no session to {shown} in time");
                    return Err(Failure::new(Stage::Relay, Class::Timeout, why));
                }
            };
            let (io, _) = podssh_ssh::relay_stream::spawn(opened.session);
            Ok(Connected::new(Box::new(io)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dial_of(hosts: &str) -> RelayDial {
        let relays = relay::select_relays(Some(hosts), None, &[]).unwrap();
        RelayDial::new(relays, Mode::Staggered, Trust::Default)
    }

    /// A target that no relay path carries is refused before any
    /// connection, with a line that names it; the relay resolves names.
    #[tokio::test]
    async fn a_target_that_no_path_carries_is_refused_before_a_connection() {
        let dial = dial_of("relay.example");
        assert!(dial.names_inside() && dial.label() == "the relay relay.example", "{}", dial.label());
        let cases = [Target::new("region1.example", 0), Target::new("bad/name", 7844)];
        for target in cases {
            let deadline = Instant::now() + std::time::Duration::from_secs(1);
            let Err(failed) = dial.dial(&target, deadline).await else { panic!("{target}: not refused") };
            assert_eq!(failed.class, Class::Usage, "{target}: {}", failed.chain());
            assert!(failed.chain().contains("cannot be a target of the relay"), "{}", failed.chain());
        }
    }
}
