//! The tunnel of Cloudflare's that the net's document names for a member
//! (T-1113): `podssh serve NAME --tunnel-token-file` holds it beside the
//! pair's road, and `node://NAME` races it as the road `tunnel`, 250 ms after
//! the road before it. Each link is a new WebSocket to its name, as `cf://HOST`
//! dials one, under the race's one resumable layer: a session resumes on the
//! pair's road when the tunnel drops, and the other way, as the node keeps
//! one keeper for both. The end-to-end channel checks the member's key above
//! it; never with `--no-e2e`, as the edge ends TLS and would see each byte.
//! The credentials of Cloudflare Access go to the name only where the user
//! named it for them (`--access-host`, `AccessHost`, T-718): the owner's
//! document is not the user's word. A child of `roads`; it also says, after
//! a session, what each road found, apart from `roads.rs` for its length.

use podssh_relay::session::race::{Start, HEAD_START};
use podssh_ssh::Log;
use podssh_ws::cloudflare::Access;
use podssh_ws::Trust;

use super::{Going, Kind, Road, Roads};
use crate::ssh::iroh::IrohRoad;

/// The road to the tunnel that the net names for a member.
pub(crate) struct TunnelRoad {
    /// The tunnel's name, as `cf://HOST` takes it.
    host: String,
    trust: Trust,
}

impl TunnelRoad {
    /// The road to the tunnel of the member `label`, when the net held names
    /// one that reads as a name; none with `--no-e2e` (`off`).
    pub(crate) fn new(label: &str, off: bool, trust: &Trust) -> Option<TunnelRoad> {
        if off {
            return None;
        }
        let host = crate::net::lookup::tunnel(label)?;
        Some(TunnelRoad { host, trust: trust.clone() })
    }

    /// The road's place in the race: 250 ms after the road before it, as a
    /// road that the net's owner named.
    pub(super) fn push<'r>(&'r self, list: &mut Vec<(Start, Going<'r>)>, kinds: &mut Vec<Kind>) {
        list.push((Start::After(HEAD_START), Box::pin(self.link())));
        kinds.push(Kind::Tunnel);
    }

    /// A new WebSocket to the tunnel, the bytes of the node's layer on it.
    async fn link(&self) -> Result<Road, String> {
        let access = access_for(&self.host)?;
        let opened = crate::ssh::cloudflare::open(&self.host, &access, &self.trust).await;
        opened.map(Road::Tunnel).map_err(|(line, _)| line)
    }
}

/// The credentials of Cloudflare Access for `host`: those of this process
/// where the user named `host` for them, else none. A refusal names the
/// variable, never its value.
fn access_for(host: &str) -> Result<Access, String> {
    if !podssh_ws::access::process_names(host) {
        return Ok(Access::default());
    }
    crate::ssh::cloudflare::access_from(&crate::access::var)
}

impl Roads<'_> {
    /// What each road found that `-v` says after a session: the iroh road's
    /// path, the DERP server, the record's road, the Piping Server's form.
    pub(super) async fn say_carried(&self, shown: &str, log: &Log) {
        if let Some(path) = self.iroh.as_ref().and_then(IrohRoad::path) {
            log.verbose(&format!("{shown}: the iroh road: {path}"));
        }
        if let Some((dialer, _)) = &self.derp {
            if let Some(server) = dialer.server().await {
                log.verbose(&format!("{shown}: the DERP road's server: {server}"));
            }
        }
        if let Some(carried) = self.record.as_ref().map(|record| record.carried()) {
            if let Some(line) = carried.await {
                log.verbose(&format!("{shown}: {line}"));
            }
        }
        if let Some((dialer, proto)) = self.piping.as_ref().and_then(|(dialer, _)| Some((dialer, dialer.proto()?))) {
            let form = if dialer.numbered() { "numbered pieces" } else { "streamed ways" };
            log.verbose(&format!("{shown}: the Piping Server road: {} over {proto}, in {form}", dialer.server()));
        }
        if let Some(tunnel) = &self.tunnel {
            log.verbose(&format!("{shown}: the net's tunnel road: {}{}", crate::ssh::cloudflare::SCHEME, tunnel.host));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::doc::Member;
    use podssh_relay::identity::KeyName;

    fn member(tunnel: Option<&str>) -> Member {
        Member {
            name: "lab".into(),
            key: KeyName::parse(&"ab".repeat(32)).unwrap(),
            roles: vec!["node".into()],
            tickets: Default::default(),
            routes: Vec::new(),
            relay: None,
            shares: Vec::new(),
            tunnel: tunnel.map(str::to_string),
        }
    }

    /// A member's tunnel is a road only where its name reads as `net add
    /// --tunnel-host` writes one (T-1116); each other word is kept in the
    /// document and never dialled.
    #[test]
    fn a_member_s_tunnel_is_a_road_only_where_its_name_reads_as_a_name() {
        for (tunnel, want) in [
            (None, None),
            (Some("ssh.example.org"), Some("ssh.example.org")),
            (Some("SSH.Example.org"), Some("ssh.example.org")),
            (Some("ssh.example.org."), Some("ssh.example.org")),
            (Some("ssh.example.org/"), None),
            (Some("127.0.0.1"), None),
            (Some("lab.localhost"), None),
            (Some("me@ssh.example.org"), None),
            (Some("ssh.example.org:22"), None),
            (Some("https://ssh.example.org"), None),
            (Some("localhost"), None),
            (Some("a later form!"), None),
            (Some(""), None),
        ] {
            assert_eq!(crate::net::lookup::tunnel_of(&member(tunnel)).as_deref(), want, "{tunnel:?}");
        }
    }

    /// The race's places with and without a tunnel that the net names: the
    /// road `tunnel` takes one place after the roads before it, 250 ms after
    /// the road before it, as a road that the owner named.
    #[test]
    fn the_net_s_tunnel_takes_one_place_250_ms_after_the_road_before_it() {
        let trust = Trust::Default;
        let tunnel = TunnelRoad { host: "ssh.example.org".into(), trust: trust.clone() };
        let (before, with) = (vec![Kind::Pair, Kind::Derp], vec![Kind::Pair, Kind::Derp, Kind::Tunnel]);
        for (named, want) in [(false, before), (true, with)] {
            let mut kinds = vec![Kind::Pair, Kind::Derp];
            let mut list: Vec<(Start, Going<'_>)> = Vec::new();
            if named {
                tunnel.push(&mut list, &mut kinds);
                assert_eq!(list.len(), 1);
                assert_eq!(list[0].0, Start::After(HEAD_START), "250 ms after the road before it");
            }
            assert!(kinds == want, "with a tunnel: {named}");
        }
        assert_eq!(Kind::Tunnel.id(), "tunnel");
        assert_eq!(Kind::Tunnel.name(), "the net's tunnel road");
        assert!(TunnelRoad::new("lab", true, &trust).is_none(), "no road with --no-e2e");
    }

    /// The credentials of Access go to no host that the user did not name:
    /// with none named in this process, a tunnel's link carries none, also
    /// when the variables hold some.
    #[test]
    fn a_tunnel_that_the_user_did_not_name_gets_no_credential() {
        let access = access_for("tunnel-1113.example.org").unwrap();
        assert!(podssh_ws::access::is_empty(&access));
    }
}
