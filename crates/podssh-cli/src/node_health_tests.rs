//! The tests of `node_health`: what each road's words say of its state, and
//! the file as `status` reads it back.

use super::*;

/// The lines of the pair's road (pod-relay's `NodeConfig::say`): `online`
/// at each socket, any other line a try that gave none or an end.
#[test]
fn the_pair_s_lines_say_its_state() {
    let cases = [
        ("online: the relay takes this pair's sessions", State::Online),
        ("online again: the relay takes this pair's sessions", State::Online),
        ("connection refused; connecting again in 1.5 s", State::Connecting),
        ("the relay still holds the node's old socket (409); connecting again, for 30 s more", State::Connecting),
        ("the socket ended; connecting again at once", State::Connecting),
    ];
    for (line, state) in cases {
        assert_eq!(state_of_pair_line(line), state, "{line}");
    }
}

/// The DERP road's events by their kinds; a retry's wait and a move change
/// no state, as the online or the end that follows them does.
#[test]
fn the_derp_road_s_events_say_its_state_by_kind() {
    assert_eq!(state_of_derp(far::ONLINE), Some(State::Online));
    assert_eq!(state_of_derp(far::ENDED), Some(State::Connecting));
    assert_eq!(state_of_derp(far::UNREACHABLE), Some(State::Connecting));
    assert_eq!(state_of_derp(far::RETRY), None);
    assert_eq!(state_of_derp(far::MOVED), None);
    assert_eq!(state_of_derp("derp.health"), None);
}

/// The file's body reads back as `status` shows it; a file of a node that
/// wrote nothing for three beats is stale; a text that is not one says
/// nothing.
#[test]
fn the_file_reads_back_with_each_road_and_whether_it_is_stale() {
    let mut roads = BTreeMap::new();
    roads.insert(PAIR, Road { state: State::Connecting, since_ms: 7, why: Some("refused; again in 1 s".into()) });
    roads.insert(DERP, Road { state: State::Online, since_ms: 9, why: None });
    let kept = Kept { label: "lab".into(), roads, changes: 2, done: false };
    let text = body(&kept, 1_000).to_string();
    let fresh = of_text(&text, 1_000 + STALE_MS).expect("it reads");
    assert_eq!(fresh["label"], "lab");
    assert_eq!(fresh["stale"], false);
    let each = fresh["roads"].as_array().expect("the roads");
    let derp = each.iter().find(|r| r["road"] == DERP).expect("the DERP road");
    assert_eq!((derp["state"].as_str(), derp["why"].is_null()), (Some("online"), true));
    let pair = each.iter().find(|r| r["road"] == PAIR).expect("the pair's road");
    assert_eq!((pair["state"].as_str(), pair["why"].as_str()), (Some("connecting"), Some("refused; again in 1 s")));
    assert_eq!(of_text(&text, 1_001 + STALE_MS).expect("it reads")["stale"], true);
    assert!(of_text("not json", 0).is_none());
    assert!(of_text(r#"{"label":"lab","at_ms":1}"#, 0).is_none(), "no roads");
}

#[test]
fn each_label_has_its_file_and_a_bad_label_none() {
    assert_eq!(file("lab").as_deref(), Some("roads-lab.json"));
    assert!(file("../x").is_none());
}
