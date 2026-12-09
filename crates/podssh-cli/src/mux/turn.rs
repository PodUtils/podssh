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

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pod_core::lock::FileLock;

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
        let _ = std::fs::remove_file(&self.path);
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
        // flock(2) excludes a second open file of one process too.
        match take(&socket, Duration::from_millis(200)) {
            Turn::Busy(pid) => assert_eq!(pid, Some(std::process::id())),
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
        assert!(!path_of(&socket).exists(), "the lock's file stayed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
