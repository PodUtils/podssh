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

/// The target leg is the difference of the upgrades alone: a first probe's
/// cold DNS and TLS do not make it 0 (a live run of 2026-12-09).
#[test]
fn the_target_leg_is_what_the_target_adds_to_its_first_byte() {
    assert_eq!(median(&[]), None);
    assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
    assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.0));
    // Each round's pair: the open with no target, the first byte beside it.
    // The path drifts between rounds (300, then 700, then 320); the
    // difference of each pair does not.
    let pairs = [(300.0, 520.0), (700.0, 930.0), (320.0, 530.0)];
    let t = two(&[300.0, 700.0, 320.0], &pairs).unwrap();
    assert_eq!(t, Two { client: 320.0, target: 220.0 });
    // A first byte before the open beside it: no target leg below 0.
    assert_eq!(two(&[100.0], &[(100.0, 90.0)]), Some(Two { client: 100.0, target: 0.0 }));
    // No pair (a target that does not speak first): no legs.
    assert_eq!(two(&[100.0], &[]), None);
    assert_eq!(two(&[], &[(100.0, 200.0)]), None);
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
