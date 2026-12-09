//! `podssh node --exit --routes auto[,cloud][,RANGE...]` (T-1095): the node
//! finds the networks that it reaches, so that its owner need not look each
//! one up. Each source is read at the node's start and is optional: a source
//! that fails is one line, and the others still count.
//!
//! 1. The kernel's tables of routes (`/proc/net/route`, `/proc/net/ipv6_route`):
//!    the connected networks alone, up, with no gateway, no reject and no
//!    cache entry; never the default route. A host with no such files
//!    (not Linux) finds nothing here, and says so.
//! 2. With the word `cloud`: the metadata service of the cloud whose VM this
//!    host is (`crate::routes_auto_cloud`), within 1 s.
//! 3. The resolvers of `/etc/resolv.conf`: the net's document has no field
//!    of a resolver, so each is said, with whether a network found holds it.
//!
//! Left out, each with its reason on a line: the default route, loopback,
//! link-local, `100.64.0.0/10` (the carriers' and the tailnets' shared
//! space) and Tailscale's IPv6 range, multicast, one host (a gateway's route
//! or the node's own address), and a public network, which the exit dials
//! with no range. Then `--routes-exclude`, which cuts a network found around
//! each range that it names. The words that `--routes` names itself stay as
//! given: they are the owner's. The result is a plain list of ranges, which
//! each reader of `--routes` reads as before.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

use podssh_ssh::LogLevel;

use crate::node::NodeArgs;
use crate::relay_settings::Refusal;

const ROUTES_V4: &str = "/proc/net/route";
const ROUTES_V6: &str = "/proc/net/ipv6_route";
/// The most bytes read of one file: a table longer than this is cut, and
/// what was read still counts.
const MAX_FILE: u64 = 1 << 20;

/// The flags of a route (`include/uapi/linux/route.h`, `ipv6_route.h`).
const RTF_UP: u32 = 0x0001;
const RTF_GATEWAY: u32 = 0x0002;
const RTF_REJECT: u32 = 0x0200;
const RTF_CACHE: u32 = 0x0100_0000;
const RTF_LOCAL: u32 = 0x8000_0000;

/// A network: its first address, each bit past the prefix clear, and the
/// prefix's length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Net {
    addr: IpAddr,
    bits: u8,
}

impl Net {
    /// The network of `addr`'s first `bits` bits; `None` past the family's.
    pub(crate) fn new(addr: IpAddr, bits: u8) -> Option<Net> {
        let width = width(addr);
        (bits <= width).then(|| Net { addr: from_value(value(addr) & mask(bits, width), addr.is_ipv4()), bits })
    }

    /// `ADDR/BITS` or one address, as a document's word reads (bits set past
    /// the prefix are cleared): a metadata service's answer.
    pub(crate) fn parse(word: &str) -> Option<Net> {
        let range = podssh_relay::serve::ranges::Range::parse(word.trim())?;
        Net::new(range.network(), range.bits())
    }

    /// Whether `other` is inside this one, or the same.
    pub(crate) fn holds(&self, other: &Net) -> bool {
        let width = width(self.addr);
        self.addr.is_ipv4() == other.addr.is_ipv4()
            && self.bits <= other.bits
            && value(other.addr) & mask(self.bits, width) == value(self.addr)
    }

    pub(crate) fn contains(&self, ip: IpAddr) -> bool {
        Net::new(ip, width(ip)).is_some_and(|one| self.holds(&one))
    }

    fn overlaps(&self, other: &Net) -> bool {
        self.holds(other) || other.holds(self)
    }

    /// This network without `cut`: itself when the two do not meet, nothing
    /// when `cut` holds it, else the networks beside `cut` at each length
    /// from this one's to `cut`'s, which together are this one less `cut`.
    pub(crate) fn without(&self, cut: &Net) -> Vec<Net> {
        if !self.overlaps(cut) {
            return vec![*self];
        }
        if cut.holds(self) {
            return Vec::new();
        }
        let (width, v4) = (width(self.addr), self.addr.is_ipv4());
        let at = value(cut.addr);
        ((self.bits + 1)..=cut.bits)
            .filter_map(|bits| {
                let beside = (at & mask(bits, width)) ^ (1u128 << (width - bits));
                Net::new(from_value(beside, v4), bits)
            })
            .collect()
    }
}

