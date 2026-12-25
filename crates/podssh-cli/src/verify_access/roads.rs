//! The roads of a target, as `verify-access` lists them before it checks
//! each. A node's are those of the race of `podssh ssh`, read as `podssh
//! ping node://NAME` reads them (`crate::ssh::node_roads::measure`): each
//! road that starts runs to its far end's first bytes, and the race's list
//! of words and fallbacks is the one that `crate::ssh::road_only` kept of
//! it. A host's are the relay, and the direct road after it where `podssh
//! ssh` takes that fallback; any other target has its one road.

use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::Log;

use super::Unlisted;
use crate::exitmap::sysexits::{EX_SOFTWARE, EX_TEMPFAIL, EX_UNAVAILABLE};
use crate::ssh::resolve::{Resolved, Transport};

/// The bound of the list's read of a node's roads: the read's own, and a
/// margin for the steps before it.
const READ_LIMIT: Duration = Duration::from_secs(60);

/// One road of a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Listed {
    /// The word of `--road` and of the row: `pair`, `relay`.
    pub id: String,
    /// The road in words: `the pair's road`.
    pub name: String,
    /// It starts only once each road before it failed.
    pub fallback: bool,
    /// How a node's road ended in the list's read: `None` when it did not
    /// start there (or for a host's road, which has no read), else whether
    /// its far end spoke, or why not.
    pub read: Option<Result<(), String>>,
}

impl Listed {
    fn one(id: &str, name: &str, fallback: bool) -> Listed {
        Listed { id: id.to_string(), name: name.to_string(), fallback, read: None }
    }
}

/// Whether the roads of `resolved`'s target are those of a node's race,
/// which `crate::ssh::road_only` chooses one of.
pub(super) fn raced(resolved: &Resolved) -> bool {
    matches!(resolved.transport, Transport::Node { carrier: None, .. })
}

/// The roads of `resolved`'s target, in the order that `podssh ssh` tries
/// them.
pub(super) async fn list(resolved: &Resolved, log: &Arc<Log>) -> Result<Vec<Listed>, Unlisted> {
    if !raced(resolved) {
        return Ok(of_one(&resolved.transport));
    }
    // The whole race, with no road chosen, so that its list is kept.
    crate::ssh::road_only::only(None);
    let measuring = crate::ssh::node_roads::measure(&resolved.transport, log);
    let measures = match tokio::time::timeout(READ_LIMIT, measuring).await {
        Ok(Ok(measures)) => measures,
        Ok(Err(not)) => {
            let why = match not.lines.is_empty() {
                true => "the node's roads could not be read".to_string(),
                false => not.lines.join("; "),
            };
            return Err(Unlisted { code: not.code, why });
        }
        Err(_) => {
            let why = format!("the node's roads were not read within {} s", READ_LIMIT.as_secs());
            return Err(Unlisted { code: EX_TEMPFAIL, why });
        }
    };
    let seen = crate::ssh::road_only::seen();
    // The two lists are of one race; another length is a fault of podssh.
    let same = seen.len() == measures.roads.len() && seen.iter().zip(&measures.roads).all(|(s, m)| s.name == m.road);
    if !same {
        let why = format!("{}: the list of its roads did not come with their read", measures.shown);
        return Err(Unlisted { code: EX_SOFTWARE, why });
    }
    if seen.is_empty() {
        return Err(Unlisted { code: EX_UNAVAILABLE, why: format!("{}: no road reaches the node", measures.shown) });
    }
    let read = measures.roads.iter().map(|measured| measured.timed.as_ref().map(|timed| timed.answered.clone()));
    let listed = seen.into_iter().zip(read).map(|(seen, read)| Listed {
        id: seen.id,
        name: seen.name.to_string(),
        fallback: seen.fallback,
        read,
    });
    Ok(listed.collect())
}

