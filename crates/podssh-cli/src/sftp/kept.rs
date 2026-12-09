//! What a get or a put of `podssh sftp` keeps when it ends early (T-1131).
//!
//! **The record of `podssh cp`**: each file of a get or a put goes with a
//! side file of [`crate::cp::resume`], named by the server, its port, the
//! direction and both paths. The same command run again finds it, checks
//! that the source is still what it was (its size and time of change), and
//! goes on in the same part; else the stale part goes and the copy starts
//! over. The copy itself is cp's ([`crate::cp::bysftp`]); this module only
//! gives it the record, as `cp`'s attempts do.
//!
//! **A broken session ends its get or put** (T-1223): one session holds the
//! batch, and its line names the part and its record for `reget` or `reput`.
//!
//! **A signal ends the run as it ends cp's**: the first SIGINT or SIGTERM
//! (Ctrl-C on Windows) drops the command in flight, its part kept, and the
//! run says `interrupted` with each part and its record, then exits 130 (143 at SIGTERM); a
//! second signal ends podssh at once.

use std::future::Future;

use podssh_ssh::sftp::Sftp;

use crate::cp::resume::{self, Progress};
use crate::cp::transfer::{Cause, Failed};
use crate::ssh::resolve::Resolved;

/// The server that a session reached, as cp names it in a side file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Server {
    /// `user@host`.
    pub name: String,
    pub port: u16,
}

impl Server {
    /// The destination of the session's connection.
    pub(super) fn of(resolved: &Resolved) -> Server {
        let at = &resolved.options.destination;
        let user = at.user.as_deref().unwrap_or(&resolved.options.user);
        Server { name: format!("{user}@{}", at.host), port: at.port }
    }

    /// The side file's name of a copy: the direction is in it, so that a get
    /// and a put of the same two paths never share a record, nor one of cp.
    fn side(&self, verb: &str, source: &str, dest: &str) -> String {
        resume::side_name(&self.name, self.port, &format!("sftp {verb} {source}"), dest)
    }
}

/// The record of a get of `source` there into `dest` here: the one that an
/// earlier run left while the file there is as it was, else a new one, and
/// a stale record's part goes. A file that cannot be looked at gets no
/// record: the copy's own look says why it fails.
pub(super) async fn for_get(sftp: &Sftp, server: &Server, source: &str, dest: &str) -> Progress {
    let Ok(now) = resume::far_over(sftp, source).await else { return Progress::default() };
    let (progress, stale) = Progress::load(server.side("get", source, dest), now.key());
    // Only a name that podssh made goes, never a file of the user's.
    if let Some(stale) = stale.filter(|t| resume::is_temp(t)) {
        let _ = std::fs::remove_file(stale);
    }
    progress
}

/// The record of a put of `source` here to `dest` there, as [`for_get`].
pub(super) async fn for_put(sftp: &Sftp, server: &Server, source: &str, dest: &str) -> Progress {
    let Ok(now) = resume::local(source) else { return Progress::default() };
    let (progress, stale) = Progress::load(server.side("put", source, dest), now.key());
    if let Some(stale) = stale.filter(|t| resume::is_temp(t)) {
        let _ = sftp.remove(&stale).await;
    }
    progress
}

/// After a get, done or failed: a record whose part holds no byte goes, and
/// the part here with it, as cp's attempts do (T-930); one that holds bytes
/// stays for the same command.
pub(super) fn after_get(progress: &mut Progress) {
    if let Some(temp) = progress.drop_unstarted().filter(|t| resume::is_temp(t)) {
        let _ = std::fs::remove_file(temp);
    }
}

/// After a put, as [`after_get`], the part there.
pub(super) async fn after_put(sftp: &Sftp, progress: &mut Progress) {
    if let Some(temp) = progress.drop_unstarted().filter(|t| resume::is_temp(t)) {
        let _ = sftp.remove(&temp).await;
    }
}

