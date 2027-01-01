//! Two files beside the lock of the mux of one host. `KEY.stopped`: somebody
//! stopped it, so nothing but a `start` by hand brings it back. `KEY.failed`:
//! why the last start for a client of stock ssh failed, for those that waited
//! for that same start and must not each dial again. Mode 0600, in a directory
//! of this user alone.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::home::place::{mark, read, remove, replace};

pub(super) struct Beside {
    stopped: PathBuf,
    failed: PathBuf,
}

/// A start that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Failure {
    /// Which start it was.
    id: String,
    pub code: i32,
    pub line: String,
}

impl Beside {
    /// The files beside `place`, the path that the lock stands beside.
    pub(super) fn of(place: &Path) -> Beside {
        Beside { stopped: place.with_extension("stopped"), failed: place.with_extension("failed") }
    }

    pub(super) fn stop(&self) -> std::io::Result<()> {
        mark(&self.stopped)
    }

    pub(super) fn is_stopped(&self) -> bool {
        !matches!(std::fs::symlink_metadata(&self.stopped), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    }

    /// An automatic start cannot revoke a stop that arrived while it waited.
    pub(super) fn ready(&self) -> bool {
        remove(&self.failed);
        !self.is_stopped()
    }

    /// Somebody starts it, or it serves: neither file says anything any more.
    pub(super) fn forget(&self) {
        for file in [&self.stopped, &self.failed] {
            if file.exists() {
                remove(file);
            }
        }
    }

    pub(super) fn failed(&self) -> Option<Failure> {
        let value: Value = serde_json::from_str(&read(&self.failed).ok()??).ok()?;
        let code = i32::try_from(value["code"].as_i64()?).ok()?;
        Some(Failure { id: value["id"].as_str()?.into(), code, line: value["line"].as_str()?.into() })
    }

    /// Keep the end of a start for those that wait for it. Where the disk
    /// takes no file, each of them starts by itself.
    pub(super) fn keep_failure(&self, code: i32, line: &str) {
        let id = format!("{:016x}", rand::random::<u64>());
        let _ = replace(&self.failed, json!({"id": id, "code": code, "line": line}).to_string().as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_after_stop_preserves_the_mark() {
        let dir = std::env::temp_dir().join(format!("podssh-beside-{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let beside = Beside::of(&dir.join("box.sock"));
        beside.stop().unwrap();
        assert!(!beside.ready());
        assert!(beside.is_stopped());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
