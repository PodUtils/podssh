//! The tests of `layered`, apart for the length of that file.

use super::*;

const HOUR: i64 = 3_600_000;

#[test]
fn the_warning_comes_an_hour_before_the_expiry() {
    assert_eq!(expiry_wait(10 * HOUR, 0), Some(Duration::from_millis(9 * HOUR as u64)));
    assert_eq!(expiry_wait(HOUR + 1, 1), Some(Duration::ZERO));
}

#[test]
fn less_than_an_hour_left_is_said_at_once() {
    assert_eq!(expiry_wait(HOUR - 1, 0), Some(Duration::ZERO));
    assert_eq!(expiry_wait(5, 4), Some(Duration::ZERO));
}

#[test]
fn a_pair_that_expired_gets_no_warning() {
    assert_eq!(expiry_wait(100, 100), None);
    assert_eq!(expiry_wait(100, 200), None);
    assert_eq!(expiry_wait(i64::MIN, i64::MAX), None);
}

/// `--resume-deadline` (T-306): a whole number and a unit, from 1 minute
/// to the 72 h of a pair's life.
#[test]
fn a_resume_deadline_is_a_time_from_a_minute_to_72_h() {
    let secs = Duration::from_secs;
    assert_eq!(parse_deadline("90"), Ok(secs(90)));
    assert_eq!(parse_deadline("90s"), Ok(secs(90)));
    assert_eq!(parse_deadline("30m"), Ok(secs(1800)));
    assert_eq!(parse_deadline("8h"), Ok(secs(8 * 3600)));
    assert_eq!(parse_deadline("3d"), Ok(secs(72 * 3600)));
    for bad in ["", "h", "8 h", "+8h", "8x", "1.5h", "-1m", "99999999999999999999d"] {
        let why = parse_deadline(bad).unwrap_err();
        assert!(why.contains("a whole number, then s, m, h or d"), "{bad:?}: {why}");
    }
    for out in ["59", "0", "4d", "73h"] {
        let why = parse_deadline(out).unwrap_err();
        assert!(why.contains("from 1 minute to 72 h"), "{out:?}: {why}");
    }
}

/// A session that a signal cut, its `CLOSE` sent, is a clean end of a
/// session that the node took (T-586).
#[test]
fn a_session_cut_after_a_signal_is_a_clean_end() {
    let cut = Carried { why: None, leg: None, channel: None, cut: None, signalled: true };
    assert_eq!(crate::operator::judged("lab", &cut), None);
    let unended = Carried { why: None, leg: None, channel: None, cut: None, signalled: false };
    assert!(crate::operator::judged("lab", &unended).is_some(), "with no signal, the relay did not end it in time");
}

/// A halt of the pair's owner (T-647) is final for a new leg, as a refused
/// token is, so that the session ends with the owner's words; a planned
/// stop's `503` is not.
#[test]
fn a_halt_is_final_for_a_new_leg_and_a_restart_is_not() {
    let refused = |status, body: &str| ConnectError::Refused { status, body: body.into(), relay: false };
    assert!(is_final(&refused(503, "reverse: the pair's owner halted it: a new disk\n")));
    assert!(!is_final(&refused(503, "reverse: relay restarting\n")));
    assert!(!is_final(&refused(503, "reverse: node unavailable\n")));
    assert!(is_final(&refused(403, "reverse: forbidden\n")));
}

/// T-643: a relay that reads another dialect of the reverse road says so
/// with `426` to each leg alike, so a new leg ends the session with its
/// words, not after the resume deadline.
#[test]
fn a_dialect_that_the_relay_does_not_read_is_final_for_a_new_leg() {
    let why = "reverse: the operator speaks the reverse road's dialect 2, and the relay reads dialect 1 alone: \
               update the relay";
    assert!(is_final(&ConnectError::Refused { status: 426, body: why.into(), relay: false }));
}

/// T-905: a carrier's stream that ended for good is final for a new leg,
/// exits 69, and says its own words with no relay and no HTTP.
#[test]
fn a_carrier_stream_that_ended_is_final_with_no_relay_words() {
    let words = "the carrier dns:client.conf ended, and a stream that this end did not start has one life";
    let ended = ConnectError::Ended(words.into());
    assert!(is_final(&ended));
    let refusal = crate::carrier::refusal_of(&ended);
    assert_eq!(refusal.code, 69);
    assert_eq!(refusal.message, words);
    assert!(!refusal.message.contains("the relay") && !refusal.message.contains("HTTP 410"));
}

