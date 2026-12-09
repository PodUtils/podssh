//! The lock of a session's socket, `PATH.lock` (T-392, T-1225).

use std::path::PathBuf;

use pod_core::lock::FileLock;

use crate::node_install::lock::{try_hold, Tried};

/// Tries to hold a lock file that another daemon removed under this one.
const TRIES: u32 = 4;

/// The held lock of a socket's file. The daemon that ends removes the file
/// while it still holds it (T-1225), so that none stays per session.
pub(super) struct Held {
    lock: FileLock,
    path: PathBuf,
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the lock {}", self.path.display())
    }
}

impl Drop for Held {
    // The fields drop after this: the lock is held to the removal.
    fn drop(&mut self) {
        if named(&self.lock, &self.path) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Whether `path` still names the file that `lock` holds. A start that
/// opened the file before its holder removed it would lock a file with no
/// name, beside one that made a new file: each start checks this once it
/// holds, and tries again where it fails. Only where a held file can go.
fn named(lock: &FileLock, path: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (lock.file().metadata(), std::fs::symlink_metadata(path)) {
            (Ok(held), Ok(at)) => held.dev() == at.dev() && held.ino() == at.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (lock, path);
        false
    }
}

/// The lock of a socket's file, `PATH.lock`, which the daemon holds for its
/// life (T-392): two starts of one name could both find the path free, and
/// the second, whose bind failed, would remove the first's socket, so that
/// its session answered nobody. Another daemon's lock is a refusal (69); a
/// lock that cannot be had lets the daemon go on as before. An abstract
/// name of Linux and a named pipe of Windows have no file: their bind
/// alone decides. On Unix the daemon removes the file as it ends; elsewhere
/// the file stays, and the next start takes it again.
pub(super) fn socket_lock(path: &str) -> Result<Option<Held>, String> {
    if path.starts_with('@') || path.starts_with(r"\\.\pipe\") {
        return Ok(None);
    }
    let lock = PathBuf::from(format!("{path}.lock"));
    for _ in 0..TRIES {
        match try_hold(&lock) {
            Ok(Tried::Held(file)) if cfg!(not(unix)) || named(&file, &lock) => {
                return Ok(Some(Held { lock: file, path: lock }));
            }
            // Its holder removed it between the open and the lock.
            Ok(Tried::Held(_)) => {}
            Ok(Tried::Taken(pid)) => {
                return Err(format!(
                    "{path}: another podssh session serves it{}, as it holds {}",
                    pid.map_or_else(String::new, |pid| format!(" (pid {pid})")),
                    lock.display()
                ));
            }
            Err(_) => return Ok(None),
        }
    }
    Err(format!("{path}: {} was removed under this start {TRIES} times; start it again", lock.display()))
}