impl std::fmt::Display for Net {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.addr, self.bits)
    }
}

fn width(addr: IpAddr) -> u8 {
    if addr.is_ipv4() {
        32
    } else {
        128
    }
}

fn value(addr: IpAddr) -> u128 {
    match addr {
        IpAddr::V4(v4) => u128::from(u32::from(v4)),
        IpAddr::V6(v6) => u128::from(v6),
    }
}

fn from_value(value: u128, v4: bool) -> IpAddr {
    match v4 {
        // The value of an IPv4 network has 32 bits at most.
        true => IpAddr::V4(Ipv4Addr::from(value as u32)),
        false => IpAddr::V6(Ipv6Addr::from(value)),
    }
}

/// The first `bits` of `width` set. No shift reaches 128: that overflows.
fn mask(bits: u8, width: u8) -> u128 {
    let all = if width == 128 { u128::MAX } else { (1u128 << width) - 1 };
    if bits >= width {
        all
    } else {
        all & !(all >> bits)
    }
}

/// A network found, and where from, as its line says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub net: Net,
    pub from: String,
}

/// The connected networks of a text of `/proc/net/route`, with each
/// device: a line for each route after the header, `Iface Destination
/// Gateway Flags RefCnt Use Metric Mask ...`, the addresses as the kernel
/// keeps them in memory (network order), printed as this host's integers.
pub(crate) fn kernel_v4(text: &str) -> Vec<(Net, String)> {
    let address = |hex: &str| u32::from_str_radix(hex, 16).ok().map(|v| Ipv4Addr::from(v.to_ne_bytes()));
    let route = |line: &str| {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 8 {
            return None;
        }
        let (dest, gateway, mask) = (address(f[1])?, address(f[2])?, address(f[7])?);
        let flags = u32::from_str_radix(f[3], 16).ok()?;
        let connected = flags & RTF_UP != 0 && flags & (RTF_GATEWAY | RTF_REJECT) == 0 && gateway.is_unspecified();
        // A mask whose ones are not all first names no prefix.
        let mask = u32::from(mask);
        let bits = mask.leading_ones();
        (connected && mask.count_ones() == bits).then_some(())?;
        Some((Net::new(IpAddr::V4(dest), bits as u8)?, f[0].to_string()))
    };
    text.lines().skip(1).filter_map(route).collect()
}

/// The connected networks of a text of `/proc/net/ipv6_route`, with each
/// device: the destination and its length in hex, the source and its
/// length, the next hop, the metric, two counts, the flags and the device.
/// The loopback's entries and the local table's are not networks.
pub(crate) fn kernel_v6(text: &str) -> Vec<(Net, String)> {
    let route = |line: &str| {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 || f[9] == "lo" {
            return None;
        }
        let dest = Ipv6Addr::from(u128::from_str_radix(f[0], 16).ok()?);
        let bits = u8::from_str_radix(f[1], 16).ok()?;
        let hop = u128::from_str_radix(f[4], 16).ok()?;
        let flags = u32::from_str_radix(f[8], 16).ok()?;
        let off = RTF_GATEWAY | RTF_REJECT | RTF_CACHE | RTF_LOCAL;
        (flags & RTF_UP != 0 && flags & off == 0 && hop == 0).then_some(())?;
        Some((Net::new(IpAddr::V6(dest), bits)?, f[9].to_string()))
    };
    text.lines().filter_map(route).collect()
}

/// The resolvers of a text of `/etc/resolv.conf`: each `nameserver` line's
/// address, its zone (`%eth0`) dropped; a comment or another line is passed
/// over.
pub(crate) fn resolvers(text: &str) -> Vec<IpAddr> {
    let resolver = |line: &str| {
        let mut words = line.split_whitespace();
        (words.next()? == "nameserver").then_some(())?;
        let word = words.next()?;
        word.split('%').next()?.parse::<IpAddr>().ok()
    };
    text.lines().filter_map(resolver).collect()
}

