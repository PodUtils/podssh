//! What looks after the inner connections: each is asked whether it still
//! answers, and after a quiet time those that nobody uses end.

use std::sync::Weak;
use std::time::Duration;

use tokio::time::Instant;

use super::super::link::ssh::SshConn;
use super::super::link::Conn;
use super::super::pool::{Ssh, WarmConn};
use super::QUIET;

/// How often an inner connection is asked, and how long it may take: the
/// server's process of one can stand still alone.
const ASK_EVERY: Duration = Duration::from_secs(10);
const ASK_LIMIT: Duration = Duration::from_secs(5);
/// One that gives no answer for so long, while the outer one does, is gone.
const GONE: Duration = Duration::from_secs(30);
/// The outer one that heard nothing for this long is silent itself: it is asked
/// each 10 s.
const OUTER: Duration = Duration::from_secs(13);

/// Until the inner connection ends. One that does not answer gets no new
/// work; what it has goes on, as the server's process can be only slow, until
/// it is [`GONE`]: then its commands hear that their connection is lost.
pub(super) async fn watch_inner(outer: Weak<WarmConn>, inner: Weak<SshConn>) {
    let mut quiet: Option<Instant> = None;
    loop {
        let Some(ssh) = inner.upgrade() else { return };
        let asked = Instant::now();
        let answers = tokio::select! {
            _ = ssh.closed() => None,
            answer = tokio::time::timeout(ASK_LIMIT, ssh.probe()) => Some(matches!(answer, Ok(Ok(_)))),
        };
        if answers == Some(true) {
            quiet = None;
        } else {
            let Some(outer) = outer.upgrade() else { return };
            outer.inners.leave(&Ssh(ssh.clone()));
            if answers.is_none() {
                return;
            }
            quiet = if outer.away().is_some() {
                None
            } else if outer.resumes() {
                silent(quiet, asked, outer.last_heard(), Instant::now())
            } else {
                Some(quiet.unwrap_or(asked))
            };
            if quiet.is_some_and(|since| since.elapsed() >= GONE && outer.last_heard() > since) {
                return ssh.end();
            }
        }
        drop(ssh);
        tokio::time::sleep(ASK_EVERY).await;
    }
}

/// Since when an inner connection is silent by itself, after the question of
/// `asked` had no answer: not while the outer one, `heard` last, is silent
/// too. Else it would be gone in the moment in which that one is back.
fn silent(before: Option<Instant>, asked: Instant, heard: Instant, now: Instant) -> Option<Instant> {
    (now.saturating_duration_since(heard) < OUTER).then_some(before.unwrap_or(asked))
}

/// After the busy time: the usual number of sessions ahead, and no inner
/// connection that nobody uses.
pub(super) async fn calm(conn: Weak<WarmConn>) {
    loop {
        let at = {
            let Some(conn) = conn.upgrade() else { return };
            let at = conn.inners.lock().busy.map(|at| at + QUIET);
            at.unwrap_or_else(Instant::now)
        };
        tokio::time::sleep_until(at).await;
        let Some(conn) = conn.upgrade() else { return };
        let ended = {
            let mut list = conn.inners.lock();
            if list.over {
                return;
            }
            if list.busy.is_some_and(|busy| Instant::now() < busy + QUIET) {
                continue;
            }
            let (ended, up) = std::mem::take(&mut list.up)
                .into_iter()
                .partition::<Vec<_>, _>(|inner| inner.sessions.end_unused("it was quiet for long"));
            list.raised = 0;
            // One with a command stays for one more quiet time.
            list.busy = (!up.is_empty()).then(Instant::now);
            list.up = up;
            let last = list.busy.is_none();
            (ended, last, list.up.clone())
        };
        let (ended, last, up) = ended;
        ended.iter().for_each(|inner| inner.ssh.0.end());
        conn.sessions.set_ahead(conn.inners.ahead);
        up.iter().for_each(|inner| inner.sessions.set_ahead(conn.inners.ahead));
        if last {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The road of the outer connection is away for five minutes: the inner
    /// one has its whole time after that, and with an outer one that answers
    /// all the time it counts from its first question.
    #[test]
    fn the_silence_of_the_outer_connection_is_none_of_the_inner_one() {
        let begin = Instant::now();
        let at = |seconds| begin + Duration::from_secs(seconds);
        for (away, since) in [(300, 300), (0, 0)] {
            let mut quiet = None;
            for asked in (0..=300).step_by(15) {
                let heard = if asked < away { at(0) } else { at(asked + 4) };
                quiet = silent(quiet, at(asked), heard, at(asked + 5));
            }
            assert_eq!(quiet, Some(at(since)), "away for {away} s");
        }
    }
}
