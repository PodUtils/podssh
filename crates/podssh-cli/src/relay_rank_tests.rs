use super::*;

use crate::ping::relay::Leg;

#[test]
fn a_probe_is_the_dial_tls_and_upgrade_with_the_token_left_out() {
    let leg = Leg {
        token: Some(("minted", Duration::from_millis(900))),
        connect: Some(("DNS and TCP".into(), Duration::from_millis(40))),
        tls: Some(Duration::from_millis(60)),
        upgrade: Some(Duration::from_millis(200)),
        pings: vec![Duration::from_millis(30), Duration::from_millis(10), Duration::from_millis(20)],
        ..Leg::default()
    };
    let p = probe_of(&leg);
    assert!(p.opened(), "{p:?}");
    assert_eq!(p.open_ms.map(|v| v.round()), Some(300.0));
    assert_eq!(p.ping_ms.map(|v| v.round()), Some(20.0));
    // Its pings broke after the upgrade: it opened, with no ping's figure.
    let broke = Leg { pings: vec![], failed: Some("a ping could not be sent".into()), ..leg.clone() };
    let p = probe_of(&broke);
    assert!(p.opened() && p.ping_ms.is_none(), "{p:?}");
    let failed = Leg { failed: Some("refused".into()), connect: leg.connect.clone(), ..Leg::default() };
    let p = probe_of(&failed);
    assert!(!p.opened());
    assert_eq!(p.why.as_deref(), Some("refused"));
    assert_eq!(probe_of(&Leg::default()).why.as_deref(), Some("no session"));
}

#[test]
fn each_round_is_a_permutation() {
    for n in [0, 1, 2, 7, 37] {
        let mut order = shuffled(n);
        order.sort_unstable();
        assert_eq!(order, (0..n).collect::<Vec<_>>());
    }
}

#[test]
fn the_numbers_are_bounded() {
    assert_eq!(number(None, "--rounds", 3, 20).ok(), Some(3));
    assert_eq!(number(Some("20"), "--rounds", 3, 20).ok(), Some(20));
    for bad in ["0", "21", "x", "-1", ""] {
        let refusal = number(Some(bad), "--rounds", 3, 20).unwrap_err();
        assert_eq!(refusal.code, crate::exit_codes::EXIT_USAGE, "{bad}");
        assert!(refusal.message.contains("a number from 1 to 20"), "{}", refusal.message);
    }
}

#[test]
fn the_lines_of_a_rank_name_each_host_best_first() {
    let made = Entry {
        made_ms: 1,
        hosts: vec![
            Figures {
                host: "a:443".into(),
                tries: 3,
                opened: 3,
                open_p50_ms: Some(200.4),
                open_p95_ms: Some(250.0),
                ping_p50_ms: Some(30.0),
                client_leg_ms: Some(90.0),
                target_leg_ms: Some(110.4),
                why: None,
            },
            Figures { host: "b:443".into(), tries: 3, opened: 0, why: Some("no answer".into()), ..Figures::default() },
        ],
        ..Entry::default()
    };
    assert_eq!(
        rank_lines(&made),
        [
            " 1 a:443: opened 3 of 3, open p50 200 ms, p95 250 ms, client leg 90 ms, target leg 110 ms, ping p50 30 ms",
            " 2 b:443: opened 0 of 3, open p50 - ms, p95 - ms, ping p50 - ms; no answer",
        ]
    );
    let doc = rank_json(&made, "github.com:22", "direct", 61_001);
    assert_eq!(doc["age_s"], 61);
    assert_eq!((doc["target"].as_str(), doc["egress"].as_str()), (Some("github.com:22"), Some("direct")));
    assert_eq!(doc["hosts"][0]["open_p50_ms"], 200.4);
    // Both legs of each host, null where they were not measured, as before
    // the cache kept them.
    let first = &doc["hosts"][0];
    assert_eq!((first["client_leg_ms"].as_f64(), first["target_leg_ms"].as_f64()), (Some(90.0), Some(110.4)));
    assert!(doc["hosts"][1]["client_leg_ms"].is_null() && doc["hosts"][1]["target_leg_ms"].is_null(), "{doc}");
    assert!(doc["hosts"][1].as_object().is_some_and(|h| h.contains_key("target_leg_ms")), "{doc}");
    assert_eq!(doc["basis"], "client and target legs");
    assert_eq!(ago(Duration::from_secs(61)), "61 s ago");
    assert_eq!(ago(Duration::from_secs(600)), "10 min ago");
    assert_eq!(ago(Duration::from_secs(7200)), "2 h ago");
}

