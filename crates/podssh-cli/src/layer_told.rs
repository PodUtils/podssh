//! Whether a road of the resumable layer said why its session ended, so
//! that the SSH client does not say the same cause again in its own words
//! ("the connection closed unexpectedly"): one line for one cause (T-809).

use std::sync::atomic::{AtomicBool, Ordering};

use podssh_relay::session::client::Outcome;
use podssh_relay::session::resume::Note;
use podssh_relay::session::End;

use crate::layered::Line;

static TOLD: AtomicBool = AtomicBool::new(false);

/// A road said why its session ended.
pub(crate) fn told() {
    TOLD.store(true, Ordering::SeqCst);
}

/// Whether a road said it since the last call, which clears it.
pub(crate) fn take() -> bool {
    TOLD.swap(false, Ordering::SeqCst)
}

/// What the layer says of a session that did not end well: `None` for a
/// good end, and for a lost link, of which the road says more.
pub(crate) fn why_ended(outcome: Outcome) -> Option<String> {
    let why = ended_words(outcome);
    if why.is_some() {
        told();
    }
    why
}

fn ended_words(outcome: Outcome) -> Option<String> {
    match outcome {
        Outcome::Plain(_) => None,
        Outcome::Layer(ended) => match ended.end {
            End::Closed(reason) if !reason.is_empty() => {
                Some(format!("the far end ended the session: {}", podssh_ws::text::one_line(&reason)))
            }
            End::Broken(e) => Some(podssh_ws::text::said(&e)),
            End::GaveUp(gave) => {
                Some(format!("the session could not go on: {}", podssh_ws::text::one_line(&gave.reason)))
            }
            // The leg's close code and reason say more of a lost link.
            End::Closed(_)
            | End::LocalEnd
            | End::Closing
            | End::Lost(_)
            | End::Stopped
            | End::Retired
            | End::Moving => None,
        },
    }
}

/// The SSH client's words of a connection that the far end closed, as each
/// system says them: an end of the stream, a broken pipe (macOS), a reset.
const CLOSED: &[&str] = &[
    "the connection closed unexpectedly",
    "broken pipe",
    "connection reset by peer",
    "the connection was taken and then closed",
];

/// The lines of a failed run, less the SSH client's own words of a closed
/// connection when a road of the layer said the cause already.
pub(crate) fn lines(lines: Vec<String>, said: bool) -> Vec<String> {
    let echo = |line: &String| {
        let words = line.rsplit_once(": ").map_or(line.as_str(), |(_, words)| words).to_ascii_lowercase();
        CLOSED.iter().any(|closed| words.starts_with(closed))
    };
    if said && !lines.is_empty() && lines.iter().all(echo) {
        return Vec::new();
    }
    lines
}

/// After a run on a road of the layer, and its last line: its lines less
/// the client's echo of a cause that the road said, with the cause that the
/// road kept for the command first (T-824).
pub(crate) fn once(run: &mut Vec<String>, layered: bool) {
    let kept = podssh_ssh::outcome::release_road_cause();
    let said = (take() || kept.is_some()) && layered;
    let mut lines = lines(std::mem::take(run), said);
    lines.splice(0..0, kept);
    *run = lines;
}

/// `reach`, a road that may carry the layer, with its cause claimed for the
/// command to say once ([`once`], [`failed`], [`release`]).
pub(crate) async fn claimed<T>(reach: impl std::future::Future<Output = T>) -> T {
    podssh_ssh::outcome::claim_road_cause();
    reach.await
}

/// A connection that failed with `words`, its road settled: the road's
/// cause in place of the client's echo of the closed connection; a cause
/// beside other words is said first, on its own line.
pub(crate) fn failed(words: String, log: &podssh_ssh::Log) -> String {
    let Some(cause) = podssh_ssh::outcome::release_road_cause() else { return words };
    let _ = take();
    match lines(vec![words.clone()], true).is_empty() {
        true => cause,
        false => {
            log.error(&cause);
            words
        }
    }
}

/// The connection is up: a road says its own cause from now on, and one
/// that it kept meanwhile is said now.
pub(crate) fn release(log: &podssh_ssh::Log) {
    if let Some(cause) = podssh_ssh::outcome::release_road_cause() {
        log.error(&cause);
    }
}

