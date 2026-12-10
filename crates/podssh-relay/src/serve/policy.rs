//! Which targets the relay role dials (T-169): a name is resolved first, and
//! each address is checked, so that a name that resolves into a private
//! network is refused as its address would be (`docs/relay.md`, "Limits that
//! users see"). Port 25 is refused, as on the default relay. A relay that
//! its owner runs in a private network, or a test on the loopback, allows
//! private addresses by asking for it. Through the host's proxy (T-457,
//! `super::egress`), the checked addresses are what the proxy is asked for.
//! An IPv6 address that this host cannot route out is refused before any
//! dial (T-253, `super::ipv6`). Between the two, its owner lists ranges
//! (`--routes`, T-635): an address that is not public is dialed inside one
//! of them, each address of a name checked, and a target outside each gets
//! the refusal of before, in its words.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use super::egress::{Egress, Plan};
use super::ipv6::Ipv6Out;
use super::ranges::Range;

/// What the relay dials.
#[derive(Debug, Clone)]
pub struct Policy {
    /// Private, loopback and other non-public addresses are dialed too.
    pub private: bool,
    /// The ranges whose addresses are dialed too, though not public
    /// (T-635); none by default.
    pub ranges: Vec<Range>,
    /// Ports that are never dialed.
    pub denied_ports: Vec<u16>,
    /// What this host's way out to IPv6 is known to be (T-253).
    pub ipv6: Ipv6Out,
}

impl Policy {
    /// The policy in words, as `/relays.json` gives it (T-818): what it
    /// dials, as this role was started.
    pub fn note(&self) -> String {
        let targets = match (self.private, self.ranges.is_empty()) {
            (true, _) => "each TCP target, private addresses too (--allow-private)".to_string(),
            (false, true) => "public TCP targets".to_string(),
            (false, false) => format!("public TCP targets and {} range(s) of --routes", self.ranges.len()),
        };
        let ports: Vec<String> = self.denied_ports.iter().map(u16::to_string).collect();
        match ports.is_empty() {
            true => format!("podssh relay serve: {targets}"),
            false => format!("podssh relay serve: {targets}, port {} refused", ports.join(", ")),
        }
    }
}

impl Default for Policy {
    fn default() -> Self {
        Policy { private: false, ranges: Vec::new(), denied_ports: vec![25], ipv6: Ipv6Out::default() }
    }
}

/// A target that the policy refuses: the words of a `403` that names it, as
/// the client reads a policy refusal ("not in the ALLOW list").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The policy's, in words that are the same for each target of its
    /// kind (a port): `403`.
    Policy(String),
    /// A name that the role does not dial for what its resolver found (no
    /// address, none of the family asked for, or one that is not public):
    /// `403`, in one sentence for each such cause, so that a caller cannot
    /// map the role's network by names (GitHub #126). `why` is for the
    /// operator's log alone.
    NotDialed { target: String, why: String },
    /// The role's own fault, which another relay host may not have: `502`.
    Unreachable(String),
}

impl Refused {
    /// The status of the answer.
    pub fn status(&self) -> u16 {
        match self {
            Refused::Policy(_) | Refused::NotDialed { .. } => 403,
            Refused::Unreachable(_) => 502,
        }
    }

    /// The words that the caller gets, after `road: `: never what the
    /// resolver found for a name.
    pub fn said(&self) -> String {
        match self {
            Refused::Policy(why) | Refused::Unreachable(why) => why.clone(),
            Refused::NotDialed { target, .. } => {
                format!("{target} not in the ALLOW list: this relay dials no address of it")
            }
        }
    }

    /// The answer's words with the road's word first: `forward:` for a
    /// refusal, `relay:` for the role's own fault, as the client reads them.
    pub fn answer(&self) -> String {
        match self {
            Refused::Unreachable(_) => format!("relay: {}", self.said()),
            _ => format!("forward: {}", self.said()),
        }
    }

    /// The operator's line, which keeps the cause that the caller loses:
    /// `refused STATUS` and the words that the caller got, as each refusal
    /// reads, then the cause (T-1125).
    pub fn logged(&self) -> Option<String> {
        match self {
            Refused::NotDialed { why, .. } => Some(format!("refused {} {} ({why})", self.status(), self.answer())),
            _ => None,
        }
    }
}

