//! The words of the contract for each failure of a dial or a connection,
//! with the cause that the road or the server named.

use std::time::Duration;

use podssh_ssh::run::{failure_lines, HopError};

use super::super::dialing::LOGIN_REFUSED;
use super::super::NO_ANSWER;
use super::super::{DialFailed, Kind};
use super::Ends;
use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_USAGE};
use crate::ssh::dial_program::{self, How};
use crate::ssh::transport::NotReached;

fn failed(code: &'static str, kind: Kind, text: String) -> DialFailed {
    DialFailed { code, kind, text, exit_code: None }
}

/// The lines as one, each with its first line alone where it is a warning of
/// many.
fn joined(lines: &[String]) -> String {
    let words = lines.iter().filter_map(|l| l.lines().map(str::trim).find(|l| !l.is_empty()));
    words.collect::<Vec<_>>().join("; ")
}

/// The first of `lines` and `heard` that says anything: a road whose tries
/// were logged one by one gives no line itself.
fn cause(lines: &[String], heard: &[String]) -> String {
    [lines, heard]
        .into_iter()
        .map(joined)
        .find(|text| !text.is_empty())
        .unwrap_or_else(|| "the machine was not reached, and the road gave no reason".into())
}

/// How old the last line of a program may be to be the reason of an end.
const LATELY: Duration = Duration::from_secs(2);

/// The program that is the way failed: its exit code says what helps, and its
/// last line is the reason. One that does not start is a wrong setting, but
/// where it worked before (`known`) it may be replaced at this moment.
pub(super) fn program(not: &dial_program::Failed, known: bool) -> DialFailed {
    let (code, kind) = match not.how {
        How::Ended(Some(EX_NOPERM)) => ("dial_refused", Kind::Refused),
        How::Ended(Some(EX_CONFIG)) => ("config_bad", Kind::Refused),
        How::NotStarted if !known => ("config_bad", Kind::Refused),
        How::Ended(_) | How::NotStarted => ("dial_failed", Kind::Retry),
        // The last line of a program that hangs may be an old one.
        How::Silent => return failed(NO_ANSWER, Kind::Retry, not.line()),
    };
    DialFailed { exit_code: not.exit(), ..failed(code, kind, not.reason()) }
}

/// The road is there, and no byte of a server came on it.
pub(super) fn unanswered(limit: Duration) -> DialFailed {
    failed(NO_ANSWER, Kind::Retry, format!("no SSH server answered within {} s", limit.as_secs()))
}

/// The road to the first hop failed; `heard` are the error lines of its try.
pub(super) fn road(not: NotReached, heard: Vec<String>) -> DialFailed {
    let text = cause(&not.lines, &heard);
    match not.code {
        EX_USAGE | EX_CONFIG => failed("config_bad", Kind::Refused, text),
        EX_NOPERM => failed("dial_refused", Kind::Refused, text),
        _ => failed("dial_failed", Kind::Retry, text),
    }
}

/// A hop was not reached or not logged in to.
pub(super) fn login(error: HopError, ends: &Ends, heard: Vec<String>) -> DialFailed {
    match error {
        HopError::HostKey(text) => {
            let missing = ["host key is known for", "is not a known host", "cannot be verified"];
            let missing = missing.iter().any(|words| text.contains(words));
            let code = if missing { "host_key_missing" } else { "host_key_changed" };
            failed(code, Kind::Refused, joined(&[text]))
        }
        HopError::Auth(text) => failed(LOGIN_REFUSED, Kind::Refused, joined(&[text])),
        HopError::Policy(text) => failed("config_bad", Kind::Refused, joined(&[text])),
        // The port may still be held for a connection that is gone.
        HopError::Forward(text) => failed("forward_refused", Kind::Retry, joined(&[text])),
        HopError::Unreachable(text) => {
            let mut lines: Vec<String> = ends.program.lately(LATELY).into_iter().chain(heard).collect();
            lines.extend(failure_lines(&text, ends.relay.as_ref().and_then(|r| r.get()).as_ref(), &ends.target));
            lines.extend(ends.proxy.as_ref().and_then(|proxy| proxy.cause(&ends.target)));
            lines.dedup();
            failed("dial_failed", Kind::Retry, joined(&lines))
        }
    }
}

/// Why a connection ended that was logged in.
pub(super) fn ended(said: Option<String>, broke: Option<String>, ends: &Ends, heard: Vec<String>) -> String {
    let why = match (said, broke) {
        (Some(said), _) => return format!("the server ended the connection: {said}"),
        (None, Some(broke)) => broke,
        (None, None) => "the connection was closed".into(),
    };
    let end = ends.relay.as_ref().and_then(|r| r.get());
    let mut lines: Vec<String> = ends.program.lately(LATELY).into_iter().chain(heard).collect();
    lines.extend(failure_lines(&why, end.as_ref(), &ends.target));
    joined(&lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Ends {
        Ends { relay: None, proxy: None, program: dial_program::Said::new(false), target: String::new() }
    }

    #[test]
    fn each_failure_has_its_word_and_its_kind() {
        let road = |code, line: &str, heard: &str| {
            let lines = Some(line).filter(|l| !l.is_empty()).map(str::to_string).into_iter().collect();
            let got = super::road(NotReached { lines, code }, vec![heard.to_string()]);
            (got.code, got.kind, got.text)
        };
        let text = |t: &str| t.to_string();
        assert_eq!(road(69, "no relay answered", "x"), ("dial_failed", Kind::Retry, text("no relay answered")));
        assert_eq!(road(69, "", "each host refused"), ("dial_failed", Kind::Retry, text("each host refused")));
        assert_eq!(road(75, "later", ""), ("dial_failed", Kind::Retry, text("later")));
        assert_eq!(road(77, "no", ""), ("dial_refused", Kind::Refused, text("no")));
        assert_eq!(road(78, "a bad file", ""), ("config_bad", Kind::Refused, text("a bad file")));
        for (error, code, kind) in [
            (HopError::Unreachable("a".into()), "dial_failed", Kind::Retry),
            (HopError::Auth("a".into()), "login_refused", Kind::Refused),
            (HopError::Policy("a".into()), "config_bad", Kind::Refused),
            (HopError::Forward("a".into()), "forward_refused", Kind::Retry),
            (HopError::HostKey("the host key for 'a' has changed.\n@@@".into()), "host_key_changed", Kind::Refused),
            (HopError::HostKey("no x host key is known for 'a' and".into()), "host_key_missing", Kind::Refused),
        ] {
            let got = login(error, &none(), Vec::new());
            assert_eq!((got.code, got.kind), (code, kind));
            assert!(!got.text.contains('@') && !got.text.is_empty(), "{}", got.text);
        }
    }

    #[test]
    fn the_words_of_the_server_come_first_at_an_end() {
        let words = |said: Option<&str>, broke: Option<&str>| {
            ended(said.map(str::to_string), broke.map(str::to_string), &none(), Vec::new())
        };
        assert_eq!(words(Some("bye"), Some("reset")), "the server ended the connection: bye");
        assert_eq!(words(None, Some("reset")), "reset");
        assert_eq!(words(None, None), "the connection was closed");
    }
}