/// Why a network found is no route of the net, or `None` when it is one.
/// `own` is this host's addresses.
pub(crate) fn left_out(net: &Net, own: &[IpAddr]) -> Option<&'static str> {
    let reserved: [(&str, &'static str); 8] = [
        ("127.0.0.0/8", "loopback"),
        ("::1/128", "loopback"),
        ("169.254.0.0/16", "link-local"),
        ("fe80::/10", "link-local"),
        ("100.64.0.0/10", "inside 100.64.0.0/10, the shared space of carriers and tailnets"),
        ("fd7a:115c:a1e0::/48", "inside Tailscale's IPv6 range"),
        ("224.0.0.0/4", "multicast"),
        ("ff00::/8", "multicast"),
    ];
    if net.bits == 0 {
        return Some("the default route: --exit lends this host's egress already");
    }
    if net.bits == width(net.addr) {
        return Some(match own.iter().any(|ip| ip.to_canonical() == net.addr) {
            true => "this host's own address",
            false => "one host, not a network",
        });
    }
    let mut reserved = reserved.iter().filter_map(|(word, why)| Some((Net::parse(word)?, *why)));
    if let Some((_, why)) = reserved.find(|(range, _)| range.overlaps(net)) {
        return Some(why);
    }
    if podssh_relay::serve::policy::public(net.addr) {
        return Some("a public network, which the exit dials with no range");
    }
    None
}

/// What the found networks give: those kept, then each left out with why.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub kept: Vec<Found>,
    pub left: Vec<(Found, String)>,
}

/// The networks of `found` that are routes of the net, in their order: each
/// that [`left_out`] keeps, cut around each range of `excludes`, and held by
/// no other one found (a VPC holds its subnet; two sources find one network).
pub(crate) fn plan(found: Vec<Found>, excludes: &[Net], own: &[IpAddr]) -> Plan {
    let mut out = Plan::default();
    let mut pieces = Vec::new();
    for one in found {
        if let Some(why) = left_out(&one.net, own) {
            out.left.push((one, why.to_string()));
            continue;
        }
        let mut cut = vec![one.net];
        for exclude in excludes {
            cut = cut.iter().flat_map(|net| net.without(exclude)).collect();
        }
        let named: Vec<String> = excludes.iter().filter(|e| e.overlaps(&one.net)).map(Net::to_string).collect();
        if cut.is_empty() {
            out.left.push((one, format!("--routes-exclude {}", named.join(", "))));
            continue;
        }
        let from = match cut == [one.net] {
            true => one.from.clone(),
            false => format!("{}, cut around --routes-exclude {} from {}", one.from, named.join(", "), one.net),
        };
        pieces.extend(cut.into_iter().map(|net| Found { net, from: from.clone() }));
    }
    for (at, one) in pieces.iter().enumerate() {
        // The first of two that are the same stays; the widest that holds a
        // narrower one is named.
        let wider = pieces
            .iter()
            .enumerate()
            .filter(|(other, by)| *other != at && by.net.holds(&one.net) && (by.net != one.net || *other < at))
            .min_by_key(|(_, by)| by.net.bits);
        match wider {
            Some((_, by)) => out.left.push((one.clone(), format!("inside {}, from {}", by.net, by.from))),
            None => out.kept.push(one.clone()),
        }
    }
    out
}

/// The words of `--routes`: `auto`, `cloud`, and the ranges given.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Asked {
    pub auto: bool,
    pub cloud: bool,
    pub given: Vec<String>,
}

pub(crate) fn read_asked(text: &str) -> Asked {
    let mut asked = Asked::default();
    for word in text.split(',').map(str::trim) {
        match word {
            "auto" => asked.auto = true,
            "cloud" => asked.cloud = true,
            _ => asked.given.push(word.to_string()),
        }
    }
    asked
}

