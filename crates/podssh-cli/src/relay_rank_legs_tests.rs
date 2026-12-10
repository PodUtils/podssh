use podssh_relay::rank;

use super::*;

/// A host whose time to open is `p50` (its p95 too), with the legs `legs`.
fn host(name: &str, p50: Option<f64>, opened: u32, legs: Option<(f64, f64)>) -> Figures {
    Figures {
        host: name.into(),
        tries: 3,
        opened,
        open_p50_ms: p50,
        open_p95_ms: p50,
        client_leg_ms: legs.map(|l| l.0),
        target_leg_ms: legs.map(|l| l.1),
        ..Figures::default()
    }
}

fn names(hosts: &[Figures]) -> Vec<&str> {
    hosts.iter().map(|h| h.host.as_str()).collect()
}

/// One table for the order of a rank, pod-relay's `rank::order` as `relay
/// rank` gives it (T-1176, T-3695): the two legs together where each host
/// that opened has them, else the time to open; a tie keeps the order that
/// the hosts were listed in; a host that failed goes last. podssh's own tie
/// by the client leg went with the take of podcrates v0.93.0: the legs order
/// the hosts themselves.
#[test]
fn the_legs_order_where_each_host_has_them_and_a_tie_keeps_the_list() {
    let cases: [(&str, Vec<Figures>, [&str; 3]); 5] = [
        (
            "the target leg counts: the slower open is the nearer session",
            vec![
                host("a", Some(300.0), 3, Some((100.0, 400.0))),
                host("b", Some(500.0), 3, Some((100.0, 50.0))),
                host("c", Some(400.0), 3, Some((150.0, 200.0))),
            ],
            ["b", "c", "a"],
        ),
        (
            "a host with no legs: the time to open orders each host",
            vec![
                host("a", Some(900.0), 3, Some((5.0, 5.0))),
                host("b", Some(300.0), 3, None),
                host("c", Some(600.0), 3, Some((1.0, 1.0))),
            ],
            ["b", "c", "a"],
        ),
        (
            "a tie of the legs, and of the p95 of the time to open, keeps the list's order",
            vec![
                host("a", Some(500.0), 3, Some((200.0, 300.0))),
                host("b", Some(510.0), 3, Some((7.0, 494.0))),
                host("c", Some(900.0), 3, Some((400.0, 500.0))),
            ],
            ["a", "b", "c"],
        ),
        (
            "a tie of the time to open keeps the list's order",
            vec![host("a", Some(500.0), 3, None), host("b", Some(501.0), 3, None), host("c", Some(900.0), 3, None)],
            ["a", "b", "c"],
        ),
        (
            "a host that failed stays last, whatever its figures",
            vec![
                host("a", None, 0, Some((1.0, 1.0))),
                host("b", Some(500.0), 3, Some((90.0, 10.0))),
                host("c", Some(700.0), 3, Some((80.0, 300.0))),
            ],
            ["b", "c", "a"],
        ),
    ];
    for (what, hosts, want) in cases {
        assert_eq!(names(&rank::order(hosts)), want, "{what}");
    }
}

/// A chain of ties does not carry a slow host above a fast one (T-1216,
/// PodUtils/podssh#419): each run is measured from its fastest host. 224 and
/// 287 are 63 ms and 28 % apart, so 287 never goes before 224; 240 and 260
/// are in the run of 224 and keep the list's order.
#[test]
fn a_chain_of_ties_moves_no_host_past_one_much_faster() {
    let hosts = vec![
        host("slow", Some(287.0), 3, None),
        host("middle", Some(260.0), 3, None),
        host("near", Some(240.0), 3, None),
        host("fast", Some(224.0), 3, None),
    ];
    let got = rank::order(hosts);
    assert_eq!(names(&got), ["middle", "near", "fast", "slow"]);
    // No host before another whose median is lower by more than the tie.
    let tied = |a: f64, b: f64| (a - b).abs() < rank::TIE_MS.max(rank::TIE_SHARE * a.max(b));
    for (i, a) in got.iter().enumerate() {
        for b in &got[i + 1..] {
            let (pa, pb) = (a.open_p50_ms.unwrap(), b.open_p50_ms.unwrap());
            assert!(pa <= pb || tied(pa, pb), "{} ({pa}) before {} ({pb})", a.host, b.host);
        }
    }
}

