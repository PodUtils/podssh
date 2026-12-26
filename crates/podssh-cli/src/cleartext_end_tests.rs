//! The class of a failed open after the cleartext road (T-1195, T-1246):
//! `proxy`'s end, each command's code, `answered`, the gateway's status and
//! the HTTP road's host, over one table of failures.

use std::time::Duration;

use podssh_relay::cleartext::MintError;
use podssh_relay::open::Heard;
use podssh_relay::relay::{Relay, RelayList};
use podssh_relay::token::Origin;
use podssh_ws::DialError;

use super::*;
use crate::exitmap::sysexits::{EX_NOPERM, EX_UNAVAILABLE};

/// The TLS road's failure that lets the cleartext road run: the bound of
/// the handshake (`pod_ws::cleartext::tls_failed`).
fn tls_failed() -> OpenError {
    let error = ConnectError::Timeout { step: "the TLS handshake", after: Duration::from_secs(10) };
    OpenError::Connect { error, origin: Origin::Minted }
}

/// The start of the line of a refusal on the way.
const WAY: &str = "a proxy or a filter on the way refused the WebSocket upgrade to the relay (HTTP 4";

/// The TLS road's line of [`tls_failed`].
const TLS_LINE: &str = "the TLS handshake timed out after 10s";

fn refused(status: u16, body: &str) -> OpenError {
    OpenError::Connect {
        error: ConnectError::Refused { status, body: body.into(), relay: false },
        origin: Origin::Minted,
    }
}

/// The TLS road at `localhost`, then the cleartext road at each host.
fn run(cleartext: Vec<(&str, OpenError)>) -> Failure {
    let mut attempts = vec![Tried::unnoted("localhost", tls_failed())];
    attempts.extend(cleartext.into_iter().map(|(host, e)| Tried::cleartext(host, e)));
    Failure { attempts }
}

fn relays() -> RelayList {
    let host = |h: &str| Relay { host: h.into(), port: 443 };
    RelayList { hosts: vec![host("localhost"), host("a.test"), host("b.test")], explicit: true }
}

/// What a row of the table names: the failure, its target; then the start
/// of `proxy`'s last line, its code, whether the relay answered about the
/// target, the gateway's status, and the host of the HTTP road.
struct Row {
    name: &'static str,
    failure: Failure,
    target: &'static str,
    last: &'static str,
    code: i32,
    answered: bool,
    status: u16,
    http_road: Option<&'static str>,
}

#[rustfmt::skip]
fn rows() -> Vec<Row> {
    let row = |name, failure, target, last, code, answered, status, http_road| {
        Row { name, failure, target, last, code, answered, status, http_road }
    };
    let cut = || OpenError::Mint(MintError::NoAnswer("the mint gave no answer (reset by peer): a hop may cut cleartext".into()));
    let proxy407 = DialError::ProxyRefused { proxy: "p".into(), target: "localhost:443".into(), status: 407, reason: "auth".into() };
    vec![
        row("the TLS road alone", Failure { attempts: vec![Tried::unnoted("localhost", tls_failed())] },
            "127.0.0.1:1", TLS_LINE, EX_UNAVAILABLE, false, 504, None),
        row("the TLS road alone, its upgrade refused on the way", Failure { attempts: vec![Tried::unnoted("localhost", refused(426, ""))] },
            "127.0.0.1:1", WAY, EX_UNAVAILABLE, false, 502, Some("localhost")),
        row("cleartext: 502", run(vec![("localhost", refused(502, "relay: cannot reach 127.0.0.1:1: 127.0.0.1:1: Connection refused"))]),
            "127.0.0.1:1", "the relay could not reach 127.0.0.1:1: Connection refused", EX_UNAVAILABLE, true, 502, None),
        row("cleartext: 403 of the policy", run(vec![("localhost", refused(403, "forward: 127.0.0.1:1 not in the ALLOW list: port 1 is refused"))]),
            "127.0.0.1:1", "the relay's policy does not allow 127.0.0.1:1", EX_NOPERM, true, 403, None),
        row("cleartext: 400 of port 25", run(vec![("localhost", refused(400, "forward: 127.0.0.1:25 not in the ALLOW list: port 25 is refused"))]),
            "127.0.0.1:25", "the relay's policy does not allow 127.0.0.1:25", EX_NOPERM, true, 403, None),
        // A 403 with no body is a refusal on the way to the cleartext road's
        // upgrade: no HTTP road follows, as that road goes over TLS.
        row("cleartext: 403 with no body", run(vec![("localhost", refused(403, ""))]),
            "127.0.0.1:1", WAY, EX_NOPERM, false, 502, None),
        row("cleartext: the mint cut", run(vec![("localhost", cut())]),
            "127.0.0.1:1", TLS_LINE, EX_UNAVAILABLE, false, 504, None),
        row("cleartext: the mint silent", run(vec![("localhost", OpenError::Mint(MintError::Silent { secs: 15 }))]),
            "127.0.0.1:1", TLS_LINE, EX_UNAVAILABLE, false, 504, None),
        row("cleartext: past the host's bound", run(vec![("localhost", OpenError::Deadline)]),
            "127.0.0.1:1", TLS_LINE, EX_UNAVAILABLE, false, 504, None),
        // The proxy's 407 to the upgrade's CONNECT is no answer of the relay:
        // the TLS road's failure classes the run, 69, not the proxy's 77. The
        // crate's hint of the last attempt ends the lines.
        row("cleartext: the proxy's 407", run(vec![("localhost", OpenError::Connect { error: ConnectError::Dial(proxy407), origin: Origin::Minted })]),
            "127.0.0.1:1", "the proxy does not allow connections to the relay", EX_UNAVAILABLE, false, 504, None),
        // Of two deployments, the relay that answered ends the run, as a
        // later host that gave no answer does not.
        row("cleartext: 502, then a mint cut", run(vec![("a.test", refused(502, "relay: cannot reach 127.0.0.1:1: 127.0.0.1:1: Connection refused")), ("b.test", cut())]),
            "127.0.0.1:1", "the relay could not reach 127.0.0.1:1: Connection refused", EX_UNAVAILABLE, true, 502, None),
    ]
}

