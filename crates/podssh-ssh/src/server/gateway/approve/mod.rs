//! `podssh serve --gateway approve:URL` (T-1087): a gateway whose routes come
//! from an approval service at each login, not from a route file. The
//! service (made for the operator's eph-ssh) answers
//! each login with `granted` and the upstream to log in at, `pending` and
//! the URL that its operator opens, or `denied`, `unknown` or `expired`.
//!
//! - A connection may begin with a line of the service's own WebSocket lane,
//!   `PODSSH-VIA v1 TARGET CLIENT-IP TIME NONCE MAC`, signed by HMAC-SHA256
//!   with the via key: it names the machine and the client's address
//!   (`preamble.rs`). A first line `SSH-` is the direct lane, whose machine is
//!   the login name when it is a machine's name.
//! - A key is asked of the service only once the client signed with it; a
//!   login with no key is asked by keyboard-interactive, its URL in the
//!   instruction, and held while the service waits (`answer.rs`,
//!   `service.rs`).
//! - A `pending` login is let in with no upstream: its session channels open
//!   here, and the first `shell`, `exec` or `subsystem` says the URL on the
//!   channel's stderr and waits; on approval the gateway logs in upstream and
//!   carries the channel there with the requests it held (`held.rs`).
//! - The upstream that a grant names must be an address of the networks of
//!   `--gateway-upstream-net` (100.64.0.0/10 by default), so that a service
//!   that was taken over cannot send the gateway anywhere else. Each failure
//!   to reach the service, and each answer that does not read, refuses.

pub mod answer;
pub(super) mod held;
pub(crate) use held::{beside, Begin, Early, PtyAsk};
pub mod preamble;
pub mod service;
#[cfg(test)]
mod testkit;

use std::fmt;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use russh::keys::PrivateKey;
use zeroize::Zeroizing;

pub use answer::{Decision, Grant, Pending};
pub use preamble::{Arrival, Lane};
pub use service::{Calling, Https, Service};

/// The hold of a session with a pty, and of a login with no key: a person
/// waits at a terminal.
pub const HOLD_PTY: Duration = Duration::from_secs(600);

/// The hold of a session with no pty: an agent's harness shows a command's
/// output only once it ends, so the URL must come back soon.
pub const HOLD: Duration = Duration::from_secs(30);

/// The most logins that one connection asks of the service: a client that
/// offers many keys must not make many requests for its operator.
pub const MOST_ASKS: usize = 8;

/// The network that a grant's upstream must be in when none is given: the
/// addresses of a tailnet.
pub const TAILNET: &str = "100.64.0.0/10";

/// The methods of an approval gateway's server: a key, or none by
/// keyboard-interactive; None for another server, which keeps its own.
pub fn methods(approval: bool) -> Option<russh::MethodSet> {
    approval
        .then(|| russh::MethodSet::from(&[russh::MethodKind::PublicKey, russh::MethodKind::KeyboardInteractive][..]))
}

/// A gateway's approval service and what it needs beside it.
pub struct Approval {
    pub service: Arc<dyn Service>,
    /// The CA that signs each login's certificate, and its file.
    pub ca: Arc<PrivateKey>,
    pub ca_path: PathBuf,
    /// The key of the preamble's HMAC; None refuses each preamble.
    pub via_key: Option<Zeroizing<Vec<u8>>>,
    /// How long a pending session waits: with no pty, and with one (and a
    /// login with no key).
    pub hold: Duration,
    pub hold_pty: Duration,
    /// The networks that a grant's upstream may be in.
    pub nets: Vec<Net>,
    /// The first word of each line that the client is shown.
    pub label: String,
    /// The nonces of the preambles taken lately, each taken once.
    pub nonces: preamble::Nonces,
}

impl fmt::Debug for Approval {
    // Never the CA key nor the via key.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let nets: Vec<String> = self.nets.iter().map(Net::to_string).collect();
        f.debug_struct("Approval")
            .field("service", &self.service.shown())
            .field("ca_path", &self.ca_path)
            .field("via_key", &self.via_key.is_some())
            .field("hold", &self.hold)
            .field("hold_pty", &self.hold_pty)
            .field("nets", &nets)
            .finish_non_exhaustive()
    }
}

impl Approval {
    /// Whether `ip` is an address that a grant's upstream may have.
    pub fn allows(&self, ip: IpAddr) -> bool {
        self.nets.iter().any(|net| net.contains(ip))
    }
}

/// A network, `ADDRESS/BITS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Net {
    addr: IpAddr,
    bits: u8,
}

impl Net {
    /// `ADDRESS/BITS`, IPv4 or IPv6, with no bit set past BITS; `Err` says why.
    pub fn parse(text: &str) -> Result<Net, String> {
        let wrong = || format!("{text:?}: give a network as ADDRESS/BITS, as {TAILNET}");
        let (addr, bits) = text.split_once('/').ok_or_else(wrong)?;
        let addr: IpAddr = addr.parse().map_err(|_| wrong())?;
        let most = if addr.is_ipv4() { 32 } else { 128 };
        let bits: u8 = bits.parse().ok().filter(|b| *b <= most).ok_or_else(wrong)?;
        let net = Net { addr, bits };
        if net.base() != bits_of(addr) {
            return Err(format!("{text:?}: an address with bits set past /{bits}: give the network's first address"));
        }
        Ok(net)
    }