/// The verdict of a session whose end otherwise reads as clean: a channel
/// cut before its end is a failure (69), in pod-e2e's own words (T-753). A
/// signal that ended the session is the user's end, not a cut.
pub(crate) fn unless_cut(carried: &crate::layered::Carried, clean: Option<(i32, String)>) -> Option<(i32, String)> {
    match clean {
        None if carried.cut && !carried.signalled => {
            Some((crate::exitmap::Fault::RelayUnreachable.code(), podssh_relay::e2e::Error::Cut.to_string()))
        }
        verdict => verdict,
    }
}

/// A count of bytes in MiB, or in KiB under one MiB (a relay's small cap
/// moves a link early, and "0 MiB" would say nothing).
pub(crate) fn amount(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{} MiB", bytes >> 20)
    } else {
        format!("{} KiB", bytes >> 10)
    }
}

/// The line of a step of the session across links.
pub(crate) fn line_of(note: Note) -> Line {
    match note {
        Note::Lost { why } => Line::Always(format!("{why}; resuming the session")),
        Note::Retry { why, wait } => {
            Line::Verbose(format!("no new link yet ({why}); trying again in {:.1} s", wait.as_secs_f64()))
        }
        Note::Moved { bytes, age, resent } => Line::Verbose(format!(
            "the session moved to a new link before the relay's limits, after {} in {} s ({resent} bytes \
             sent again)",
            amount(bytes),
            age.as_secs()
        )),
        Note::MoveFailed { why } => Line::Verbose(format!("a move to a new link failed ({why}); the link goes on")),
        Note::Resumed { resent, after } => Line::Always(format!(
            "the session resumed after {:.1} s{}",
            after.as_secs_f64(),
            if resent > 0 { format!(", {resent} bytes sent again") } else { String::new() }
        )),
        Note::Spare { quiet } => Line::Verbose(format!(
            "the link said nothing for {:.1} s: a spare link opens beside it",
            quiet.as_secs_f64()
        )),
        Note::SpareClosed { why } => Line::Verbose(format!("the spare link closed ({why}); the link goes on")),
        // A wait of the link that held 20 s, with the offsets each way: what
        // a hang names at -v (T-780).
        Note::Stall { words } => Line::Verbose(words),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layer's ends, as `proxy` in the layer reads them (T-1250): a
    /// `CLOSE` with no reason is the session's own end (0), and one with a
    /// reason is the far end's abnormal end, said in its words (69). A far
    /// end whose target failed must give its reason: one with none reads as
    /// a clean end, which a client cannot tell apart.
    #[test]
    fn a_close_with_a_reason_is_said_and_one_with_none_is_a_clean_end() {
        use podssh_relay::session::{Ended, GaveUp, GiveUp};
        let gave = GaveUp { cause: GiveUp::WindowEnded, reason: "no link within 10 min".into() };
        let cases: Vec<(End, Option<&str>)> = vec![
            (End::Closed(String::new()), None),
            (End::LocalEnd, None),
            (
                End::Closed("target read failed: Connection reset by peer".into()),
                Some("the far end ended the session: target read failed: Connection reset by peer"),
            ),
            (
                End::Closed("the relay could not reach its target: refused".into()),
                Some("the far end ended the session: the relay could not reach its target: refused"),
            ),
            (End::GaveUp(gave), Some("the session could not go on: no link within 10 min")),
        ];
        for (end, want) in cases {
            let shown = format!("{end:?}");
            let said = ended_words(Outcome::Layer(Ended { end, received: 0, sent: 0 }));
            assert_eq!(said.as_deref(), want, "{shown}");
        }
        assert_eq!(ended_words(Outcome::Plain(None)), None);
    }

    #[test]
    fn the_client_s_closed_line_goes_only_after_a_road_s_cause() {
        let closed = vec!["127.0.0.1:2299: the connection closed unexpectedly".to_string()];
        assert!(lines(closed.clone(), true).is_empty());
        assert_eq!(lines(closed.clone(), false), closed, "no cause said: the client's line stays");
        let piped = vec!["127.0.0.1:53370: broken pipe".to_string()];
        assert!(lines(piped, true).is_empty(), "macOS's words of the same end");
        let other = vec!["127.0.0.1:2299: the server did not answer with an SSH version line".to_string()];
        assert_eq!(lines(other.clone(), true), other, "another cause stays");
    }
}
