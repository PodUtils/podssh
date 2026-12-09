//! The sections of `doctor` that connect, each a part of the report that
//! runs on its own (T-511): which of them run, in the order of the report,
//! and how many start together. `--quick` keeps this host, the egress and
//! the relay, what each run of `ssh` and `proxy` needs, with the roads that
//! the run names (`--forwarder`, `--shadowsocks`, `--via`, `--vless`,
//! `--hysteria`, `--tuic`), and a line names the sections that it left out.

use podssh_relay::failover::Mode;
use podssh_relay::relay::RelayList;
use podssh_ws::Trust;

use super::parts::{self, Ended, Seat};
use super::Report;
use crate::relay_settings::Refusal;
use crate::settings::Defaults;

/// The most sections that `--jobs` and `DoctorJobs` name; a number above
/// the sections of a run starts each of them.
pub const MOST_JOBS: usize = 64;

/// What the checks of the network take.
pub(super) struct Checks<'a> {
    pub(super) relays: &'a RelayList,
    pub(super) trust: &'a Trust,
    pub(super) failover: Mode,
    pub(super) full: bool,
    pub(super) forwarders: &'a [crate::forwarder::Forwarder],
    /// The servers of `--shadowsocks`, when it names a file.
    pub(super) servers: Option<&'a crate::shadowsocks::Servers>,
    /// The second proxy of `--via` or `PODSSH_VIA`.
    pub(super) road: Option<&'a crate::via::Road>,
    /// The servers of `--vless`, when it names a file.
    pub(super) links: Option<&'a crate::vless::Servers>,
    /// `--early-data`: the word the VLESS check offers (T-758).
    pub(super) early: Option<&'a str>,
    /// The servers of `--hysteria`, when it names a file (T-580).
    pub(super) hysteria: Option<&'a crate::hysteria::Servers>,
    /// The servers of `--tuic`, when it names a file (T-581).
    pub(super) tuic: Option<&'a crate::tuic::Servers>,
    /// The TURN server of `--turn`, when it names one (T-621).
    pub(super) turn: Option<&'a crate::turn::Road>,
    /// The tunnel of `--devtunnel`, when it names one (T-755).
    pub(super) devtunnel: Option<&'a crate::ssh::cloud::devtunnel::Target>,
    /// The cover name of `--cover`, whose credential is checked alone (T-766).
    pub(super) cover: Option<&'a str>,
    /// The exit of `--exit NAME` (T-458).
    pub(super) exit: Option<&'a super::exit::Plan>,
    /// The zone of `--dns-zone` and its resolver (T-875).
    pub(super) dns: Option<&'a super::dns_zone::Plan>,
    /// `--quick`: the roads that the run did not ask for are left out.
    pub(super) quick: bool,
    /// How many sections start together.
    pub(super) jobs: usize,
    /// What the path does to a stream, with `--full` (T-325).
    pub(super) stream: Option<&'a super::stream::Plan>,
    /// The STUN servers of the line `nat`, or none (T-641).
    pub(super) stun: &'a super::nat::Setting,
}

/// A section that connects, or a part of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// What the proxy lets through, or port 22 straight out, and names.
    Network,
    /// The quick tunnel's UDP and its road over TCP.
    QuickTunnel,
    /// The NAT's mapping, by two STUN servers (T-641).
    Nat,
    Relay,
    Forwarders,
    Shadowsocks,
    Via,
    Vless,
    /// The servers of `--hysteria`, where UDP passes (T-580).
    Hysteria,
    /// The servers of `--tuic`, where UDP passes (T-581).
    Tuic,
    /// The TURN server of `--turn`, a road over TCP (T-621).
    Turn,
    /// The tunnel of `--devtunnel`, a road over TCP (T-755).
    Devtunnel,
    /// A resolver's TXT query for the zone of `--dns-zone`, over UDP (T-875).
    Dns,
    /// The exit of `--exit NAME` (T-458).
    Exit,
    /// What the path does to a stream (T-325).
    Stream,
    #[cfg(feature = "iroh")]
    Iroh,
    #[cfg(feature = "tor")]
    Tor,
    /// The GSRN road's TLS with SRP, and its relay once a secret is named (T-707).
    #[cfg(feature = "gsr")]
    Gsr,
    /// The API's host of OpenTunnel (T-531).
    OpenTunnel,
    Derp,
    /// The public carriers of Q65 that this host reaches (T-435).
    Carriers,
    Pairs,
    /// The net held, and its member relays (T-435).
    Net,
}