/// The relay's own answer is the faster of a round's two upgrades (T-1215):
/// where the upgrade with no dial is the slower, the client leg stays within
/// the time to open, and the target leg keeps the dial.
#[test]
fn the_relay_s_answer_is_the_faster_upgrade() {
    // Connect and TLS 200, the first byte at 600; the lazy upgrade 900, the
    // full one 150: the open is 350.
    let round = round_of(200.0, 600.0, 900.0, 150.0);
    assert_eq!(round, Round { pre_ms: 200.0, first_ms: 600.0, up_ms: 150.0 });
    let (client, target) = rank::legs(&[round]).unwrap();
    assert!(client <= 350.0, "{client}");
    assert_eq!((client, target), (350.0, 250.0));
}

/// The target leg is what the target adds to its first byte after each
/// session's TLS: a first probe's cold DNS and TLS do not make it 0 (a live
/// run of 2026-12-09).
#[test]
fn the_target_leg_is_what_the_target_adds_to_its_first_byte() {
    // Each round: connect and TLS, the first byte, the upgrade with no
    // target. The path drifts between rounds (100, then 500, then 120);
    // what follows each session's TLS does not.
    let r = |pre, first, up| round_of(pre, first, up, f64::INFINITY);
    let rounds = [r(100.0, 350.0, 30.0), r(500.0, 760.0, 40.0), r(120.0, 370.0, 30.0)];
    assert_eq!(rank::legs(&rounds), Some((150.0, 220.0)));
    // A first byte before the upgrade with no target: no target leg below 0.
    assert_eq!(rank::legs(&[r(100.0, 120.0, 30.0)]), Some((130.0, 0.0)));
    // No round (a target that does not speak first): no legs.
    assert_eq!(rank::legs(&[]), None);
    let measured = host("a", Some(300.0), 3, Some((90.0, 210.0)));
    assert_eq!(words(&measured), ", client leg 90 ms, target leg 210 ms");
    assert_eq!(words(&host("b", Some(300.0), 3, None)), "");
}

#[test]
fn the_json_has_both_legs_of_each_host() {
    let mut doc = serde_json::json!({ "hosts": [
        { "host": "a", "open_p50_ms": 300.0, "client_leg_ms": 90.0, "target_leg_ms": 210.0 },
        { "host": "b", "open_p50_ms": null },
    ] });
    null_legs(&mut doc);
    assert_eq!(doc["hosts"][0]["client_leg_ms"], 90.0);
    assert_eq!(doc["hosts"][0]["target_leg_ms"], 210.0);
    let b = doc["hosts"][1].as_object().unwrap();
    assert!(b["client_leg_ms"].is_null() && b["target_leg_ms"].is_null(), "{doc}");
}

/// A session to another target than the rank's is told; the same target,
/// in another case of its letters, or a rank with no target, is not.
#[test]
fn a_session_to_another_target_is_told_whose_order_it_is() {
    let said = note_for("test.rebex.net:22", "github.com:22").expect("another target");
    assert!(said.contains("made for github.com:22, not for test.rebex.net:22"), "{said}");
    assert!(said.ends_with("podssh relay rank --target test.rebex.net:22 makes one for it"), "{said}");
    assert_eq!(note_for("GitHub.com:22", "github.com:22"), None);
    assert_eq!(note_for("github.com:22", ""), None);
}

/// The figure named in a rank is the one that ordered it: the legs where
/// each host that opened has both, else the median time to open (T-1281).
#[test]
fn the_basis_names_the_legs_only_where_each_opened_host_has_them() {
    let entry = |hosts: Vec<Figures>| rank::Entry { hosts, ..rank::Entry::default() };
    let with = host("a:443", Some(10.0), 3, Some((5.0, 5.0)));
    let none = host("b:443", Some(20.0), 3, None);
    let failed = host("c:443", None, 0, None);
    assert_eq!(basis_word(&entry(vec![with.clone(), failed.clone()])), "client and target legs");
    assert_eq!(basis_word(&entry(vec![none.clone(), failed.clone()])), "median time to open");
    assert_eq!(basis_word(&entry(vec![with, none])), "median time to open");
    assert_eq!(basis_word(&entry(vec![failed])), "median time to open");
}
