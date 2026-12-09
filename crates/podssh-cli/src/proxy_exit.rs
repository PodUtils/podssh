//! How `podssh proxy` ends when no session opened: the exit code of a failure,
//! and the closing line where the cleartext road, tried after the TLS road
//! failed, reached the relay and the relay answered (T-1195). Apart from
//! `proxy`, for the length of that file.

use std::io::Write;

use podssh_relay::open::OpenError;
use podssh_relay::token::{Origin, TokenError};
use podssh_ws::dial::DialError;
use podssh_ws::ConnectError;

use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_UNAVAILABLE};

/// The sysexits code `podssh proxy` exits with when no session opened.
pub fn sysexit(e: &OpenError) -> i32 {
    match e {
        OpenError::Token(TokenError::BadEnvironment) => EX_CONFIG,
        // A mint of a list of keys refuses this key (T-940); a relay that issues none, each (T-1009).
        OpenError::Token(TokenError::Failed { status: 401 | 403, .. } | TokenError::NotIssued { .. }) => EX_NOPERM,
        OpenError::Token(TokenError::Connect(c)) | OpenError::Connect { error: c, .. } => match c {
            ConnectError::Config(_) | ConnectError::Dial(DialError::BadProxy(_)) => EX_CONFIG,
            ConnectError::Refused { status: 401 | 403, .. } => EX_NOPERM,
            // The relay answers 400 for a target in a blocked address range.
            ConnectError::Refused { status: 400, body } if podssh_relay::open::is_policy_refusal(body) => EX_NOPERM,
            ConnectError::Dial(DialError::ProxyRefused { status: 403 | 407, .. }) => EX_NOPERM,
            _ => EX_UNAVAILABLE,
        },
        _ => EX_UNAVAILABLE,
    }
}

/// What the cleartext road heard from a relay that its upgrade reached.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub host: String,
    pub status: u16,
    pub body: String,
}

/// The words that `pod-relay` puts between a host and its refusal in the
/// note of its cleartext road; a mint refused there reads otherwise ("the
/// mint refused a token"), and says nothing of the target.
const MARK: &str = " in cleartext: the relay refused the session: HTTP ";

/// The answer of a relay to the cleartext road's upgrade, from the notes of
/// the open, or `None` when that road said no such answer (it was not
/// tried, its mint failed, a hop cut it). The last note of it wins.
pub fn answer_of(notes: &[String]) -> Option<Answer> {
    notes.iter().rev().find_map(|note| {
        let (host, rest) = note.split_once(MARK)?;
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let status = rest[..digits].parse().ok()?;
        let body = rest[digits..].strip_prefix(": ").unwrap_or("").trim().to_string();
        // The note starts with podssh's own words; the host is its last word.
        let host = host.rsplit(' ').next().unwrap_or(host).to_string();
        Some(Answer { host, status, body })
    })
}

impl Answer {
    /// The exit code, by the rule of the TLS road's own refusals.
    pub fn code(&self) -> i32 {
        let error = ConnectError::Refused { status: self.status, body: self.body.clone() };
        sysexit(&OpenError::Connect { error, origin: Origin::Minted })
    }

    /// The one true last line: what the relay answered, said where it was
    /// reached, and that the TLS road's failure came first.
    pub fn line(&self, target: &str) -> String {
        let why = if self.body.is_empty() { String::new() } else { format!(": {}", self.body) };
        format!(
            "the relay at {} was reached in cleartext after its TLS failed, and answered HTTP {} for {target}{why}",
            self.host, self.status
        )
    }
}

/// The end of a run whose notes hold the cleartext road's answer: its line on
/// `err` and its code; `None` when there is no such answer.
pub fn cleartext_end(notes: &[String], target: &str, err: &mut dyn Write) -> Option<i32> {
    let answer = answer_of(notes)?;
    let _ = writeln!(err, "podssh: {}", answer.line(target));
    Some(answer.code())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(host: &str, why: &str) -> String {
        format!("{host} in cleartext: {why}")
    }

    /// One rule for each family of failures of the cleartext road: only an
    /// answer to its upgrade is the run's last line, with the code of the
    /// same answer on the TLS road; every other failure leaves the TLS road's.
    #[test]
    fn the_cleartext_road_s_answer_is_the_last_line() {
        let refused = |s: &str| note("relay.test:8080", &format!("the relay refused the session: HTTP {s}"));
        let rows: Vec<(String, Option<(u16, &str, i32)>)> = vec![
            (refused("502: cannot reach 127.0.0.1:1: Refused"), Some((502, "cannot reach 127.0.0.1:1: Refused", 69))),
            (refused("503"), Some((503, "", 69))),
            (refused("403: Forbidden"), Some((403, "Forbidden", 77))),
            (refused("400: target is in a blocked range"), Some((400, "target is in a blocked range", 77))),
            (refused("400: bad request"), Some((400, "bad request", 69))),
            (refused("426: Upgrade Required"), Some((426, "Upgrade Required", 69))),
            (note("relay.test", "the mint refused a token of one session: HTTP 502"), None),
            (note("relay.test", "the mint gave no answer (reset): a hop may cut cleartext"), None),
            (note("relay.test", "no session within 10 s"), None),
            ("TLS with the relay failed: invalid peer certificate".to_string(), None),
        ];
        for (said, want) in rows {
            let notes = vec!["a first note".to_string(), said.clone()];
            let got = answer_of(&notes);
            match want {
                None => assert_eq!(got, None, "{said}"),
                Some((status, body, code)) => {
                    let got = got.unwrap_or_else(|| panic!("{said}"));
                    assert_eq!((got.status, got.body.as_str(), got.code()), (status, body, code), "{said}");
                    assert_eq!(got.host, said.split(' ').next().unwrap(), "{said}");
                    let line = got.line("127.0.0.1:1");
                    assert!(line.contains(&format!("HTTP {status} for 127.0.0.1:1")), "{line}");
                    assert!(!line.contains("TLS with the relay failed"), "{line}");
                    let mut err = Vec::new();
                    assert_eq!(cleartext_end(&notes, "127.0.0.1:1", &mut err), Some(code), "{said}");
                    let text = String::from_utf8(err).unwrap();
                    assert!(text.starts_with("podssh: the relay at relay.test") && text.ends_with('\n'), "{text}");
                }
            }
        }
        assert_eq!(cleartext_end(&[], "h:1", &mut Vec::new()), None);
    }
}