/// The roads of a target that is no node's race: a host's relay, and the
/// direct road after it where no relay was named; else its one road.
fn of_one(transport: &Transport) -> Vec<Listed> {
    let (id, name) = match transport {
        Transport::Relay { then_direct, .. } => {
            let mut list = vec![Listed::one("relay", "the relay", false)];
            if *then_direct {
                list.push(Listed::one("direct", "the direct road, once each relay host failed", true));
            }
            return list;
        }
        Transport::Exec(_) => ("exec", "the configured command"),
        Transport::Direct => ("direct", "the direct road"),
        Transport::Node { .. } => ("carrier", "the node's carrier"),
        Transport::Iroh { .. } => ("iroh", "the iroh road of the ticket"),
        Transport::Derp { .. } => ("derp", "the DERP road of the ticket"),
        Transport::Cloudflare { .. } => ("cloudflare", "the tunnel at Cloudflare"),
        Transport::Cloud { .. } => ("cloud", "the cloud's tunnel"),
        Transport::Forwarder { .. } => ("forwarder", "the WebSocket forwarders"),
        Transport::Shadowsocks { .. } => ("shadowsocks", "the Shadowsocks servers"),
        Transport::Via { .. } => ("via", "the proxy of --via"),
        Transport::Vless { .. } => ("vless", "the VLESS servers"),
        Transport::Wstunnel { .. } => ("wstunnel", "the wstunnel server"),
        Transport::Chisel { .. } => ("chisel", "the chisel server"),
        Transport::Trojan { .. } => ("trojan", "the Trojan servers"),
        Transport::Tuic { .. } => ("tuic", "the TUIC servers"),
        Transport::Hysteria { .. } => ("hysteria", "the Hysteria 2 servers"),
        Transport::Turn { .. } => ("turn", "the TURN server"),
    };
    vec![Listed::one(id, name, false)]
}

/// `resolved` with the road `id` alone: the relay with no direct road after
/// it, or the direct road in its place; a node's road is chosen in the race
/// itself (`crate::ssh::road_only`), and any other road is the target's one.
pub(super) fn alone(resolved: &Resolved, id: &str) -> Resolved {
    let mut one = resolved.clone();
    if id == "direct" && matches!(one.transport, Transport::Relay { .. }) {
        one.transport = Transport::Direct;
    }
    if let Transport::Relay { then_direct, .. } = &mut one.transport {
        *then_direct = false;
    }
    one
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ssh::args::SshArgs;
    use crate::ssh::resolve::{self, Env};

    fn resolved(destination: &str, direct: bool) -> Resolved {
        let env = Env { user: Some("user".into()), ..Default::default() };
        let ssh = SshArgs { destination: Some(destination.into()), direct, ..SshArgs::default() };
        resolve::resolve(&ssh, &env).unwrap_or_else(|e| panic!("{destination}: {e}"))
    }

    /// A host with no relay named has the relay, then the direct road as a
    /// fallback; --direct, the direct road alone; each road's check takes
    /// that road alone. Each word is one that --road takes.
    #[test]
    fn a_host_has_the_relay_then_the_direct_road() {
        let host = resolved("example.org", false);
        let ids: Vec<(String, bool)> = of_one(&host.transport).into_iter().map(|l| (l.id, l.fallback)).collect();
        match &host.transport {
            Transport::Relay { then_direct: true, .. } => {
                assert_eq!(ids, [("relay".to_string(), false), ("direct".to_string(), true)]);
            }
            _ => assert_eq!(ids, [("relay".to_string(), false)]),
        }
        assert!(matches!(alone(&host, "relay").transport, Transport::Relay { then_direct: false, .. }));
        assert!(matches!(alone(&host, "direct").transport, Transport::Direct));
        let direct = resolved("example.org", true);
        let ids: Vec<String> = of_one(&direct.transport).into_iter().map(|l| l.id).collect();
        assert_eq!(ids, ["direct"]);
        assert!(!raced(&direct) && !raced(&host));
        assert!(raced(&resolved("node://lab", false)));
        for listed in of_one(&host.transport) {
            assert!(crate::ssh::road_only::KNOWN.contains(&listed.id.as_str()), "{}", listed.id);
        }
    }
}