/// A route that the key may not use is the node's refusal of the key: 77,
/// as its allowlist's (T-825), never a fault of the channel (70).
#[test]
fn a_route_refused_is_the_node_s_refusal_of_the_key() {
    use podssh_relay::e2e::{self, Refusal as NodeRefusal};
    let route = e2e::Error::Refused(NodeRefusal::Other("this key may not use the route nope of the node".into()));
    let (fault, said) = crate::channel::judged(&route, None).expect("a refusal");
    assert_eq!(fault.code(), 77, "{said}");
    assert!(said.contains("may not use the route nope"), "{said}");
    let other = e2e::Error::Refused(NodeRefusal::Other("something else".into()));
    assert_eq!(crate::channel::judged(&other, None).expect("a refusal").0.code(), 70);
}

/// Each note of the session across links is one line at its level: a move
/// under a small cap says its amount in KiB, not "0 MiB", and a stall that
/// held 20 s is said at -v with pod-session's words.
#[test]
fn each_note_says_a_true_line_at_its_level() {
    let verbose = |line: Line| match line {
        Line::Verbose(text) => text,
        Line::Always(text) => panic!("not at -v: {text}"),
    };
    let moved = |bytes| verbose(line_of(Note::Moved { bytes, age: Duration::from_secs(2), resent: 9 }));
    assert!(moved(786_432).contains("after 768 KiB in 2 s"), "{}", moved(786_432));
    assert!(moved(48 << 20).contains("after 48 MiB in 2 s"), "{}", moved(48 << 20));
    let words = "the application took no byte for 20 s, while 5 bytes wait for it".to_string();
    assert_eq!(verbose(line_of(Note::Stall { words: words.clone() })), words);
}

/// The layer's records carry 8 KiB at most on each road where podssh runs
/// it, at both ends (T-1119): a record reaches the far end whole, so on a
/// link of 1 Mbit/s a key's echo behind one of 32 KiB waits 262 ms. A node
/// that a handover started serves each link with the settings of its own
/// binary (`node_serve::layer`: `ssh_settings` where serve keeps shells,
/// else `settings`), so a session handed over keeps the chunk.
#[test]
fn each_road_s_layer_writes_records_of_8_kib_and_a_handover_keeps_it() {
    let chunk = podssh_relay::session::SLOW_CHUNK;
    assert_eq!(podssh_relay::reverse::CHUNK, chunk, "the layer's record and the reverse road's frame are one size");
    let roads: [(&str, Settings); 7] = [
        ("the pair's road", settings()),
        ("podssh ssh", ssh_settings()),
        ("another road", settings().off_the_pair()),
        ("the pair's road again", settings().off_the_pair().on_the_pair()),
        ("iroh and DERP", iroh_settings(&[])),
        ("a node after a handover", crate::node_serve::layer()),
        ("a node of serve that keeps shells, after a handover", ssh_settings().off_the_pair()),
    ];
    for (road, layer) in roads {
        assert_eq!(layer.chunk, chunk, "{road}");
    }
    assert!(chunk < Settings::default().chunk, "the crate's default is larger, so the setting is no accident");
}

#[test]
fn a_lost_session_overrides_only_a_clean_leg() {
    let mut carried = Carried {
        why: None,
        leg: Some(LegOutcome::LocalEnd),
        channel: None,
        cut: Some("lost link".into()),
        signalled: false,
    };
    for carrier in [false, true] {
        let judge = |session: &Carried| {
            if carrier {
                crate::carrier::judged(session)
            } else {
                crate::operator::judged("lab", session)
            }
        };
        carried.signalled = false;
        carried.leg = Some(LegOutcome::LocalEnd);
        assert_eq!(judge(&carried), Some((69, "lost link".into())));
        carried.signalled = true;
        assert_eq!(judge(&carried), None);
        carried.signalled = false;
        carried.leg = Some(LegOutcome::Ended { code: 1003, reason: "bad frame".into() });
        let (code, why) = judge(&carried).unwrap();
        assert_eq!(code, 70);
        assert!(why.contains("bad frame"));
    }
}