/// The node's arguments with `--routes auto` read into ranges, or `None`
/// when it has no word to find. A node with neither `--exit` nor `--relay`
/// is left to the exit's own check, which refuses `--routes` in its words.
///
/// Each word is checked first, and nothing is read before (T-1107). The
/// relay role of `--relay` reads its ranges at its start, so its networks
/// are found now, with a line for each. An exit alone finds them later,
/// once its road's own checks passed (a pair that is missing, a door): its
/// `routes` are then the ranges given, and [`found_later`] gives the rest
/// as `crate::node_exit` asks for it, so that a refusal of the node's input
/// comes before any scan and before a cloud's metadata service is asked.
pub(crate) fn expand(args: &NodeArgs, err: &mut dyn Write) -> Result<Option<NodeArgs>, Refusal> {
    expand_with(args, err, &mut |later| {
        let _ = LATER.set(later);
    })
}

/// [`expand`], with `keep` taking what an exit alone finds later (a test
/// keeps it in place of the process's).
pub(crate) fn expand_with(
    args: &NodeArgs,
    err: &mut dyn Write,
    keep: &mut dyn FnMut(Later),
) -> Result<Option<NodeArgs>, Refusal> {
    let asked = args.routes.as_deref().map(read_asked).unwrap_or_default();
    if !asked.auto {
        let why = match (asked.cloud, args.routes_exclude.is_some()) {
            (true, _) => "--routes cloud asks a cloud's metadata service beside auto: give --routes auto,cloud",
            (false, true) => "--routes-exclude leaves ranges out of what --routes auto finds: give --routes auto too",
            (false, false) => return Ok(None),
        };
        return Err(Refusal::usage(why));
    }
    if !args.exit && !args.relay {
        return Ok(None);
    }
    let text = args.routes.as_deref().unwrap_or_default();
    if asked.given.iter().any(String::is_empty) {
        return Err(Refusal::usage(format!("--routes {text}: an empty word, between two commas or at an end")));
    }
    let given = ranges("--routes", &asked.given.join(","), args.exit)?;
    // A flag given empty names no range: it is a slip, never "none".
    let excludes = match args.routes_exclude.as_deref() {
        Some(text) if text.trim().is_empty() => {
            let why = "--routes-exclude names no range: give ADDR/BITS or one address, or leave it out";
            return Err(Refusal::usage(why));
        }
        Some(text) => ranges("--routes-exclude", text, false)?,
        None => Vec::new(),
    };
    let later = Later { cloud: asked.cloud, words: asked.given.clone(), given, excludes };
    if !args.relay {
        let routes = (!later.words.is_empty()).then(|| later.words.join(","));
        keep(later);
        return Ok(Some(NodeArgs { routes, ..args.clone() }));
    }
    let mut words = later.words.clone();
    words.extend(find(&later, args.exit, err));
    let routes = (!words.is_empty()).then(|| words.join(","));
    Ok(Some(NodeArgs { routes, ..args.clone() }))
}

/// What an exit alone finds once its road's checks passed: the words of
/// `--routes` already checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Later {
    pub cloud: bool,
    /// The ranges given beside `auto`, as given.
    pub words: Vec<String>,
    given: Vec<Net>,
    excludes: Vec<Net>,
}

static LATER: OnceLock<Later> = OnceLock::new();
static FOUND: OnceLock<Vec<String>> = OnceLock::new();

/// The networks that `--routes auto` of an exit alone found, past the
/// ranges given: read once, at the first call, with a line for each on
/// stderr; none when the node asked for none.
pub(crate) fn found_later() -> &'static [String] {
    let Some(later) = LATER.get() else { return &[] };
    FOUND.get_or_init(|| find(later, true, &mut std::io::stderr()))
}

