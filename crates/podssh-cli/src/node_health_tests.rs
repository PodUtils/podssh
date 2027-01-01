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
    let refused = Some("refused; again in 1 s".to_string());
    roads.insert(
        PAIR,
        Road {
            last_failure: None,
            state: State::Connecting,
            since_ms: 7,
            why: refused,
            via: None,
            conflict_since_ms: Some(5),
        },
    );
    roads.insert(
        DERP,
        Road {
            last_failure: Some("it closed".into()),
            state: State::Online,
            since_ms: 9,
            why: None,
            via: None,
            conflict_since_ms: None,
        },
    );
    let via = Some("the iroh relay relay.example; direct paths may take UDP".to_string());
    roads.insert(
        IROH,
        Road {
            last_failure: None,
            state: State::Online,
            since_ms: 11,
            why: None,
            via: via.clone(),
            conflict_since_ms: None,
        },
    );
    let kept = Kept { label: "lab".into(), roads, changes: 2, done: false, away: false };
    let text = body(&kept, 1_000).to_string();
    let fresh = of_text(&text, 1_000 + STALE_MS).expect("it reads");
    assert_eq!(fresh["label"], "lab");
    assert_eq!(fresh["stale"], false);
    let each = fresh["roads"].as_array().expect("the roads");
    let derp = each.iter().find(|r| r["road"] == DERP).expect("the DERP road");
    assert_eq!((derp["state"].as_str(), derp["why"].is_null()), (Some("online"), true));
    assert_eq!(derp["last_failure"], "it closed", "kept once the road is online");
    let pair = each.iter().find(|r| r["road"] == PAIR).expect("the pair's road");
    assert_eq!((pair["state"].as_str(), pair["why"].as_str()), (Some("connecting"), Some("refused; again in 1 s")));
    assert!(pair["via"].is_null(), "the pair's road has no path");
    assert_eq!(pair["reconnect"]["409_since_ms"], 5, "the first 409 of the pair's road");
    assert!(derp["reconnect"].is_null(), "no 409, no reconnect");
    let iroh = each.iter().find(|r| r["road"] == IROH).expect("the iroh road");
    assert_eq!((iroh["state"].as_str(), iroh["via"].as_str()), (Some("online"), via.as_deref()));
    assert_eq!(of_text(&text, 1_001 + STALE_MS).expect("it reads")["stale"], true);
    assert!(of_text("not json", 0).is_none());
    assert!(of_text(r#"{"label":"lab","at_ms":1}"#, 0).is_none(), "no roads");
}

/// The retries of an outage give their newest reason and keep its start; a
/// road that is back has no reason, and its last failure stays (T-1377).
#[test]
fn a_road_keeps_the_start_of_its_state_and_its_last_failure() {
    let told = |old: Option<&Road>, state, why, at| after(old, state, why, None, at);
    let dials = told(None, State::Connecting, Some("dialling the iroh relay a.example"), 1);
    assert_eq!(dials.last_failure, None);
    let first = told(Some(&dials), State::Connecting, Some("refused"), 2);
    let again = told(Some(&first), State::Connecting, Some("timed\nout"), 3);
    let seen = (again.since_ms, again.why.as_deref(), again.last_failure.as_deref());
    assert_eq!(seen, (1, Some("timed out"), Some("timed out")));
    let quiet = told(Some(&again), State::Connecting, None, 4);
    assert_eq!(quiet, again);
    let back = told(Some(&again), State::Online, None, 5);
    assert_eq!((back.since_ms, back.why, back.last_failure.as_deref()), (5, None, Some("timed out")));
}

#[test]
fn each_label_has_its_file_and_a_bad_label_none() {
    assert_eq!(file("lab").as_deref(), Some("roads-lab.json"));
    assert!(file("../x").is_none());
}

/// The tunnel's lines (`quick::keep`): a registration is its connection
/// up, a loss or an unregistration down, by the connection that the line
/// names (an index and its pair's are one); a losing race changes nothing.
/// GOAWAY leaves only the visitors already there.
#[test]
fn the_tunnel_s_lines_say_each_connection_s_state() {
    let cases = [
        ("registered at Cloudflare's ams01, over quic (its race took 0.4 s)", Some((0, true))),
        ("connection 1: registered at Cloudflare's fra02, over http2 (its race took 0.5 s)", Some((1, true))),
        ("connection 2: registered at Cloudflare's ams01, over quic (its race took 0.3 s)", Some((0, true))),
        ("the connection ended; connecting again in 2 s", Some((0, false))),
        ("connection 3: the edge refused the connection for now (busy); trying again in 4 s", Some((1, false))),
        ("no road to the edge; trying again in 8 s", Some((0, false))),
        ("connection 1: unregistered", Some((1, false))),
        ("connection 1: the edge refused the tunnel: gone; the node keeps one connection", Some((1, false))),
        ("quic gave way: it had not registered when http2 did", None),
        ("the edge sent GOAWAY: a new connection now; its visitors stay up to 90 s", Some((0, false))),
        ("connection x: registered at Cloudflare's ams01", None),
        ("connection lost: reset by the edge; connecting again in 1 s", Some((0, false))),
    ];
    for (line, said) in cases {
        assert_eq!(tunnel_line(line), said, "{line}");
    }
}

fn look(host: &str, connected: bool, error: Option<&str>) -> Look {
    Look { host: host.into(), connected, error: error.map(str::to_string) }
}

/// The iroh road by its looks at its home relays: online while one holds a
/// connection, which is its path, with or without UDP for direct paths;
/// else connecting, with the first failed dial as the why.
#[test]
fn the_iroh_road_s_looks_say_its_state_and_its_path() {
    let direct = Some("the iroh relay relay.example; direct paths may take UDP");
    let relayed = Some("the iroh relay relay.example; the relay carries each byte");
    let timed_out = Some("no connection to the iroh relay b.example: connect timed out");
    let dialling = Some("dialling the iroh relay c.example");
    let (up, failed) = (look("relay.example", true, None), look("b.example", false, Some("connect timed out")));
    let cases = [
        (vec![up.clone()], true, State::Online, None, direct),
        (vec![look("b.example", false, Some("x")), up], false, State::Online, None, relayed),
        (vec![look("c.example", false, None), failed], true, State::Connecting, timed_out, None),
        (vec![look("c.example", false, None)], true, State::Connecting, dialling, None),
        (vec![], true, State::Connecting, Some("no home relay"), None),
    ];
    for (looks, udp, state, why, via) in cases {
        let (said, said_why, said_via) = iroh_state(&looks, udp);
        assert_eq!((said, said_why.as_deref(), said_via.as_deref()), (state, why, via), "{udp} {}", looks.len());
    }
}