impl Kind {
    /// The section of the report that its lines are in.
    fn section(self) -> &'static str {
        match self {
            Kind::Network | Kind::QuickTunnel | Kind::Nat => "egress",
            Kind::Relay => "relay",
            Kind::Forwarders => "forwarders",
            Kind::Shadowsocks => "shadowsocks",
            Kind::Via => "via",
            Kind::Vless => "vless",
            Kind::Hysteria => "hysteria",
            Kind::Tuic => "tuic",
            Kind::Turn => "turn",
            Kind::Devtunnel => "devtunnel",
            Kind::Dns => "dns",
            Kind::Exit => "exit",
            Kind::Stream => "stream",
            #[cfg(feature = "iroh")]
            Kind::Iroh => "iroh",
            #[cfg(feature = "tor")]
            Kind::Tor => "tor",
            #[cfg(feature = "gsr")]
            Kind::Gsr => "gsr",
            Kind::OpenTunnel => "opentunnel",
            Kind::Derp => "derp",
            Kind::Carriers => "carriers",
            Kind::Pairs => "pairs",
            Kind::Net => "net",
        }
    }

    /// Whether it begins its section: the egress's parts go on after its
    /// lines that open nothing, which come first.
    fn opens(self) -> bool {
        !matches!(self, Kind::Network | Kind::QuickTunnel | Kind::Nat)
    }
}

/// The parts of a run, in the order of the report: the roads that the run
/// names, when it names them; with `quick`, none of the roads that it did
/// not ask for. The probes of a stream, with `--full`, come last: their
/// quiet stream holds its part for minutes, and a part's lines wait for
/// each part before it.
pub(super) fn kinds(quick: bool, servers: bool, road: bool, links: bool, exit: bool, stream: bool) -> Vec<Kind> {
    let mut kinds = vec![Kind::Network];
    if !quick {
        kinds.extend([Kind::QuickTunnel, Kind::Nat]);
    }
    kinds.extend([Kind::Relay, Kind::Forwarders]);
    let named = [(servers, Kind::Shadowsocks), (road, Kind::Via), (links, Kind::Vless), (exit, Kind::Exit)];
    kinds.extend(named.into_iter().filter(|(on, _)| *on).map(|(_, kind)| kind));
    if !quick {
        #[cfg(feature = "iroh")]
        kinds.push(Kind::Iroh);
        #[cfg(feature = "tor")]
        kinds.push(Kind::Tor);
        #[cfg(feature = "gsr")]
        kinds.push(Kind::Gsr);
        kinds.extend([Kind::OpenTunnel, Kind::Derp, Kind::Carriers, Kind::Pairs, Kind::Net]);
    }
    if stream {
        kinds.push(Kind::Stream);
    }
    kinds
}

/// A road over TCP that a run names: the roads over QUIC go after each of
/// them (Q82).
fn over_tcp(k: &Kind) -> bool {
    matches!(k, Kind::Forwarders | Kind::Shadowsocks | Kind::Via | Kind::Vless | Kind::Turn | Kind::Devtunnel)
}

