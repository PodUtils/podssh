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
            let since = *quiet.get_or_insert(asked);
            if answers.is_none() {
                return;
            }
            // The silence of the outer one is none of its own: in the moment in
            // which that one is back, this one had no time to answer.
            if outer.last_heard().elapsed() >= OUTER {
                quiet = None;
            } else if since.elapsed() >= GONE && outer.last_heard() > since {
                return ssh.end();
            }
        }
        drop(ssh);
        tokio::time::sleep(ASK_EVERY).await;
    }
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