/// One rule for each answer of the cleartext road: the relay's word about
/// the target is the last line and the code, with the TLS road one line
/// before; no answer leaves the TLS road's failure as the last line and as
/// the class of each command's code and the gateway's status.
#[test]
fn the_cause_that_ended_the_run_is_last() {
    for Row { name, failure, target, last, code, answered, status, http_road } in rows() {
        // `proxy` shows each note; one note shown, as the cleartext road says one.
        let heard = Heard::default();
        heard.say("each relay host failed, and the TLS of localhost failed on the way", true);
        let (lines, got, said_answered) = settle(&failure, &heard, target);
        let said = lines.last().unwrap_or_else(|| panic!("{name}: no line"));
        if last == TLS_LINE {
            assert!(said.ends_with(TLS_LINE), "{name}: {lines:?}");
            assert!(of(&failure, target).is_none(), "{name}");
        } else {
            assert!(said.starts_with(last), "{name}: {lines:?}");
            assert!(!said.contains("TLS"), "{name}: {said}");
        }
        if of(&failure, target).is_some() {
            assert!(lines[0].starts_with(&format!("the first road, TLS, failed ({TLS_LINE})")), "{name}: {lines:?}");
        }
        assert!(
            !lines.iter().any(|l| l.contains(" in cleartext: ")),
            "a noted attempt is not said again: {name}: {lines:?}"
        );
        assert_eq!((got, said_answered), (code, answered), "{name}");
        // Each command's code is `proxy`'s (pipe, ssh, chat, the layer).
        assert_eq!(super::code(&failure), code, "{name}: the code of each command");
        assert_eq!(crate::forwarder::fallback::answered(&failure), answered, "{name}: answered");
        let gateway = crate::pipe::gateway::relay_status(cause(&failure), "first").0;
        assert_eq!(gateway, status, "{name}: the gateway's status");
        let host = crate::http_road::refused_at(&failure, &relays()).map(|r| r.host);
        assert_eq!(host.as_deref(), http_road, "{name}: the HTTP road's host");
    }
}

/// The road of each attempt classes the run, not the order alone: the last
/// attempt is the cleartext road's, and the cause is the TLS road's.
#[test]
fn an_attempt_that_reached_no_relay_does_not_class_the_run() {
    let failure = run(vec![("localhost", OpenError::Deadline)]);
    assert!(matches!(failure.last(), OpenError::Deadline), "the crate's last is the cleartext road's");
    assert!(matches!(cause(&failure), OpenError::Connect { error: ConnectError::Timeout { .. }, .. }));
}
