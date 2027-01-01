//! A command ID must survive the loss of the process that sent it.
//! A locked file still has an observer. An unlocked file with no matching
//! drain row is a command whose observer died before it recorded the end.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use crate::mux::engine::sent::{Left, Row};
use crate::mux::frame::good_id;
use podssh_ssh::warm::upstream::{Kind, Refused};
use tokio::runtime::Handle;

struct Mark {
    file: File,
    path: PathBuf,
    runtime: Handle,
}

impl Mark {
    fn clear(self) {
        self.runtime.clone().spawn_blocking(move || {
            let _ = std::fs::remove_file(self.path);
            drop(self.file);
        });
    }
}

pub(in crate::mux) struct Pending {
    mark: Mutex<Option<Mark>>,
    pub admitted: bool,
}

impl Pending {
    pub(in crate::mux) async fn new(dir: &Path, id: &str) -> Result<Self, Refused> {
        let dir = dir.to_owned();
        let path = dir.join(format!("{:016x}-{id}.cmd", rand::random::<u64>()));
        let runtime = Handle::current();
        let make = move || -> io::Result<Self> {
            match std::fs::create_dir(&dir) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                other => other?,
            }
            let file = OpenOptions::new().create_new(true).read(true).write(true).open(&path)?;
            let mark = Mark { file, path, runtime };
            if let Err(e) = mark.file.lock() {
                mark.clear();
                return Err(e);
            }
            Ok(Self { mark: Mutex::new(Some(mark)), admitted: false })
        };
        let why = |e: String| Refused::new("command_record", Kind::Retry, format!("cannot record command ID: {e}"));
        tokio::task::spawn_blocking(make)
            .await
            .map_err(|e| why(e.to_string()))?
            .map_err(|e| why(super::place::said(&e)))
    }

    pub(in crate::mux) fn over(&self) {
        if let Some(mark) = self.mark.lock().unwrap_or_else(PoisonError::into_inner).take() {
            mark.clear();
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.admitted {
            self.over();
        }
    }
}

/// Return the files that this report accounts for. The caller removes them
/// only after committing the report to the stop mark.
pub(super) fn collect(dir: &Path, left: &mut Left) -> io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut known = HashMap::<String, usize>::new();
    for row in &left.rows {
        *known.entry(row.id.clone()).or_default() += 1;
    }
    let mut reported = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let id = name
            .to_str()
            .and_then(|s| s.strip_suffix(".cmd")?.split_once('-'))
            .map(|(_, id)| id)
            .filter(|id| good_id(id));
        let Some(id) = id.filter(|_| entry.file_type().is_ok_and(|kind| kind.is_file())) else {
            left.unnamed = left.unnamed.saturating_add(1);
            continue;
        };
        let path = entry.path();
        if let Some(n) = known.get_mut(id).filter(|n| **n > 0) {
            *n -= 1;
            reported.push(path);
            continue;
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK | libc::O_NOFOLLOW);
        let file = match options.open(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            file => file?,
        };
        match file.try_lock() {
            Err(std::fs::TryLockError::WouldBlock) => continue,
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
            Ok(()) => {}
        }
        // Its observer may just have removed the name and released the lock.
        if path.try_exists()? {
            let age = file.metadata()?.modified().ok().and_then(|then| SystemTime::now().duration_since(then).ok());
            left.rows.push(Row::unknown(id, age.unwrap_or_default()));
            reported.push(path);
        }
    }
    Ok(reported)
}
