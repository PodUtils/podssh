use super::*;

fn host(name: &str, p50: Option<f64>, opened: u32) -> Figures {
    Figures { host: name.into(), tries: 3, opened, open_p50_ms: p50, open_p95_ms: p50, ping_p50_ms: None, why: None }
}

fn names(hosts: &[Figures]) -> Vec<&str> {
    hosts.iter().map(|h| h.host.as_str()).collect()
}

/// One table for the order (T-1176): the whole session decides, and the
/// client leg breaks a tie of the totals alone.
#[test]
fn the_total_orders_and_the_client_leg_breaks_a_tie() {
    let near = |pairs: &[(&str, f64)]| {
        pairs.iter().map(|(h, v)| (h.to_string(), Two { client: *v, target: 0.0 })).collect::<Legs>()
    };
    let cases: [(&str, Vec<Figures>, Legs, [&str; 3]); 4] = [
        (
            "totals apart: the client leg does not move them",
            vec![host("a", Some(900.0), 3), host("b", Some(300.0), 3), host("c", Some(600.0), 3)],
            near(&[("a", 5.0), ("b", 200.0), ("c", 100.0)]),
            ["b", "c", "a"],
        ),
        (
            "a tie of the totals: the nearer host first",
            vec![host("a", Some(500.0), 3), host("b", Some(501.0), 3), host("c", Some(900.0), 3)],
            near(&[("a", 200.0), ("b", 7.0), ("c", 1.0)]),
            ["b", "a", "c"],
        ),
        (
            "a tie with no client figure: the measured one first",
            vec![host("a", Some(500.0), 3), host("b", Some(500.0), 3), host("c", Some(900.0), 3)],
            near(&[("b", 50.0)]),
            ["b", "a", "c"],
        ),
        (
            "a host that failed stays last, whatever its client leg",
            vec![host("a", None, 0), host("b", Some(500.0), 3), host("c", Some(700.0), 3)],
            near(&[("a", 1.0), ("b", 90.0), ("c", 80.0)]),
            ["b", "c", "a"],
        ),
    ];
    for (what, hosts, client, want) in cases {
        assert_eq!(names(&order(hosts, &client)), want, "{what}");
    }
}

/// A chain of ties does not carry a slow host above a fast one (T-1216):
/// each run is measured from its fastest host. 224 and 287 are 63 ms and 28 %
/// apart, so 287 never goes before 224, whatever its client leg; 240 is in
/// the run of 224 and goes by its client leg.
#[test]
fn a_chain_of_ties_moves_no_host_past_one_much_faster() {
    let hosts = vec![
        host("slow", Some(287.0), 3),
        host("middle", Some(260.0), 3),
        host("near", Some(240.0), 3),
        host("fast", Some(224.0), 3),
    ];
    let client: Legs = [("slow", 1.0), ("middle", 2.0), ("near", 3.0), ("fast", 50.0)]
        .iter()
        .map(|(h, v)| (h.to_string(), Two { client: *v, target: 0.0 }))
        .collect();
    let got = order(hosts, &client);
    assert_eq!(names(&got), ["middle", "near", "fast", "slow"]);
    // No host before another whose median is lower by more than the tie.
    for (i, a) in got.iter().enumerate() {
        for b in &got[i + 1..] {
            let (pa, pb) = (a.open_p50_ms.unwrap(), b.open_p50_ms.unwrap());
            assert!(pa <= pb || tied(b, a), "{} ({pa}) before {} ({pb})", a.host, b.host);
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
    let round = Round::of(200.0, 600.0, 900.0, 150.0);
    assert_eq!(round, Round { pre: 200.0, first: 600.0, up: 150.0 });
    let t = two(&[round]).unwrap();
    assert!(t.client <= 350.0, "{t:?}");
    assert_eq!(t, Two { client: 350.0, target: 250.0 });
}

/// The target leg is the difference of the upgrades alone: a first probe's
/// cold DNS and TLS do not make it 0 (a live run of 2026-12-09).
#[test]
fn the_target_leg_is_what_the_target_adds_to_its_first_byte() {
    assert_eq!(median(&[]), None);
    assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
    assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.0));
    // Each round: connect and TLS, the first byte, the upgrade with no
    // target. The path drifts between rounds (100, then 500, then 120);
    // what follows each session's TLS does not.
    let r = |pre, first, up| Round { pre, first, up };
    let rounds = [r(100.0, 350.0, 30.0), r(500.0, 760.0, 40.0), r(120.0, 370.0, 30.0)];
    assert_eq!(two(&rounds), Some(Two { client: 150.0, target: 220.0 }));
    // A first byte before the upgrade with no target: no target leg below 0.
    assert_eq!(two(&[r(100.0, 120.0, 30.0)]), Some(Two { client: 130.0, target: 0.0 }));
    // No round (a target that does not speak first): no legs.
    assert_eq!(two(&[]), None);
    let legs: Legs = [("a".to_string(), Two { client: 90.0, target: 210.0 })].into();
    assert_eq!(words(&host("a", Some(300.0), 3), &legs), ", client leg 90 ms, target leg 210 ms");
    assert_eq!(words(&host("b", Some(300.0), 3), &legs), "");
}

#[test]
fn the_json_has_both_legs_of_each_host() {
    let mut doc = serde_json::json!({ "hosts": [
        { "host": "a", "open_p50_ms": 300.0 },
        { "host": "b", "open_p50_ms": null },
    ] });
    let legs: Legs = [("a".to_string(), Two { client: 90.0, target: 210.0 })].into();
    add_to_json(&mut doc, &legs);
    assert_eq!(doc["hosts"][0]["client_leg_ms"], 90.0);
    assert_eq!(doc["hosts"][0]["target_leg_ms"], 210.0);
    assert!(doc["hosts"][1]["client_leg_ms"].is_null() && doc["hosts"][1]["target_leg_ms"].is_null());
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
