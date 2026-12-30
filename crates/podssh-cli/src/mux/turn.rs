//! One start of a host's mux at a time (T-1132). The master makes its
//! socket before it connects, and serves it only once connected: a second
//! `start` in that window found the socket taken, and its bind refused with
//! 255, where the manual promises one line and 0. So each `start` takes
//! `KEY.lock` beside the socket for its whole start, the connection and the
//! host's file included; the next one waits for it, then finds the mux that
//! runs. The holder removes the file before it lets the lock go, and a lock
//! of a file that is no longer named is tried again, so no file stays and
//! two starts never hold two files of one name. A lock that cannot be had
//! at all (a file system that takes none) lets the start go on as before.
//!
//! On Windows (T-1182) the same turn guards the named pipe's start: the
//! daemon makes the pipe's first instance but serves it only once connected,
//! so a second start's `Check` got no answer and its own daemon failed with
//! 69. `LockFileEx` takes the place of `flock(2)`. The file stays there: a
//! file removed while a waiter opens it could let two starts both hold a turn.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pod_core::lock::{FileLock, Mode};

use crate::detach::lock::still_named;
use crate::node_install::lock::{try_hold, Tried};

/// How long a start waits for another start of the same host: its login
/// can wait at a prompt, and its connection at a relay's failover.
pub const WAIT: Duration = Duration::from_secs(120);
const STEP: Duration = Duration::from_millis(50);

/// The turn of this start, held until it drops.
pub struct Held {
    path: PathBuf,
    // Dropped after `drop` removes the file: the lock goes last.
    _lock: FileLock,
}

impl Drop for Held {
    fn drop(&mut self) {
        // Windows: see the head of this file; the file is kept.
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.path);
        #[cfg(not(unix))]
        let _ = &self.path;
    }
}

/// What a wait for the turn came to.
pub enum Turn {
    /// This start's turn.
    Held(Held),
    /// Another start held it for [`WAIT`]: its pid, when its file says one.
    Busy(Option<u32>),
    /// No lock can be had here; the start goes on with none, and why.
    Unlocked(String),
}

/// The lock's path beside the socket `socket`.
pub fn path_of(socket: &Path) -> PathBuf {
    socket.with_extension("lock")
}

/// Whether a start of the mux whose socket is `socket` goes on just now: one
/// that is there may still fail. The shared lock of this look keeps no other
/// look out.
pub fn is_taken(socket: &Path) -> bool {
    let path = path_of(socket);
    path.exists() && matches!(FileLock::try_lock_existing(&path, Mode::Shared), Ok(None))
}

/// Wait at most `bound` for the turn of the mux whose socket is `socket`.
pub fn take(socket: &Path, bound: Duration) -> Turn {
    let path = path_of(socket);
    let until = Instant::now() + bound;
    loop {
        match try_hold(&path) {
            Ok(Tried::Held(lock)) if still_named(&lock, &path) => return Turn::Held(Held { path, _lock: lock }),
            // The holder removed its file meanwhile: the next try makes it again.
            Ok(Tried::Held(_)) => {}
            Ok(Tried::Taken(pid)) if Instant::now() >= until => return Turn::Busy(pid),
            Ok(Tried::Taken(_)) => {}
            Err(why) => return Turn::Unlocked(why),
        }
        std::thread::sleep(STEP);
    }
}

/// The turn of the start of `host`, whose socket (on Windows, the place that
/// stands for it) is `socket`; `None` where no lock can be had, said at `-v`.
/// Another start that holds it past `bound` ends this one with 75 and a
/// line: it may wait at a prompt.
pub fn wait(
    host: &str,
    socket: &Path,
    bound: Duration,
    verbose: bool,
    err: &mut dyn Write,
) -> Result<Option<Held>, i32> {
    let lock = path_of(socket);
    match take(socket, bound) {
        Turn::Held(held) => Ok(Some(held)),
        Turn::Busy(pid) => {
            let by = pid.map_or_else(String::new, |pid| format!(" (pid {pid})"));
            let _ = writeln!(
                err,
                "podssh mux: another start of {host}{by} still holds {} after {} s, and may wait at a prompt; \
                 run podssh mux start {host} again once it ends",
                lock.display(),
                bound.as_secs()
            );
            Err(crate::exitmap::sysexits::EX_TEMPFAIL)
        }
        Turn::Unlocked(why) => {
            if verbose {
                let _ = writeln!(err, "podssh mux: {}: {why}; this start waits for no other", lock.display());
            }
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second take waits while the first holds, gets `Busy` at its bound
    /// with the holder's pid, and gets the turn once the first drops; no
    /// file stays after the last.
    #[test]
    fn a_second_start_waits_for_the_first_and_no_file_stays() {
        let dir = std::env::temp_dir().join(format!("podssh-mux-turn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("example.org.sock");
        assert_eq!(path_of(&socket), dir.join("example.org.lock"));
        let Turn::Held(first) = take(&socket, Duration::ZERO) else { panic!("the first take") };
        // flock(2) and LockFileEx exclude a second open file of one process too.
        match take(&socket, Duration::from_millis(200)) {
            // Windows locks the file's first byte, so another handle reads no pid.
            Turn::Busy(pid) => assert!(cfg!(windows) || pid == Some(std::process::id()), "pid {pid:?}"),
            Turn::Held(_) => panic!("two turns at once"),
            Turn::Unlocked(why) => panic!("no lock here: {why}"),
        }
        let waiter = {
            let socket = socket.clone();
            std::thread::spawn(move || matches!(take(&socket, Duration::from_secs(10)), Turn::Held(_)))
        };
        std::thread::sleep(Duration::from_millis(150));
        drop(first);
        assert!(waiter.join().unwrap(), "the waiter got no turn after the first let go");
        #[cfg(unix)]
        assert!(!path_of(&socket).exists(), "the lock's file stayed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Three starts at once (T-1182, the shape of the process test of Unix,
    /// `starts_at_once_give_one_master_and_each_gives_0`): each takes the
    /// turn, looks for a daemon that a start before it made ready, and only
    /// else starts one, so one daemon starts and the others find it. Runs on
    /// Windows too, where `LockFileEx` is the lock.
    #[test]
    fn starts_at_once_start_one_daemon_and_the_others_find_it() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let dir = std::env::temp_dir().join(format!("podssh-mux-turns-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("example.org.pipe");
        let ready = Arc::new(AtomicUsize::new(0));
        let started = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..3)
            .map(|_| {
                let (socket, ready, started) = (socket.clone(), ready.clone(), started.clone());
                std::thread::spawn(move || {
                    let Turn::Held(_held) = take(&socket, Duration::from_secs(20)) else { return false };
                    if ready.load(Ordering::SeqCst) == 0 {
                        // The daemon's connection takes a while before it serves.
                        std::thread::sleep(Duration::from_millis(150));
                        started.fetch_add(1, Ordering::SeqCst);
                        ready.store(1, Ordering::SeqCst);
                    }
                    true
                })
            })
            .collect();
        for thread in threads {
            assert!(thread.join().unwrap(), "a start got no turn");
        }
        assert_eq!(started.load(Ordering::SeqCst), 1, "more than one daemon started");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