    /// Whether `ip` is in this network; an IPv4 address given as IPv6
    /// (`::ffff:a.b.c.d`) is its IPv4 address.
    pub fn contains(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        if ip.is_ipv4() != self.addr.is_ipv4() {
            return false;
        }
        masked(bits_of(ip), self.bits, self.addr.is_ipv4()) == self.base()
    }

    fn base(&self) -> u128 {
        masked(bits_of(self.addr), self.bits, self.addr.is_ipv4())
    }
}

impl fmt::Display for Net {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr, self.bits)
    }
}

/// An address as a number, IPv4's in the low 32 bits.
fn bits_of(ip: IpAddr) -> u128 {
    match ip {
        IpAddr::V4(v4) => u128::from(u32::from(v4)),
        IpAddr::V6(v6) => u128::from(v6),
    }
}

/// `value` with only its first `bits` bits of `width` (32 or 128) kept.
fn masked(value: u128, bits: u8, v4: bool) -> u128 {
    let width: u32 = if v4 { 32 } else { 128 };
    let bits = u32::from(bits).min(width);
    if bits == 0 {
        return 0;
    }
    let keep = u128::MAX << (128 - bits) >> (128 - width);
    value & keep
}

/// A word of the client's lines: printable ASCII alone, cut short, as text
/// that the service wrote reaches a person's terminal.
pub fn printable(text: &str, most: usize) -> String {
    let mut out: String = text.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(most).collect();
    if text.chars().count() > most {
        out.push_str("...");
    }
    out
}

/// The prefixes of a machine's name, one per class of the approval service
/// (vps-setup's eph-ssh): temp (`eph-`), kept (`keep-`), shared (`shared-`)
/// and shared kept (`shared-keep-`) machines.
pub const MACHINE_PREFIXES: [&str; 4] = ["eph-", "keep-", "shared-", "shared-keep-"];

/// Whether `name` is a machine's name: one of [`MACHINE_PREFIXES`] and 1 to
/// 40 of `a-z`, `0-9` and `-`. The direct lane's login name names a machine
/// only then.
pub fn machine_name(name: &str) -> bool {
    MACHINE_PREFIXES.iter().any(|prefix| {
        name.strip_prefix(prefix).is_some_and(|rest| {
            (1..=40).contains(&rest.len())
                && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A network holds its addresses and no other, IPv4 given as IPv6 too;
    /// a network that does not read, or with bits set past its length, is
    /// refused with its words.
    #[test]
    fn a_network_holds_its_own_addresses_alone() {
        let tailnet = Net::parse(TAILNET).unwrap();
        let cases: [(&str, bool); 8] = [
            ("100.64.0.1", true),
            ("100.101.102.103", true),
            ("100.127.255.255", true),
            ("100.128.0.1", false),
            ("100.63.255.255", false),
            ("10.0.0.1", false),
            ("::ffff:100.100.1.1", true),
            ("fd7a:115c:a1e0::1", false),
        ];
        for (ip, held) in cases {
            assert_eq!(tailnet.contains(ip.parse().unwrap()), held, "{ip}");
        }
        let v6 = Net::parse("fd7a:115c:a1e0::/48").unwrap();
        assert!(v6.contains("fd7a:115c:a1e0:ab12::3".parse().unwrap()));
        assert!(!v6.contains("fd7a:115c:a1e1::3".parse().unwrap()));
        let all = Net::parse("0.0.0.0/0").unwrap();
        assert!(all.contains("8.8.8.8".parse().unwrap()) && !all.contains("::1".parse().unwrap()));
        assert!(Net::parse("127.0.0.1/32").unwrap().contains("127.0.0.1".parse().unwrap()));
        for bad in ["100.64.0.0", "100.64.0.0/33", "100.64.0.1/10", "host/8", "100.64.0.0/x", "::1/129"] {
            assert!(Net::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(tailnet.to_string(), TAILNET);
    }

    /// A machine's name, and the names that are not one.
    #[test]
    fn a_machine_name_is_eph_and_forty_more() {
        for good in ["eph-12021017-ab12", "eph-a", &format!("eph-{}", "a".repeat(40))] {
            assert!(machine_name(good), "{good}");
        }
        for bad in
            ["root", "eph-", "EPH-a", "eph-A", "eph-a_b", "eph-a.b", &format!("eph-{}", "a".repeat(41)), "xeph-a"]
        {
            assert!(!machine_name(bad), "{bad}");
        }
    }

    /// The other classes' names: kept, shared and shared kept machines. As in the
    /// service's NAME_RE, `shared-keep-` alone is a shared machine named `keep-`.
    #[test]
    fn a_machine_name_may_be_of_each_class() {
        for good in [
            "keep-ab12cd",
            "shared-12111530-ab12",
            "shared-keep-ab12cd",
            "shared-keep-",
            &format!("keep-{}", "a".repeat(40)),
            &format!("shared-keep-{}", "a".repeat(40)),
        ] {
            assert!(machine_name(good), "{good}");
        }
        for bad in [
            "keep-",
            "shared-",
            "keepx-a",
            "sharedkeep-a",
            "KEEP-a",
            "keep-a.b",
            &format!("keep-{}", "a".repeat(41)),
            &format!("shared-keep-{}", "a".repeat(41)),
        ] {
            assert!(!machine_name(bad), "{bad}");
        }
    }

    /// The service's words reach a terminal as printable ASCII, cut short.
    #[test]
    fn printable_keeps_no_control_byte() {
        assert_eq!(printable("ok\x1b[2J done\r\n", 64), "ok[2J done");
        assert_eq!(printable("abcdef", 3), "abc...");
    }
}