/// Why a name of a target was not dialed: the resolver of the role's host
/// found no address for it.
pub const NO_NAME: &str = "no address: the name does not resolve on the relay's host";

impl Policy {
    /// What to dial for `host:port` through `egress` (T-457): the addresses
    /// of [`Policy::addresses`], each checked; or the name as it came, for
    /// the proxy to resolve, where nothing is checked (`--allow-private`),
    /// no family is asked, and the name goes through a proxy. An IPv6
    /// address that this host dials and cannot route is left out, and a
    /// target with no other is unreachable, before the upgrade (T-253).
    pub async fn plan(&self, host: &str, port: u16, family: Option<u8>, egress: &Egress) -> Result<Plan, Refused> {
        if self.by_name(host, family, egress) {
            self.port_allowed(host, port)?;
            return Ok(Plan::Name(host.to_string(), port));
        }
        let refused = |why: String| Refused::Unreachable(format!("cannot reach {}: {why}", shown(host, port)));
        // An IPv4 address with `?family=6`, on a host of no IPv6 route out:
        // the contract's 502, as the default relay answers it (T-1136). A
        // name and an IPv6 address go on to the check of each address.
        let v4_literal = host.parse::<std::net::Ipv4Addr>().is_ok();
        if family == Some(6) && v4_literal && egress.proxy_for(host).is_none() && self.ipv6.out().0 == Some(false) {
            return Err(refused(super::ipv6::NO_IPV6_ROUTE.to_string()));
        }
        let plan = self.addresses(host, port, family).await.map(Plan::Addresses)?;
        self.ipv6.keep(plan, host, egress).map_err(refused)
    }

    /// Whether the name goes to the proxy as it came: nothing of it is to
    /// check, and a proxy can give no family.
    pub fn by_name(&self, host: &str, family: Option<u8>, egress: &Egress) -> bool {
        self.private && family.is_none() && host.parse::<IpAddr>().is_err() && egress.proxy_for(host).is_some()
    }

    /// The addresses to dial for `host:port`, of `family` (4 or 6) when one
    /// is asked, each one that the policy allows.
    pub async fn addresses(&self, host: &str, port: u16, family: Option<u8>) -> Result<Vec<SocketAddr>, Refused> {
        let target = shown(host, port);
        self.port_allowed(host, port)?;
        let found: Vec<SocketAddr> = match host.parse::<IpAddr>() {
            Ok(ip) => vec![SocketAddr::new(ip, port)],
            // The resolver's own words name its library, not the fault: the
            // owner's line says that the name has no address here (T-1015).
            Err(_) => tokio::net::lookup_host((host, port))
                .await
                .map_err(|_| Refused::NotDialed { target: target.clone(), why: NO_NAME.to_string() })?
                .collect(),
        };
        let wanted: Vec<SocketAddr> = found
            .into_iter()
            .filter(|a| match family {
                Some(4) => a.is_ipv4(),
                Some(6) => a.is_ipv6(),
                _ => true,
            })
            .collect();
        if wanted.is_empty() {
            let why = format!("no address of the family asked for, IPv{}", family.unwrap_or(0));
            return Err(Refused::NotDialed { target, why });
        }
        if self.private {
            return Ok(wanted);
        }
        if let Some(inside) = self.unlisted(&wanted) {
            let routes = if self.ranges.is_empty() { "" } else { ", nor in a range of --routes" };
            let why = format!("it resolves to {inside}, which is not a public address{routes}");
            return Err(Refused::NotDialed { target, why });
        }
        Ok(wanted)
    }

    /// The first of `wanted` that is not public and in no range of the
    /// owner's. Every address is checked, not one of them: the dial takes
    /// each in turn, so a name that gives one private address among others
    /// could be steered to it.
    pub fn unlisted(&self, wanted: &[SocketAddr]) -> Option<IpAddr> {
        let listed = |ip: IpAddr| self.ranges.iter().any(|range| range.contains(ip));
        wanted.iter().map(SocketAddr::ip).find(|&ip| !public(ip) && !listed(ip))
    }