/// Each section that connects, at most `jobs` at once, into the report in
/// its order; the lines of each section go out as `parts` lets them.
pub(super) async fn network(report: &mut Report<'_>, checks: &Checks<'_>) {
    let (servers, road, links) = (checks.servers.is_some(), checks.road.is_some(), checks.links.is_some());
    let mut kinds = kinds(checks.quick, servers, road, links, checks.exit.is_some(), checks.stream.is_some());
    // TURN's after VLESS's, the last of the roads over TCP (T-621).
    if checks.turn.is_some() {
        let tcp = |k: &Kind| matches!(k, Kind::Forwarders | Kind::Shadowsocks | Kind::Via | Kind::Vless);
        let after = kinds.iter().rposition(tcp).map_or(kinds.len(), |at| at + 1);
        kinds.insert(after, Kind::Turn);
    }
    // Dev Tunnels' after TURN's: the last of the roads over TCP (T-755).
    if checks.devtunnel.is_some() {
        let after = kinds.iter().rposition(over_tcp).map_or(kinds.len(), |at| at + 1);
        kinds.insert(after, Kind::Devtunnel);
    }
    // After the roads over TCP that the run names (Q82).
    if checks.hysteria.is_some() {
        let after = kinds.iter().rposition(over_tcp).map_or(kinds.len(), |at| at + 1);
        kinds.insert(after, Kind::Hysteria);
    }
    // TUIC's after Hysteria's: both over QUIC, after the roads over TCP.
    if checks.tuic.is_some() {
        let before = |k: &Kind| over_tcp(k) || matches!(k, Kind::Hysteria);
        let after = kinds.iter().rposition(before).map_or(kinds.len(), |at| at + 1);
        kinds.insert(after, Kind::Tuic);
    }
    // The DNS road's queries last of the roads that the run names (T-875).
    if checks.dns.is_some() {
        let before = |k: &Kind| over_tcp(k) || matches!(k, Kind::Hysteria | Kind::Tuic);
        let after = kinds.iter().rposition(before).map_or(kinds.len(), |at| at + 1);
        kinds.insert(after, Kind::Dns);
    }
    let json = report.json;
    let start = |i: usize, seat: Seat| part(kinds[i], seat, json, checks);
    let ended = parts::run(&mut *report.out, kinds.len(), checks.jobs, start).await;
    for one in ended {
        report.absorb(one);
    }
}

/// One part: its section opened, or the egress's gone on with, then its
/// checks.
async fn part(kind: Kind, mut seat: Seat, json: bool, checks: &Checks<'_>) -> Ended {
    let mut report = Report::new(&mut seat);
    report.json = json;
    match kind.opens() {
        true => report.section(kind.section()),
        false => report.section = kind.section().to_string(),
    }
    checks_of(kind, &mut report, checks).await;
    report.ended()
}

