//! The tests of `--routes auto` (T-1095): the kernel's tables, the
//! resolvers and the words of the flag read from fixture texts, each network
//! that is left out with its reason, and the exclusion's cut.

use super::*;

fn net(word: &str) -> Net {
    Net::parse(word).unwrap_or_else(|| panic!("{word} is a range"))
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn shown(found: &[(Net, String)]) -> Vec<String> {
    found.iter().map(|(net, device)| format!("{net} {device}")).collect()
}

/// A table of `/proc/net/route` as a little-endian host prints it: the
/// default route by a gateway, a LAN, a container bridge, a tailnet's
/// range, a host route to the metadata service, a reject route, a route
/// that is down, and a mask whose ones are not first.
#[cfg(target_endian = "little")]
const ROUTE: &str = "\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
eth0\t00000000\t0100000A\t0003\t0\t0\t100\t00000000\t0\t0\t0
eth0\t0000000A\t00000000\t0001\t0\t0\t100\t0000FFFF\t0\t0\t0
docker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0
tailscale0\t00004064\t00000000\t0001\t0\t0\t0\t0000C0FF\t0\t0\t0
eth0\tFEA9FEA9\t00000000\t0005\t0\t0\t0\tFFFFFFFF\t0\t0\t0
eth1\t0001A8C0\t00000000\t0201\t0\t0\t0\t00FFFFFF\t0\t0\t0
eth2\t0002A8C0\t00000000\t0000\t0\t0\t0\t00FFFFFF\t0\t0\t0
eth3\t0003A8C0\t00000000\t0001\t0\t0\t0\t00FF00FF\t0\t0\t0
short line
";

/// A table of `/proc/net/ipv6_route`: the loopback, a ULA, a public
/// prefix, link-local, a default route by a router, Tailscale's range, a
/// cache entry, a local entry of the host's own address, and the kernel's
/// null route on `lo`.
const IPV6_ROUTE: &str = "\
00000000000000000000000000000001 80 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001       lo
fd001234000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001     eth0
2a001450400100000000000000000000 30 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001     eth0
fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001     eth0
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 00450003     eth0
fd7a115ca1e000000000000000000000 30 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 tailscale0
fd005678000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 01000001     eth0
fd001234000000000000000000000005 80 00000000000000000000000000000000 00 00000000000000000000000000000000 00000000 00000002 00000000 80200001     eth0
00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200       lo
";

/// Each table gives its connected networks alone, with each device: no
/// route by a gateway, no reject, cache or local entry, nothing of `lo`,
/// and no mask that is no prefix. What is a route of the net is
/// `left_out`'s, below.
#[test]
fn the_kernel_s_tables_give_the_connected_networks() {
    #[cfg(target_endian = "little")]
    assert_eq!(
        shown(&kernel_v4(ROUTE)),
        ["10.0.0.0/16 eth0", "172.17.0.0/16 docker0", "100.64.0.0/10 tailscale0", "169.254.169.254/32 eth0"]
    );
    assert_eq!(
        shown(&kernel_v6(IPV6_ROUTE)),
        ["fd00:1234::/64 eth0", "2a00:1450:4001::/48 eth0", "fe80::/64 eth0", "fd7a:115c:a1e0::/48 tailscale0"]
    );
    for empty in ["", "Iface\tDestination\n", "not a table at all\n\u{0}"] {
        assert!(kernel_v4(empty).is_empty() && kernel_v6(empty).is_empty(), "{empty:?}");
    }
}

/// Each `nameserver` line's address, its zone dropped; a comment, another
/// keyword, a word that is no address and a line with no word are passed over.
#[test]
fn the_resolvers_are_the_nameserver_lines() {
    let text = "# nameserver 10.9.9.9\n; a comment\nnameserver 10.0.0.2\nnameserver fe80::1%eth0\n\
                nameserver 127.0.0.53\nnameserver not-an-address\nsearch example.internal\noptions edns0\n  \
                nameserver 192.168.1.1  \nnameserver\nnameservers 10.1.1.1\n";
    assert_eq!(resolvers(text), [ip("10.0.0.2"), ip("fe80::1"), ip("127.0.0.53"), ip("192.168.1.1")]);
    assert!(resolvers("").is_empty());
}

/// Each network that is no route of the net, with its reason; a private one
/// is a route.
#[test]
fn each_network_left_out_has_its_reason() {
    let own = [ip("::ffff:10.0.0.5"), ip("fd00:1234::5")];
    let table: &[(&str, Option<&str>)] = &[
        ("0.0.0.0/0", Some("the default route")),
        ("::/0", Some("the default route")),
        ("10.0.0.5/32", Some("this host's own address")),
        ("fd00:1234::5/128", Some("this host's own address")),
        ("10.0.0.1/32", Some("one host, not a network")),
        ("127.0.0.0/8", Some("loopback")),
        ("169.254.0.0/16", Some("link-local")),
        ("fe80::/64", Some("link-local")),
        ("100.64.0.0/10", Some("100.64.0.0/10")),
        ("100.100.0.0/16", Some("100.64.0.0/10")),
        ("fd7a:115c:a1e0::/48", Some("Tailscale's IPv6 range")),
        ("224.0.0.0/4", Some("multicast")),
        ("ff02::/16", Some("multicast")),
        ("8.8.8.0/24", Some("a public network")),
        ("2a00:1450:4001::/48", Some("a public network")),
        ("10.0.0.0/16", None),
        ("172.17.0.0/16", None),
        ("192.168.1.0/24", None),
        ("fd00:1234::/64", None),
    ];
    for (word, want) in table {
        let got = left_out(&net(word), &own);
        match want {
            Some(want) => assert!(got.is_some_and(|why| why.contains(want)), "{word}: {got:?}, not {want}"),
            None => assert_eq!(got, None, "{word}"),
        }
    }
}

/// A network less a range: itself when they do not meet, nothing when the
/// range holds it, else the networks beside the range, which with it cover
/// the network once.
#[test]
fn a_network_is_cut_around_a_range() {
    let words = |nets: Vec<Net>| nets.iter().map(Net::to_string).collect::<Vec<_>>();
    assert_eq!(
        words(net("10.0.0.0/16").without(&net("10.0.5.0/24"))),
        [
            "10.0.128.0/17",
            "10.0.64.0/18",
            "10.0.32.0/19",
            "10.0.16.0/20",
            "10.0.8.0/21",
            "10.0.0.0/22",
            "10.0.6.0/23",
            "10.0.4.0/24"
        ]
    );
    assert_eq!(words(net("fd00::/8").without(&net("fd00::/9"))), ["fd80::/9"]);
    let table: &[(&str, &str)] = &[
        ("10.0.0.0/16", "10.0.5.0/24"),
        ("10.0.0.0/16", "192.168.0.0/16"),
        ("10.0.5.0/24", "10.0.0.0/8"),
        ("10.0.0.0/16", "10.0.0.0/16"),
        ("10.0.0.0/8", "fd00::/8"),
        ("10.0.0.0/8", "10.200.3.4"),
        ("fd00::/8", "fd00:1234::/64"),
        ("0.0.0.0/0", "10.0.0.0/8"),
    ];
    for (whole, cut) in table {
        let (whole, cut) = (net(whole), net(cut));
        let pieces = whole.without(&cut);
        assert!(pieces.iter().all(|piece| whole.holds(piece) && !piece.overlaps(&cut)), "{whole} less {cut}");
        // The pieces and the range cover the network once: their sizes add
        // up. No network of the table is IPv6's ::/0, whose size is 2^128.
        let size = |n: &Net| 1u128 << (width(n.addr) - n.bits);
        let inside = if whole.overlaps(&cut) { size(&cut).min(size(&whole)) } else { 0 };
        assert_eq!(pieces.iter().map(size).sum::<u128>() + inside, size(&whole), "{whole} less {cut}");
    }
}

/// The plan of what was found: each left out with its reason, each cut
/// around `--routes-exclude` or left out whole by it, and a network held by
/// a wider one (a VPC's subnet), or found twice, said once.
#[test]
fn the_plan_keeps_each_route_once_and_says_why_of_the_others() {
    let found = |word: &str, from: &str| Found { net: net(word), from: from.into() };
    let all = vec![
        found("10.0.0.0/16", "the kernel's routes, on eth0"),
        found("10.0.1.0/24", "the kernel's routes, on eth1"),
        found("100.64.0.0/10", "the kernel's routes, on tailscale0"),
        found("172.17.0.0/16", "the kernel's routes, on docker0"),
        found("192.168.0.0/23", "the kernel's routes, on eth2"),
        found("8.8.8.0/24", "the kernel's routes, on eth3"),
        found("10.0.0.0/8", "AWS's metadata service, the VPC"),
        found("10.0.0.0/8", "AWS's metadata service, the VPC again"),
    ];
    let plan = plan(all, &[net("172.16.0.0/12"), net("192.168.1.0/24")], &[]);
    let kept: Vec<String> = plan.kept.iter().map(|one| format!("{} {}", one.net, one.from)).collect();
    assert_eq!(
        kept,
        [
            "192.168.0.0/24 the kernel's routes, on eth2, cut around --routes-exclude 192.168.1.0/24 from \
             192.168.0.0/23",
            "10.0.0.0/8 AWS's metadata service, the VPC",
        ]
    );
    let why = |word: &str| {
        let left = plan.left.iter().find(|(one, _)| one.net == net(word));
        left.map(|(_, why)| why.clone()).unwrap_or_else(|| panic!("{word} is left out"))
    };
    assert!(why("100.64.0.0/10").contains("shared space"));
    assert_eq!(why("172.17.0.0/16"), "--routes-exclude 172.16.0.0/12");
    assert!(why("8.8.8.0/24").starts_with("a public network"));
    assert_eq!(why("10.0.0.0/16"), "inside 10.0.0.0/8, from AWS's metadata service, the VPC");
    assert_eq!(why("10.0.1.0/24"), "inside 10.0.0.0/8, from AWS's metadata service, the VPC");
    assert_eq!(plan.left.len(), 6, "{:?}", plan.left);
}

/// The words of `--routes`: `auto`, `cloud` and the ranges, each trimmed.
#[test]
fn the_words_of_routes_auto() {
    let table: &[(&str, bool, bool, &[&str])] = &[
        ("auto", true, false, &[]),
        ("auto,cloud", true, true, &[]),
        (" auto , 10.9.0.0/16,cloud", true, true, &["10.9.0.0/16"]),
        ("10.0.0.0/8,fd00::/8", false, false, &["10.0.0.0/8", "fd00::/8"]),
        ("cloud", false, true, &[]),
    ];
    for (text, auto, cloud, given) in table {
        let asked = read_asked(text);
        assert_eq!((asked.auto, asked.cloud), (*auto, *cloud), "{text}");
        assert_eq!(asked.given, *given, "{text}");
    }
}

/// The refusals of the flags (64), before any file is read; a node with no
/// word to find, or with neither --exit nor --relay, is left as it is.
#[test]
fn routes_auto_refuses_its_wrong_words_and_leaves_the_others() {
    let exit = NodeArgs { exit: true, ..NodeArgs::default() };
    let with = |routes: Option<&str>, exclude: Option<&str>, base: &NodeArgs| NodeArgs {
        routes: routes.map(String::from),
        routes_exclude: exclude.map(String::from),
        ..base.clone()
    };
    let usage = Refusal::usage("").code;
    let refused: &[(NodeArgs, &str)] = &[
        (with(Some("cloud"), None, &exit), "give --routes auto,cloud"),
        (with(None, Some("10.0.0.0/8"), &exit), "give --routes auto too"),
        (with(Some("10.0.0.0/8"), Some("10.1.0.0/16"), &exit), "give --routes auto too"),
        (with(Some("auto,nope"), None, &exit), "\"nope\" is not a range"),
        (with(Some("auto"), Some("10.0.0.5/8"), &exit), "sets bits past its prefix"),
        // T-1107: an empty word, an empty list and a public range, each
        // before anything is read.
        (with(Some("auto,"), None, &exit), "an empty word"),
        (with(Some("auto,,10.0.0.0/8"), None, &exit), "an empty word"),
        (with(Some("auto"), Some(""), &exit), "--routes-exclude names no range"),
        (with(Some("auto"), Some(" "), &exit), "--routes-exclude names no range"),
        (with(Some("auto"), Some("10.0.0.0/8,"), &exit), "\"\" is not a range"),
        (with(Some("auto,8.8.8.0/24"), None, &exit), "--routes 8.8.8.0/24: a public network"),
        (with(Some("auto,cloud,"), None, &exit), "an empty word"),
    ];
    for (args, want) in refused {
        let mut err = Vec::new();
        let mut kept = Vec::new();
        let refusal = expand_with(args, &mut err, &mut |later: Later| kept.push(later)).expect_err(want);
        assert!(refusal.message.contains(want) && refusal.code == usage, "{}", refusal.message);
        assert!(err.is_empty(), "nothing is said before the refusal");
        assert!(kept.is_empty(), "nothing is kept to find later");
    }
    let mut err = Vec::new();
    for args in
        [with(None, None, &exit), with(Some("10.0.0.0/8"), None, &exit), with(Some("auto"), None, &NodeArgs::default())]
    {
        let left = expand_with(&args, &mut err, &mut |_: Later| panic!("nothing to find"));
        assert_eq!(left.ok(), Some(None), "{args:?}");
    }
    assert!(err.is_empty());
}

/// An exit alone finds nothing as its words pass (T-1107): its routes are
/// the ranges given, and what it finds is kept for after its road's checks,
/// so that a refusal of a pair or a door comes before any scan or a
/// cloud's metadata service.
#[test]
fn an_exit_alone_finds_its_networks_after_its_road_s_checks() {
    let args = NodeArgs {
        exit: true,
        routes: Some("auto,cloud,10.250.0.0/16".into()),
        routes_exclude: Some("10.9.0.0/16".into()),
        ..NodeArgs::default()
    };
    let (mut err, mut kept) = (Vec::new(), Vec::new());
    let found = expand_with(&args, &mut err, &mut |later: Later| kept.push(later)).expect("no refusal").expect("args");
    assert_eq!(found.routes.as_deref(), Some("10.250.0.0/16"));
    assert!(err.is_empty(), "no line, as nothing was read: {}", String::from_utf8_lossy(&err));
    assert_eq!(kept.len(), 1);
    assert!(kept[0].cloud);
    assert_eq!(kept[0].words, ["10.250.0.0/16"]);
    // With no range given, the exit's routes are none until then.
    let bare = NodeArgs { routes: Some("auto".into()), routes_exclude: None, ..args };
    let found = expand_with(&bare, &mut err, &mut |_: Later| {}).expect("no refusal").expect("args");
    assert_eq!(found.routes, None);
    assert!(err.is_empty());
}

/// On this host's own files, whatever they hold: the ranges given stay
/// first, each line is one of `--routes auto`, and the list is one that
/// `--routes` reads.
#[test]
fn routes_auto_on_this_host_gives_a_list_that_routes_reads() {
    // The relay role reads its ranges at its start, so it finds them now.
    let args = NodeArgs { relay: true, routes: Some("auto,10.250.0.0/16".into()), ..NodeArgs::default() };
    let mut err = Vec::new();
    let found = expand_with(&args, &mut err, &mut |_: Later| panic!("found now")).expect("no refusal").expect("a list");
    let routes = found.routes.expect("the given range at least");
    assert!(routes.starts_with("10.250.0.0/16"), "{routes}");
    assert!(podssh_relay::serve::ranges::list(&routes).is_ok(), "{routes}");
    let text = String::from_utf8(err).unwrap();
    assert!(text.lines().all(|line| line.starts_with("podssh node: --routes auto: ")), "{text}");
    assert!(
        text.lines().last().is_some_and(|line| line.contains("routes ") || line.contains("found no network")),
        "{text}"
    );
}