/// The networks found, past the ranges given, each said with where from,
/// then the list that `--routes` takes.
fn find(later: &Later, exit: bool, err: &mut dyn Write) -> Vec<String> {
    let mut found = Vec::new();
    // Each table of the kernel, and its parser: a network and its device a line.
    type Parse = fn(&str) -> Vec<(Net, String)>;
    let tables: [(&str, Parse); 2] = [(ROUTES_V4, kernel_v4), (ROUTES_V6, kernel_v6)];
    for (file, read) in tables {
        match text_of(file) {
            Ok(text) => found.extend(read(&text).into_iter().map(|(net, device)| Found {
                net,
                from: format!("the kernel's routes, on {}", podssh_ws::text::one_line(&device)),
            })),
            Err(why) => say(err, &format!("{file}: {why}; no network of it is found")),
        }
    }
    if later.cloud {
        found.extend(crate::routes_auto_cloud::find(err));
    }
    let plan = plan(found, &later.excludes, &crate::node_exit_own::addresses());
    for one in &plan.kept {
        say(err, &format!("{}, from {}", one.net, one.from));
    }
    for (one, why) in &plan.left {
        say(err, &format!("{} from {} is left out: {why}", one.net, one.from));
    }
    tell_resolvers(&plan.kept, err);
    let new: Vec<String> =
        plan.kept.iter().filter(|one| !later.given.contains(&one.net)).map(|one| one.net.to_string()).collect();
    let mut words = later.words.clone();
    words.extend(new.iter().cloned());
    let list = words.join(",");
    match (plan.kept.is_empty(), exit) {
        (true, _) => say(err, "found no network to route"),
        (false, true) => say(
            err,
            &format!(
                "routes {list}; the net's owner lists them for --exit auto with podssh net add NAME KEY --roles \
                 node,exit --routes {list}"
            ),
        ),
        (false, false) => say(err, &format!("routes {list}")),
    }
    new
}

/// The ranges of a flag's text, as `--routes` reads them; none for an
/// empty text. `exit`: a range of public addresses alone is refused, as an
/// exit dials those with no range (`crate::node_routes`).
fn ranges(flag: &str, text: &str, exit: bool) -> Result<Vec<Net>, Refusal> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let list =
        podssh_relay::serve::ranges::list(text).map_err(|why| Refusal::usage(format!("{flag} {text}: {why}")))?;
    if exit {
        crate::node_routes::refuse_public(flag, &list)?;
    }
    Ok(list.iter().filter_map(|(_, range)| Net::new(range.network(), range.bits())).collect())
}

/// Each resolver of `/etc/resolv.conf`, on a line: the net's document has
/// no field of a resolver, so the owner reads where the members reach it.
fn tell_resolvers(kept: &[Found], err: &mut dyn Write) {
    let file = crate::dns_road::RESOLV_CONF;
    let text = match text_of(file) {
        Ok(text) => text,
        Err(why) => return say(err, &format!("{file}: {why}; no resolver is said")),
    };
    for ip in resolvers(&text) {
        let said = match kept.iter().find(|one| one.net.contains(ip)) {
            Some(one) => format!("is inside {}: a member reaches it through this node", one.net),
            None if ip.is_loopback() => "is this host's own: no member reaches it".to_string(),
            None => "is inside no network found: a member reaches it only by a range that holds it".to_string(),
        };
        say(err, &format!("the resolver {ip} of {file} {said}"));
    }
}

/// A file's text, at most [`MAX_FILE`] bytes of it; why it cannot be read.
/// The host's own files, named by podssh: the open does not wait, so one
/// that is no regular file is passed over at once (T-1239).
pub(crate) fn text_of(path: &str) -> Result<String, String> {
    let said = |e: std::io::Error| crate::secret_file::public_said(std::path::Path::new(path), &e);
    let (file, _) = crate::secret_file::open_public(std::path::Path::new(path)).map_err(said)?;
    let mut text = String::new();
    file.take(MAX_FILE).read_to_string(&mut text).map_err(|e| podssh_ws::text::said(&e))?;
    Ok(text)
}

/// One line of `--routes auto`.
pub(crate) fn say(err: &mut dyn Write, text: &str) {
    crate::journal::line(err, LogLevel::Info, &format!("podssh node: --routes auto: {text}"));
}

#[cfg(test)]
#[path = "routes_auto_tests.rs"]
mod tests;
