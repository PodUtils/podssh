//! The lock of a side file (T-828): one holder for each name, and no empty
//! lock file left in the cache once its copy lets it go (T-1129).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use pod_core::lock::{FileLock, Mode};

/// The lock of a side file. Its file goes at the release, while the lock is
/// still held, so that no empty lock file stays in the cache (T-1129); a
/// holder that took the lock of a file gone so checks its name again.
#[derive(Debug)]
pub(in crate::cp) struct SideLock(FileLock);

impl SideLock {
    /// Its file goes while it is ours: once removed, the name may be the
    /// file of another run, which stays. Windows removes no open file.
    pub(in crate::cp) fn unlink(&self) {
        if still_named(&self.0) {
            let _ = std::fs::remove_file(self.0.path());
        }
    }
}

impl Drop for SideLock {
    fn drop(&mut self) {
        // Before the field's own drop, which unlocks.
        self.unlink();
    }
}

/// Whether the lock's open file is still the one at its path: a lock taken
/// on a file that its last holder removed guards no name.
#[cfg(unix)]
pub(super) fn still_named(lock: &FileLock) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (lock.file().metadata(), std::fs::symlink_metadata(lock.path())) {
        (Ok(open), Ok(named)) => open.dev() == named.dev() && open.ino() == named.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
pub(super) fn still_named(_: &FileLock) -> bool {
    true
}

/// The locks that this process holds, by their file: a second load of the
/// same side file in this process is the same run's, and shares its lock.
static HELD: Mutex<BTreeMap<PathBuf, Weak<SideLock>>> = Mutex::new(BTreeMap::new());

/// The lock of the side file `side` in the first of `dirs` that is there:
/// `None` while another holder has it; no lock where none can be taken,
/// and the copy then goes on as before.
pub(in crate::cp) fn held(dirs: &[PathBuf], side: &str) -> Option<Option<Arc<SideLock>>> {
    let Some(dir) = dirs.iter().find(|dir| dir.is_dir()) else { return Some(None) };
    let path = dir.join(format!("{side}.lock"));
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    held.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = held.get(&path).and_then(Weak::upgrade) {
        return Some(Some(lock));
    }
    // A file removed between our open and our lock: open it again, a few
    // times; past them, another run holds the name.
    for _ in 0..3 {
        match FileLock::try_lock(&path, Mode::Exclusive) {
            Ok(Some(lock)) if still_named(&lock) => {
                let lock = Arc::new(SideLock(lock));
                held.insert(path, Arc::downgrade(&lock));
                return Some(Some(lock));
            }
            Ok(Some(_)) => continue,
            Ok(None) => return None,
            Err(_) => return Some(None),
        }
    }
    None
}