/// The checks of one part, as they ran one section after another.
async fn checks_of(kind: Kind, report: &mut Report<'_>, checks: &Checks<'_>) {
    let Checks { relays, trust, failover, full, forwarders, servers, road, links, .. } = *checks;
    match kind {
        Kind::Network => super::net::check_network(report, relays, trust).await,
        Kind::QuickTunnel => {
            // Whether UDP reaches the quick tunnel's edge, Cloudflare's,
            // with --full alone (T-359).
            super::quick::udp_out(report, full).await;
            // And which road over TCP reaches it, inside WARP's tunnel too (T-374).
            super::quick::edge_road(report, full).await;
        }
        // Unasked, two public STUN servers by default (Q86).
        Kind::Nat => super::nat::check(report, checks.stun).await,
        Kind::Relay => match checks.cover {
            // A cover moves /health and the documents off the public
            // listener: the credential is the relay check there (T-766).
            Some(name) => super::cover::check(report, name, relays, trust).await,
            None => {
                super::relay_checks::check(report, relays, trust, failover, full).await;
                // After the relay's own checks, in their part, so that no other
                // section opens a connection to the relay beside it (T-747).
                super::burst::check(report, relays, trust).await;
                // The quick tunnel's relay leg, in the relay's part for the same
                // reason; --quick leaves the edge out (T-1158).
                if !checks.quick {
                    super::quick::relay_leg(report, relays, trust, failover, full).await;
                }
            }
        },
        Kind::Forwarders => match forwarders.is_empty() {
            true => super::forwarder::fallback_line(report, relays),
            false => super::forwarder::check(report, forwarders, trust).await,
        },
        Kind::Shadowsocks => {
            if let Some(servers) = servers {
                super::shadowsocks::check(report, servers, trust).await;
            }
        }
        Kind::Via => {
            if let Some(road) = road {
                super::via::check(report, road).await;
            }
        }
        Kind::Vless => {
            if let Some(servers) = links {
                super::vless::check(report, servers, trust, checks.early).await;
            }
        }
        Kind::Hysteria => {
            if let Some(servers) = checks.hysteria {
                super::hysteria::check(report, servers, trust).await;
            }
        }
        Kind::Tuic => {
            if let Some(servers) = checks.tuic {
                super::tuic::check(report, servers, trust).await;
            }
        }
        Kind::Turn => {
            if let Some(road) = checks.turn {
                super::turn::check(report, road).await;
            }
        }
        Kind::Devtunnel => {
            if let Some(target) = checks.devtunnel {
                super::devtunnel::check(report, target, trust).await;
            }
        }
        Kind::Dns => {
            if let Some(plan) = checks.dns {
                super::dns_zone::check(report, plan).await;
            }
        }
        Kind::Exit => {
            if let Some(plan) = checks.exit {
                super::exit::check(report, plan, trust).await;
            }
        }
        Kind::Stream => {
            if let Some(plan) = checks.stream {
                super::stream::check(report, plan, trust).await;
            }
        }
        #[cfg(feature = "iroh")]
        Kind::Iroh => super::iroh::relay(report, trust).await,
        #[cfg(feature = "tor")]
        Kind::Tor => super::tor::check(report, trust, full).await,
        #[cfg(feature = "gsr")]
        Kind::Gsr => super::gsr::check(report, full).await,
        Kind::OpenTunnel => super::opentunnel::check(report, trust).await,
        Kind::Derp => super::derp::check(report, trust).await,
        Kind::Carriers => super::carriers::check(report, trust).await,
        Kind::Pairs => {
            let stored = super::pairs::stored(report);
            super::pairs::presence(report, &stored, trust).await;
        }
        Kind::Net => super::members::check(report, trust).await,
    }
}

/// How many sections start together: `--jobs N`, else `DoctorJobs` of the
/// settings file, else each of them (Q73).
pub(super) fn jobs(flag: Option<&str>, file: &Defaults) -> Result<usize, Refusal> {
    let words = format!("a number of sections from 1 to {MOST_JOBS}");
    if let Some(text) = flag {
        return count(text).ok_or_else(|| Refusal::usage(format!("--jobs {text}: give {words}")));
    }
    match &file.doctor_jobs {
        // The file's value was checked as the file was read; one that a test
        // puts in by hand is refused here, as 78.
        Some(value) => count(&value.text)
            .ok_or_else(|| Refusal::config(format!("{}: DoctorJobs {:?}: {words}", value.at, value.text))),
        None => Ok(usize::MAX),
    }
}

/// A number of sections: 1 to [`MOST_JOBS`].
pub(crate) fn count(text: &str) -> Option<usize> {
    text.trim().parse::<usize>().ok().filter(|n| (1..=MOST_JOBS).contains(n))
}

/// What `--quick` leaves out, in the order of the report.
fn left_out() -> Vec<&'static str> {
    let mut names =
        vec!["the quick tunnel's edge (its roots, UDP out, edge road, edge relay leg)", "the NAT's mapping (nat)"];
    #[cfg(feature = "iroh")]
    names.push("iroh (bind UDP and its relays)");
    #[cfg(feature = "tor")]
    names.push("tor");
    #[cfg(feature = "gsr")]
    names.push("gsr");
    names.extend(["OpenTunnel", "DERP", "the public carriers", "the pairs", "the net held"]);
    names
}