/// An entry with no hosts or no time holds no rank: `--cached` and
/// `--forget` say that none is kept, never "a rank of 0 hosts" (T-1017). A
/// file of the rank of each target keeps the entries that hold one.
#[test]
fn a_file_with_no_hosts_or_no_time_holds_no_rank() {
    let full = Entry { made_ms: 1, hosts: vec![Figures::default()], ..Default::default() };
    let file = |entries: Vec<(&str, Entry)>| Rank {
        by_target: entries.into_iter().map(|(t, e)| (t.to_string(), e)).collect(),
        ..Default::default()
    };
    assert!(kept(Some(file(vec![("a:22", full.clone())]))).is_some());
    assert!(kept(Some(file(vec![("a:22", Entry { hosts: Vec::new(), ..full.clone() })]))).is_none(), "no hosts");
    assert!(kept(Some(file(vec![("a:22", Entry { made_ms: 0, ..full.clone() })]))).is_none(), "no time");
    let one = kept(Some(file(vec![("a:22", full.clone()), ("b:22", Entry { made_ms: 0, ..full })]))).unwrap();
    assert_eq!(one.by_target.keys().collect::<Vec<_>>(), ["a:22"], "the entry with no time goes");
    assert!(kept(Some(Default::default())).is_none(), "a file of another form");
    assert!(kept(None).is_none());
}

/// A rank of a target joins the ranks of the others of its egress; one of
/// another egress, or of an older form, starts the file again, and the
/// samples of the races and the time of the last background rank stay.
#[test]
fn a_rank_joins_those_of_the_other_targets_of_its_egress() {
    let entry = |made_ms: i64| Entry { made_ms, hosts: vec![Figures::default()], ..Entry::default() };
    let now = 10_000;
    let mut old = Rank { schema: rank::SCHEMA, egress: "direct".into(), background_ms: 7, ..Rank::default() };
    old.put("a:22", entry(now - 1), now);
    old.samples.insert("h".into(), Vec::new());
    let made = with_entry(Some(old.clone()), "direct", "b:22", entry(now), now);
    assert_eq!(made.by_target.keys().collect::<Vec<_>>(), ["a:22", "b:22"]);
    let elsewhere = with_entry(Some(old.clone()), "0123456789abcdef", "b:22", entry(now), now);
    assert_eq!(elsewhere.by_target.keys().collect::<Vec<_>>(), ["b:22"]);
    assert_eq!((elsewhere.egress.as_str(), elsewhere.schema), ("0123456789abcdef", rank::SCHEMA));
    assert_eq!((elsewhere.background_ms, elsewhere.samples.len()), (7, 1));
    let older = with_entry(Some(Rank { schema: 1, ..old }), "direct", "b:22", entry(now), now);
    assert_eq!(older.by_target.len(), 1, "a file of an older form keeps no entry");
    // The order of a session to another target is the newest rank's, named.
    let (which, ranked, _) = ordering(&made, "c:22", "direct", now).expect("a rank holds");
    assert_eq!((which, ranked.as_str()), (Order::Other, "b:22"));
    assert_eq!(ordering(&made, "a:22", "direct", now).map(|(w, t, _)| (w, t)), Some((Order::Own, "a:22".into())));
    assert!(ordering(&made, "a:22", "elsewhere", now).is_none(), "another egress");
}
