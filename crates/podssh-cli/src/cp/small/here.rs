//! The bytes of a small file onto a local name (T-1309), as `resume` and
//! `bysftp::down` do it for one file: a new private temporary file, synced and
//! read back, then the stamp and the rename. The disk works on a thread of its
//! own, so that the next files come meanwhile.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use podssh_ssh::Log;

use super::super::digest;
use super::super::meta::{self, Keep, Stamp};
use super::super::{special, transfer};
use super::fetch::Fetched;
use super::Not;

/// Gives the time of change of the new file, in nanoseconds.
pub(in crate::cp) async fn store(
    target: PathBuf,
    temp: PathBuf,
    got: Fetched,
    stamp: Stamp,
    keep: Keep,
    left_before: bool,
    log: &Log,
) -> Result<Option<u128>, Not> {
    if target.is_dir() {
        return Err(Not::Directory);
    }
    if special::local(&target).is_some() {
        return Err(Not::plain("what has its name is no regular file"));
    }
    let at = temp.clone();
    let wrote = tokio::task::spawn_blocking(move || write(&at, &got, left_before)).await;
    let placed = match wrote {
        Ok(Ok(true)) => meta::set_local(&temp, &stamp, keep, log)
            .map_err(|f| Not::Plain(f.message))
            .and_then(|()| std::fs::rename(&temp, &target).map_err(Not::plain)),
        Ok(Ok(false)) => Err(Not::plain("the disk gave back other bytes")),
        Ok(Err(e)) => Err(Not::plain(e)),
        Err(e) => Err(Not::plain(e)),
    };
    if let Err(not) = placed {
        let _ = std::fs::remove_file(&temp);
        return Err(not);
    }
    Ok(modified(&target))
}

/// The time of change of the local `path`, in nanoseconds.
pub(in crate::cp) fn modified(path: &Path) -> Option<u128> {
    let time = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_nanos())
}

/// Whether the disk holds the bytes that came.
fn write(temp: &Path, got: &Fetched, left_before: bool) -> std::io::Result<bool> {
    if left_before {
        let _ = std::fs::remove_file(temp);
    }
    let mut file = transfer::create_private(temp)?;
    file.write_all(&got.data)?;
    file.sync_all()?;
    drop(file);
    Ok(digest::of_file(temp)? == got.sum)
}