/// The line of `--quick`: the sections that it left out, ????, as checks
/// that did not run, in a section of its own at the end.
pub(super) fn left_out_line(report: &mut Report<'_>) {
    let names = left_out();
    let list = match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.join(""),
    };
    report.section("left out");
    report.unknown("sections", format!("not checked with --quick: {list}; a run without --quick checks them"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Value;

    /// The order of the report, and `--quick`'s parts: the egress, the
    /// relay, the forwarders and each road that the run names.
    #[test]
    fn the_parts_are_in_the_order_of_the_report_and_quick_keeps_the_roads_named() {
        let whole = kinds(false, false, false, false, false, false);
        assert_eq!(whole[..5], [Kind::Network, Kind::QuickTunnel, Kind::Nat, Kind::Relay, Kind::Forwarders]);
        assert_eq!(whole[whole.len() - 4..], [Kind::Derp, Kind::Carriers, Kind::Pairs, Kind::Net]);
        assert_eq!(kinds(true, false, false, false, false, false), [Kind::Network, Kind::Relay, Kind::Forwarders]);
        let named = kinds(true, true, true, true, true, false);
        assert_eq!(named[3..], [Kind::Shadowsocks, Kind::Via, Kind::Vless, Kind::Exit]);
        let probed = kinds(false, false, false, false, false, true);
        assert_eq!(probed[probed.len() - 2..], [Kind::Net, Kind::Stream], "the long part last (T-325)");
        assert!(!named.contains(&Kind::Derp) && !named.contains(&Kind::QuickTunnel), "{named:?}");
        assert!(!named.contains(&Kind::Nat), "--quick leaves the NAT's line out (T-641): {named:?}");
        assert!(!named.contains(&Kind::Carriers) && !named.contains(&Kind::Net), "{named:?}");
        assert!(!named.contains(&Kind::OpenTunnel) && whole.contains(&Kind::OpenTunnel), "{whole:?}");
        let sections: Vec<&str> = kinds(false, true, false, false, false, false).iter().map(|k| k.section()).collect();
        assert_eq!(sections[..6], ["egress", "egress", "egress", "relay", "forwarders", "shadowsocks"]);
        assert!(!Kind::Network.opens() && !Kind::QuickTunnel.opens() && !Kind::Nat.opens() && Kind::Relay.opens());
    }

    /// `--jobs` before `DoctorJobs`, each at once with neither; a bad
    /// flag is 64, a bad value of the file 78, with its line.
    #[test]
    fn jobs_come_from_the_flag_the_file_or_each_at_once() {
        let none = Defaults::default();
        assert_eq!(jobs(None, &none).unwrap(), usize::MAX);
        assert_eq!(jobs(Some("1"), &none).unwrap(), 1);
        let file = Defaults { doctor_jobs: Some(Value { text: "2".into(), at: "f:3".into() }), ..Defaults::default() };
        assert_eq!(jobs(None, &file).unwrap(), 2);
        assert_eq!(jobs(Some("5"), &file).unwrap(), 5, "the flag wins");
        for bad in ["0", "65", "-1", "two", ""] {
            let refusal = jobs(Some(bad), &none).unwrap_err();
            assert_eq!(refusal.code, crate::exit_codes::EXIT_USAGE, "{bad:?}");
            assert_eq!(refusal.message, format!("--jobs {bad}: give a number of sections from 1 to 64"));
        }
        let many = Value { text: "many".into(), at: "f:3".into() };
        let bad = Defaults { doctor_jobs: Some(many), ..Defaults::default() };
        let refusal = jobs(None, &bad).unwrap_err();
        assert_eq!(refusal.code, crate::exitmap::sysexits::EX_CONFIG);
        assert!(refusal.message.starts_with("f:3: DoctorJobs \"many\": a number of sections"), "{}", refusal.message);
    }

    /// The line names each section that `--quick` left out, and is ????.
    #[test]
    fn the_line_of_quick_names_what_it_left_out() {
        let mut out = Vec::new();
        let mut report = Report::new(&mut out);
        left_out_line(&mut report);
        let _ = report.finish();
        let text = String::from_utf8(out).unwrap();
        let line = "\nleft out\n  ????  sections       not checked with --quick: the quick tunnel's edge";
        assert!(text.contains(line), "{text}");
        let tail = ", DERP, the public carriers, the pairs and the net held; a run without --quick checks them";
        assert!(text.contains(tail), "{text}");
        assert!(text.contains("0 ok, 0 FAIL, 1 ????"), "{text}");
    }
}
