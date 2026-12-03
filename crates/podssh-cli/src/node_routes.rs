//! The ranges of an exit's `--routes`, judged before the node reads or
//! dials anything (T-1107). An exit dials each public address with no
//! range (`crate::node_exit`), so a range of public addresses alone, as
//! `8.8.8.0/24`, changes nothing that the exit does: it is refused (64)
//! with why, not taken in silence. One address alone stays, as the exit
//! dials an address of its own host only where a range names it alone
//! (T-432), and such an address can be public. A range that holds a range
//! that is not public, as `172.0.0.0/8` holds `172.16.0.0/12`, stays too.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use podssh_relay::serve::policy::public;
use podssh_relay::serve::ranges::Range;

use crate::relay_settings::Refusal;

/// The ranges that are not public, which a range whose first and last
/// addresses are public can still hold.
const NOT_PUBLIC: [&str; 22] = [
    "0.0.0.0/8",
    "10.0.0.0/8",
    "100.64.0.0/10",
    "127.0.0.0/8",
    "168.63.129.16/32",
    "169.254.0.0/16",
    "172.16.0.0/12",
    "192.0.0.0/24",
    "192.0.2.0/24",
    "192.168.0.0/16",
    "198.18.0.0/15",
    "198.51.100.0/24",
    "203.0.113.0/24",
    "224.0.0.0/4",
    "240.0.0.0/4",
    "::/128",
    "::1/128",
    "::ffff:0:0/96",
    "2001:db8::/32",
    "fc00::/7",
    "fe80::/10",
    "ff00::/8",
];

/// Whether `range` holds public addresses alone, and more than one.
pub(crate) fn only_public(range: &Range) -> bool {
    let first = range.network();
    let width = if first.is_ipv4() { 32 } else { 128 };
    if range.bits() >= width || !public(first) || !public(last(range)) {
        return false;
    }
    let holds = |other: &Range| range.contains(other.network()) || other.contains(first);
    !NOT_PUBLIC.iter().filter_map(|word| Range::parse(word)).any(|other| holds(&other))
}

/// The last address of `range`: each bit past its prefix set.
fn last(range: &Range) -> IpAddr {
    let bits = u32::from(range.bits());
    match range.network() {
        // A shift by the whole width is no shift: `checked_shr` gives none.
        IpAddr::V4(v4) => IpAddr::V4(Ipv4Addr::from(u32::from(v4) | u32::MAX.checked_shr(bits).unwrap_or(0))),
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from(u128::from(v6) | u128::MAX.checked_shr(bits).unwrap_or(0))),
    }
}

/// The first range of `list` (each word as given) that holds public
/// addresses alone, refused (64) in the words of `flag`.
pub(crate) fn refuse_public(flag: &str, list: &[(String, Range)]) -> Result<(), Refusal> {
    match list.iter().find(|(_, range)| only_public(range)) {
        Some((word, _)) => Err(Refusal::usage(format!(
            "{flag} {word}: a public network, which an exit dials with no range; --routes names private ranges, or \
             one address of this host alone (ADDR/32)"
        ))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One table: whether each range holds public addresses alone.
    #[test]
    fn a_range_of_public_addresses_alone_is_known() {
        let table: &[(&str, bool)] = &[
            ("8.8.8.0/24", true),
            ("1.0.0.0/8", true),
            ("2606:4700::/32", true),
            ("8.8.8.8", false),
            ("8.8.8.8/32", false),
            ("2606:4700::1111", false),
            ("10.0.0.0/8", false),
            ("192.168.1.0/24", false),
            ("fd00::/8", false),
            ("172.0.0.0/8", false),
            ("0.0.0.0/0", false),
            ("::/0", false),
            ("100.64.0.0/10", false),
            ("203.0.112.0/23", false),
        ];
        for (word, want) in table {
            let range = Range::parse(word).expect("a range");
            assert_eq!(only_public(&range), *want, "{word}");
        }
    }

    #[test]
    fn the_refusal_names_the_range_and_why() {
        let list: Vec<(String, Range)> =
            ["10.0.0.0/8", "8.8.8.0/24"].iter().map(|w| (w.to_string(), Range::parse(w).unwrap())).collect();
        let refusal = refuse_public("--routes", &list).expect_err("refused");
        assert_eq!(refusal.code, crate::exit_codes::EXIT_USAGE);
        assert!(refusal.message.starts_with("--routes 8.8.8.0/24: a public network"), "{}", refusal.message);
        assert!(refuse_public("--routes", &list[..1]).is_ok());
    }
}