/// A get or a put whose session broke (T-1223): `sftp` holds one session for
/// its batch and takes no new connection, as `cp` does. Its line says so, and
/// names the part and its record that `again` (`reget`, `reput`) goes on from.
pub(super) fn broke(mut failed: Failed, progress: &Progress, again: &str) -> Failed {
    if matches!(failed.cause, Cause::Broke | Cause::Spent) {
        failed.message = no_new_connection(&failed.message, progress.part(), again);
    }
    failed
}

/// The words of [`broke`].
fn no_new_connection(message: &str, part: Option<(String, String)>, again: &str) -> String {
    match part {
        Some(part) => {
            let kept = crate::cp::words::kept(&[part]);
            format!("{message}; podssh sftp takes no new connection{kept}; {again} goes on from it too")
        }
        None => format!("{message}; podssh sftp takes no new connection"),
    }
}

/// `run`, or the exit of the signal that came first: 130 at SIGINT, 143 at
/// SIGTERM, as cp gives them; then a second signal ends podssh at once.
pub(super) async fn unless_interrupted<T>(run: impl Future<Output = T>) -> Result<T, i32> {
    // On the heap: the session's future is large, and Windows gives the
    // main thread 1 MiB of stack, as for cp's run.
    let run = Box::pin(run);
    tokio::select! {
        done = run => Ok(done),
        code = crate::cp::signalled() => {
            tokio::spawn(async {
                std::process::exit(crate::cp::signalled().await);
            });
            Err(code)
        }
    }
}

/// The end of a line of a run that ended early: each part in flight with
/// its record, as cp names them, or nothing.
pub(super) fn parts() -> String {
    crate::cp::words::kept(&resume::each_current())
}

/// The words of a run that a signal ended, with its exit `code`: SIGTERM
/// is named, as cp names it.
pub(super) fn interrupted(code: i32) -> String {
    let by = if code == crate::cp::EXIT_TERMINATED { " by SIGTERM" } else { "" };
    format!("interrupted{by}{}", parts())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One table (T-1223): the line of a broken session says that no new
    /// connection comes, and names the part and its record when one stays.
    #[test]
    fn a_broken_session_names_its_part_and_the_command_again() {
        let part = Some((".big.podssh-0123456789abcdef.part".to_string(), "c/podssh-cp-1.resume".to_string()));
        for (part, again, said) in [
            (part.clone(), "reput", "; the partial copy stays at .big.podssh-0123456789abcdef.part"),
            (part, "reget", "(its record: c/podssh-cp-1.resume); reget goes on from it too"),
            (None, "reput", "the server closed the SFTP session; podssh sftp takes no new connection"),
        ] {
            let line = no_new_connection("the server closed the SFTP session", part, again);
            assert!(line.contains(said), "{line}");
            assert!(line.contains("takes no new connection"), "{line}");
        }
        // An answer of the server is no break: its line stays as it is.
        let answer = Failed::new(crate::exitmap::Fault::NoInput, "f: no such file".into());
        assert_eq!(broke(answer.clone(), &Progress::default(), "reget"), answer);
    }

    /// The direction and the paths each name a record of their own; the
    /// same command, the same record.
    #[test]
    fn each_direction_and_each_pair_of_paths_has_its_own_record() {
        let server = Server { name: "u@h".into(), port: 22 };
        let get = server.side("get", "/far/a", "/here/a");
        assert_eq!(get, server.side("get", "/far/a", "/here/a"), "the same command finds it");
        let others = [
            server.side("put", "/far/a", "/here/a"),
            server.side("get", "/far/b", "/here/a"),
            server.side("get", "/far/a", "/here/b"),
            Server { port: 2222, ..server.clone() }.side("get", "/far/a", "/here/a"),
            resume::side_name("u@h", 22, "/far/a", "/here/a"),
        ];
        for other in others {
            assert_ne!(get, other);
        }
        assert!(get.starts_with("podssh-cp-") && get.ends_with(".resume"), "{get}");
    }
}
