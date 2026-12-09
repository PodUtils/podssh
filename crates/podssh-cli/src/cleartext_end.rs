//! What ends a `podssh proxy` run whose TLS road failed and whose cleartext
//! road then reached the relay (T-1195). `pod-relay` keeps the failure of
//! the first road and says the second only as a note, so the last line
//! named the TLS failure where the relay had answered about the target. The
//! note's words give the relay's status back; the cause that ended the run
//! is the last line and the exit code's, the first road one line before it.

use podssh_relay::open::{Failure, OpenError, Tried};
use podssh_relay::token::Origin;
use podssh_ws::ConnectError;

/// The words that `pod-relay`'s note puts between the relay and its answer.
const MARK: &str = " in cleartext: ";

/// The cause that ended a run, and what follows from it.
#[derive(Debug, PartialEq, Eq)]
pub struct Ended {
    /// The lines to say, the cause last.
    pub lines: Vec<String>,
    /// The sysexits code of the cause.
    pub code: i32,
    /// Whether the relay answered about the target (no forwarder follows).
    pub answered: bool,
}

/// The refusal that a note of the cleartext road tells, as the relay gave it.
fn refusal(note: &str) -> Option<OpenError> {
    let said = note.split_once(MARK)?.1;
    let rest = said.strip_prefix("the relay refused the session: HTTP ")?;
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let status: u16 = rest[..digits].parse().ok()?;
    let body = rest[digits..].strip_prefix(": ").unwrap_or("").to_string();
    Some(OpenError::Connect { error: ConnectError::Refused { status, body }, origin: Origin::Minted })
}

/// The ending of a run that failed with `failure` and said `notes`, when the
/// cleartext road reached the relay and the relay refused; else `None`, and
/// the failure's own lines stand (both roads failed before the target).
pub fn of(failure: &Failure, notes: &[String], target: &str) -> Option<Ended> {
    let error = notes.iter().rev().find_map(|n| refusal(n))?;
    let first = failure.last().lines(target).into_iter().next().unwrap_or_default();
    let mut lines = vec![format!("the first road, TLS, failed ({first}); the cleartext road reached the relay")];
    lines.extend(error.lines(target));
    let code = crate::proxy::sysexit(&error);
    let answered = crate::forwarder::fallback::answered(&Failure { attempts: vec![Tried::unnoted("relay", error)] });
    Some(Ended { lines, code, answered })
}

/// What `podssh proxy` says and exits with after `failure`: the lines, the
/// code and whether the relay answered about the target.
pub fn settle(
    failure: &Failure,
    notes: &[String],
    heard: &podssh_relay::open::Heard,
    target: &str,
) -> (Vec<String>, i32, bool) {
    match of(failure, notes, target) {
        Some(e) => (e.lines, e.code, e.answered),
        None => (
            heard.words(failure, target),
            crate::proxy::sysexit(failure.last()),
            crate::forwarder::fallback::answered(failure),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exitmap::sysexits::{EX_NOPERM, EX_UNAVAILABLE};

    fn tls() -> Failure {
        let error = ConnectError::Config("TLS with the relay failed: invalid peer certificate".into());
        Failure { attempts: vec![Tried::unnoted("localhost", OpenError::Connect { error, origin: Origin::Minted })] }
    }

    fn note(why: &str) -> Vec<String> {
        vec![
            "each relay host failed, and the TLS of localhost failed on the way".into(),
            format!("localhost{MARK}{why}"),
        ]
    }

    /// The note of the cleartext road, the target asked, and what ends the
    /// run: its last line, its code, and whether the relay answered.
    type Row<'a> = (&'a str, &'a str, Option<(&'a str, i32, bool)>);

    /// One rule for each answer of the cleartext road: the relay's word
    /// about the target is the last line and the code; the TLS road is one
    /// line before; no answer leaves the TLS failure.
    #[test]
    fn the_cause_that_ended_the_run_is_last() {
        let refused = "the relay refused the session: HTTP";
        let rows: [Row; 6] = [
            (
                "the relay refused the session: HTTP 502: relay: cannot reach 127.0.0.1:1: 127.0.0.1:1: Connection refused",
                "127.0.0.1:1",
                Some(("the relay could not reach 127.0.0.1:1: Connection refused", EX_UNAVAILABLE, true)),
            ),
            (
                "the relay refused the session: HTTP 403: forward: 127.0.0.1:1 not in the ALLOW list: port 1 is refused",
                "127.0.0.1:1",
                Some(("the relay's policy does not allow 127.0.0.1:1", EX_NOPERM, true)),
            ),
            (
                "the relay refused the session: HTTP 400: forward: 127.0.0.1:25 not in the ALLOW list: port 25 is refused",
                "127.0.0.1:25",
                Some(("the relay's policy does not allow 127.0.0.1:25", EX_NOPERM, true)),
            ),
            (
                "the relay refused the session: HTTP 403",
                "127.0.0.1:1",
                Some(("the relay refused the session: HTTP 403", EX_NOPERM, false)),
            ),
            ("the mint gave no answer (reset by peer): a hop may cut cleartext", "127.0.0.1:1", None),
            ("no session within 15 s", "127.0.0.1:1", None),
        ];
        for (why, target, want) in rows {
            let ended = of(&tls(), &note(why), target);
            match (ended, want) {
                (None, None) => {}
                (Some(e), Some((last, code, answered))) => {
                    let said = e.lines.last().unwrap();
                    assert!(said.starts_with(last), "{why}: {said}");
                    assert!(!said.contains("TLS"), "{why}: {said}");
                    assert!(e.lines[0].starts_with("the first road, TLS, failed"), "{:?}", e.lines);
                    assert_eq!((e.code, e.answered), (code, answered), "{why}");
                }
                (got, want) => panic!("{why}: {got:?} against {want:?} ({refused})"),
            }
        }
        assert!(of(&tls(), &[], "x:1").is_none(), "no cleartext note, no change");
    }
}
