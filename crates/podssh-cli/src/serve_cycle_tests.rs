//! The tests of `serve_cycle` and `serve_cycle_runs` (T-1076): what makes a
//! road cycle, what the renewal holds after a cycle, and when a road goes
//! back to the setting before. No test sets the process's roads, which the
//! other tests of this binary share.

use std::time::Duration;

use podssh_relay::reverse::Exit;

use super::*;
use crate::serve_cycle_runs::{exit_words, falls_back, FALLBACK};

/// A pair of the relay's shapes named `p-` and `n` repeated, at `host`.
fn pair(n: char, host: &str, expires_ms: i64) -> Pair {
    let (name, token) = (format!("p-{}", n.to_string().repeat(32)), "a".repeat(64));
    let tokens = format!(r#""node_token":"{token}","connect_token":"{token}","stop_token":"{token}""#);
    let body = format!(r#"{{"name":"{name}",{tokens},"expires":{expires_ms}}}"#);
    let relay = podssh_relay::relay::Relay { host: host.into(), port: 443 };
    podssh_relay::pair::parse(&relay, body.as_bytes(), 0).unwrap()
}

/// The settings of a serve NAME with no file, whose pair's road runs.
fn kept_of(pair: Road, held: Option<Held>) -> Kept {
    Kept {
        label: "lab".into(),
        pair_file: None,
        token_file: None,
        allow: None,
        place: None,
        pair,
        next_pair: None,
        held,
        tunnel: Road::Off,
        next_tunnel: None,
    }
}

/// A road cycles when its setting reads as another; it keeps its link when
/// it is the same, gone or unreadable, and a road that does not run is never
/// cycled.
#[test]
fn a_road_cycles_only_when_its_setting_changed() {
    let some = |s: &str| Ok(Some(s.to_string()));
    let cases = [
        (None, some("p-2 at relay:443"), Verdict::Same),
        (None, Err("no pair is stored".to_string()), Verdict::Same),
        (Some("p-1 at relay:443"), some("p-1 at relay:443"), Verdict::Same),
        (Some("p-1 at relay:443"), some("p-2 at relay:443"), Verdict::Changed),
        (Some("p-1 at relay:443"), some("p-1 at other:443"), Verdict::Changed),
        (Some("p-1 at relay:443"), Ok(None), Verdict::Kept("it is gone".to_string())),
        (Some("p-1 at relay:443"), Err("expired".to_string()), Verdict::Kept("expired".to_string())),
    ];
    for (before, now, want) in cases {
        assert_eq!(verdict(before, &now), want, "{before:?} then {now:?}");
    }
}

/// A named tunnel is told apart by its id, its account and its secret, so
/// that a secret that the account rotated cycles the road; the mark holds
/// no byte of the secret.
#[test]
fn a_tunnel_is_told_apart_by_its_id_account_and_secret() {
    let tunnel = |id: u8, secret: u8| api::Tunnel {
        id: [id; 16],
        hostname: String::new(),
        account_tag: "acc".into(),
        secret: zeroize::Zeroizing::new(vec![secret; 32]),
    };
    assert_eq!(tunnel_mark(&tunnel(1, 1)), tunnel_mark(&tunnel(1, 1)));
    assert_ne!(tunnel_mark(&tunnel(1, 1)), tunnel_mark(&tunnel(1, 2)), "a new secret");
    assert_ne!(tunnel_mark(&tunnel(1, 1)), tunnel_mark(&tunnel(2, 1)), "another tunnel");
    let mark = tunnel_mark(&tunnel(1, 0x5a));
    assert!(mark.starts_with(&tunnel_id(&tunnel(1, 0x5a))), "{mark}");
    assert!(!mark.contains(&"5a".repeat(32)), "no secret in the mark: {mark}");
}

/// A road of a node that is not serve NAME never hears a cycle.
#[test]
fn a_road_of_another_node_never_cycles() {
    let mut cycle = never();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let waited = runtime
        .block_on(async { tokio::time::timeout(std::time::Duration::from_millis(50), cycled(&mut cycle)).await });
    assert!(waited.is_err(), "a cycle came from no sender");
}

/// A cycle moves the pair that the renewal and the rotation hold: the pair
/// before is renewed no more, and the new one's end is the one watched.
#[test]
fn a_cycle_moves_what_the_renewal_holds() {
    let (old, new) = (pair('0', "relay.test", 3_600_000), pair('1', "other.test", 7_200_000));
    let held = Held::of(&old);
    let kept = kept_of(Road::Runs(pair_mark(&old)), Some(held.clone()));
    follow_in(kept.held.as_ref(), &new);
    assert_eq!(held.name(), new.name, "the renewal asks for the new pair");
    assert_eq!(held.end(), 7_200_000, "the new pair's end is watched");
    // The next reload compares with the pair that the road holds now.
    assert_eq!(before_of(&kept, pair_mark(&old)), pair_mark(&new));
}

/// An expiry's repair moves the pair that the road holds without a cycle;
/// the next reload then reads the pair now, not the one of the start, and
/// cycles nothing.
#[test]
fn a_repair_moves_the_mark_that_a_reload_compares() {
    let (old, next) = (pair('0', "relay.test", 3_600_000), pair('2', "relay.test", 7_200_000));
    let held = Held::of(&old);
    held.move_to(&next);
    let kept = kept_of(Road::Runs(pair_mark(&old)), Some(held));
    let before = before_of(&kept, pair_mark(&old));
    assert_eq!(verdict(Some(&before), &Ok(Some(pair_mark(&next)))), Verdict::Same);
    // With no renewal held, the mark of the start is the one.
    assert_eq!(before_of(&kept_of(Road::Off, None), "m".into()), "m");
}

/// A road that ran and ended is said as ended; one that never ran stays off.
#[test]
fn a_road_that_ran_ends_and_one_that_did_not_stays_off() {
    let mut road = Road::Runs("m".into());
    end(&mut road);
    assert_eq!(road, Road::Ended);
    let mut off = Road::Off;
    end(&mut off);
    assert_eq!(off, Road::Off);
    let line = ended("pair's", "lab");
    assert!(line.contains("has ended") && line.contains("serve lab"), "{line}");
}

/// A run on a new pair that ends soon after its cycle, as nobody asked,
/// goes back to the pair before; a stop, a run of no cycle, and an end long
/// after its cycle do not.
#[test]
fn only_a_new_pair_that_ends_at_once_goes_back() {
    let soon = Some(Duration::from_secs(5));
    let late = Some(FALLBACK + Duration::from_secs(1));
    let cases = [
        (Exit::Forbidden(String::new()), soon, false, true),
        (Exit::NameInUse, soon, false, true),
        (Exit::PairExpired, soon, false, true),
        (Exit::Unusable("why".into()), soon, false, true),
        (Exit::Stopped, soon, false, false),
        (Exit::Forbidden(String::new()), soon, true, false),
        (Exit::Forbidden(String::new()), None, false, false),
        (Exit::Forbidden(String::new()), late, false, false),
    ];
    for (exit, since, stopping, want) in cases {
        assert_eq!(falls_back(&exit, since, stopping), want, "{exit:?} {since:?} {stopping}");
        assert!(!exit_words(&exit).is_empty());
    }
}

/// With no --allow and no net, the pair's road lets in the pair's connect
/// token; with no pair's road either, nobody.
#[test]
fn the_door_is_the_one_of_the_start() {
    let runs = door(&kept_of(Road::Runs("m".into()), None));
    assert!(runs.contains("connect token"), "{runs}");
    let none = door(&kept_of(Road::Off, None));
    assert!(none.contains("no operator may come in"), "{none}");
}