    /// The contract's refusal of a target by its form alone, before any name
    /// resolves (T-1140): a port that is never dialed, an address that is
    /// not public and in no range of the owner's, a name of an internal
    /// suffix; each a bad target, `400`, as the default relay answers it. A
    /// name's address is the resolver's and stays [`Refused::NotDialed`]
    /// (GitHub #126). With `--allow-private`, only the port; with ranges of
    /// the owner's, no suffix.
    pub fn bad_target(&self, host: &str, port: u16) -> Option<String> {
        if let Some(why) = self.blocked_port(port) {
            return Some(why);
        }
        if self.private {
            return None;
        }
        if let Ok(ip) = host.parse::<IpAddr>() {
            let at = SocketAddr::new(ip, port);
            return self.unlisted(&[at]).map(|_| "private, loopback and link-local addresses are refused".to_string());
        }
        let name = host.trim_end_matches('.').to_ascii_lowercase();
        // A role of the owner's ranges (`--routes`) dials a name of its own
        // network by its addresses: no suffix is refused there.
        let internal =
            self.ranges.is_empty() && INTERNAL.iter().any(|suffix| name == suffix[1..] || name.ends_with(suffix));
        internal.then(|| format!("{host} is an internal-only name and is refused"))
    }

    /// A port that is never dialed, by its form alone: each road refuses it
    /// with 400 and these words (T-1252).
    pub fn blocked_port(&self, port: u16) -> Option<String> {
        self.denied_ports.contains(&port).then(|| format!("port {port} is blocked"))
    }

    /// `Err` for a port that is never dialed, before any name resolves: the
    /// role's, and a node's exit's (T-721, `crate::reverse::exit_caller`).
    pub fn port_allowed(&self, host: &str, port: u16) -> Result<(), Refused> {
        match self.denied_ports.contains(&port) {
            true => {
                Err(Refused::Policy(format!("{} not in the ALLOW list: port {port} is refused", shown(host, port))))
            }
            false => Ok(()),
        }
    }
}

/// The suffixes of names that no public resolver answers, as the default
/// relay refuses them (its `DEFAULT_BLOCK_SUFFIXES`).
const INTERNAL: [&str; 8] =
    [".internal", ".local", ".localhost", ".lan", ".home.arpa", ".intranet", ".corp", ".private"];

/// `host:port`, an IPv6 literal in brackets.
pub fn shown(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// Whether `ip` is an address of the public internet.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => public_v6(v6),
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, d] = ip.octets();
    let reserved = ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        // CGNAT (RFC 6598), the IETF's assignments, benchmarking (RFC 2544).
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19))
        // Azure's host address (DHCP, DNS, its agent): public in form, the
        // cloud host's own in fact, as 169.254.169.254 is (T-721).
        || (a == 168 && b == 63 && c == 129 && d == 16);
    !reserved
}

fn public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4);
    }
    let s = ip.segments();
    let reserved = ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // unique local
        || (s[0] & 0xffc0) == 0xfe80 // link-local
        || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
        || (s[0] == 0x0064 && s[1] == 0xff9b) // NAT64, which reaches IPv4 behind it
        || s[0] == 0x2002 // 6to4, likewise
        || (s[0] == 0x2001 && s[1] == 0) // Teredo
        || (s[0] == 0x0100 && s[1..4] == [0, 0, 0]) // discard-only
        || s[0..6] == [0, 0, 0, 0, 0, 0]; // IPv4-compatible, deprecated
    !reserved
}

// The ranges of `--routes` (T-635), in a file of their own.
#[cfg(test)]
#[path = "policy_ranges_tests.rs"]
mod ranges_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// The note of `/relays.json` says what the role dials (T-818).
    #[test]
    fn the_note_says_what_the_role_dials() {
        assert_eq!(Policy::default().note(), "podssh relay serve: public TCP targets, port 25 refused");
        let private = Policy { private: true, ..Policy::default() };
        assert!(private.note().contains("private addresses too"), "{}", private.note());
        let routed = Policy { ranges: vec![Range::parse("10.0.0.0/8").unwrap()], ..Policy::default() };
        assert!(routed.note().contains("1 range(s) of --routes"), "{}", routed.note());
    }

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn private_and_special_addresses_are_not_public() {
        for text in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "192.0.2.1",
            "198.18.0.1",
            "224.0.0.1",
            "240.0.0.1",
            "::1",
            "::",
            "fc00::1",
            "fd12::1",
            "fe80::1",
            "2001:db8::1",
            "64:ff9b::a00:1",
            "2002:a00:1::1",
            "::ffff:10.0.0.1",
            "ff02::1",
            "2001::1",
            "168.63.129.16",
            "::ffff:168.63.129.16",
            "100.100.100.200",
            "fd00:ec2::254",
        ] {
            assert!(!public(ip(text)), "{text} is not public");
        }
        let public_ones = ["140.82.112.3", "1.1.1.1", "2606:4700::1111", "::ffff:140.82.112.3", "100.128.0.1"];
        for text in public_ones.into_iter().chain(["168.63.129.17"]) {
            assert!(public(ip(text)), "{text} is public");
        }
    }

    #[tokio::test]
    async fn port_25_and_a_private_literal_are_refused_as_policy() {
        let policy = Policy::default();
        let port25 = policy.addresses("140.82.112.3", 25, None).await.unwrap_err();
        assert!(matches!(&port25, Refused::Policy(w) if w.contains("ALLOW list")), "{port25:?}");
        let inside = policy.addresses("10.0.0.1", 22, None).await.unwrap_err();
        assert_eq!(inside.status(), 403, "{inside:?}");
        assert!(inside.logged().is_some_and(|l| l.contains("10.0.0.1, which is not a public address")), "{inside:?}");
        let allowed = Policy { private: true, ..Policy::default() };
        assert_eq!(allowed.addresses("127.0.0.1", 22, None).await.unwrap().len(), 1);
        let family = allowed.addresses("127.0.0.1", 22, Some(6)).await.unwrap_err();
        assert!(matches!(family, Refused::NotDialed { .. }), "{family:?}");
    }

    // GitHub #126: a name that does not resolve, one that resolves to a
    // private address, and one of no address of the family asked for get
    // the same words, which name no address; the operator's line keeps it.
    #[tokio::test]
    async fn a_private_target_and_a_missing_name_are_both_not_dialed() {
        let policy = Policy::default();
        let private = policy.addresses("localhost", 22, None).await.unwrap_err();
        let missing = policy.addresses("no-such-name.invalid", 22, None).await.unwrap_err();
        let family = policy.addresses("140.82.112.3", 22, Some(6)).await.unwrap_err();
        for (refused, target) in
            [(&private, "localhost:22"), (&missing, "no-such-name.invalid:22"), (&family, "140.82.112.3:22")]
        {
            assert_eq!(refused.status(), 403, "{refused:?}");
            assert_eq!(
                refused.answer(),
                format!("forward: {target} not in the ALLOW list: this relay dials no address of it")
            );
            assert!(!refused.answer().contains("127.0.0.1") && !refused.answer().contains("public"), "{refused:?}");
        }
        assert!(private.logged().is_some_and(|l| l.contains("which is not a public address")), "{private:?}");
        assert!(missing.logged().is_some_and(|l| l.contains("no address")), "{missing:?}");
        // In the owner's words, not the resolver library's (T-1015), after
        // the status and the words that the client got (T-1125).
        let line = missing.logged().unwrap_or_default();
        let answer = "forward: no-such-name.invalid:22 not in the ALLOW list: this relay dials no address of it";
        assert_eq!(line, format!("refused 403 {answer} ({NO_NAME})"));
    }

    #[test]
    fn the_roles_own_fault_stays_a_502_with_its_words() {
        let fault = Refused::Unreachable("cannot reach a.example:22: no route out to IPv6".into());
        assert_eq!(
            (fault.status(), fault.answer()),
            (502, "relay: cannot reach a.example:22: no route out to IPv6".into())
        );
        assert!(fault.logged().is_none());
        let port = Refused::Policy("a.example:25 not in the ALLOW list: port 25 is refused".into());
        assert_eq!(
            (port.status(), port.answer()),
            (403, "forward: a.example:25 not in the ALLOW list: port 25 is refused".into())
        );
    }
}
