//! One small file onto a far name in three round trips (T-1309): the
//! temporary file opened, with a look at the name; then its bytes, the sync,
//! its mode, its digest and its close, all sent together, as a server takes the
//! requests on one open file in their order; then the rename.

use podssh_ssh::sftp::{sums, FileAttributes, FileHandle, OpenFlags, Sftp, SftpError};
use podssh_ssh::Log;
use sha2::{Digest, Sha256};

use super::super::bits::{self, NewFiles};
use super::super::digest::{self, Sum};
use super::super::meta::{self, Keep, Stamp};
use super::super::transfer::{self, Side};
use super::Not;

/// What goes, and where.
pub(in crate::cp) struct Goes<'a> {
    pub data: &'a [u8],
    /// The source's stamp; with no mode the server's own is kept (T-1387).
    pub stamp: Stamp,
    pub target: &'a str,
    pub temp: String,
    /// An earlier run may have left the temporary file: it goes first.
    pub left_before: bool,
}

/// What came of it: how the far side was checked, and its time of change.
pub(in crate::cp) struct Stored {
    pub sum: Sum,
    pub how: &'static str,
    pub not_atomic: bool,
    pub mtime: Option<u32>,
}

/// Close what is open, and remove the temporary file that this copy made.
async fn undo(sftp: &Sftp, file: &FileHandle, temp: &str) {
    let _ = tokio::join!(sftp.close(file), sftp.remove(temp));
}

/// Store `goes`; `same` says whether the source is still what was read.
pub(in crate::cp) async fn store(
    sftp: &Sftp,
    new: &NewFiles,
    goes: &Goes<'_>,
    keep: Keep,
    same: impl Fn() -> bool,
    log: &Log,
) -> Result<Stored, Not> {
    let far = |e: SftpError| Not::of(e, Side::Destination);
    let flags = OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE | OpenFlags::READ;
    let learn = goes.stamp.mode.is_none().then_some(new);
    // Behind a key that waits for its echo (T-661).
    podssh_ssh::pace::turn().await;
    let (there, opened) = tokio::join!(sftp.stat(goes.target), bits::open(sftp, &goes.temp, flags, learn, log));
    let opened = match opened {
        Err(SftpError::Status { .. }) if goes.left_before => {
            sftp.remove(&goes.temp).await.map_err(far)?;
            bits::open(sftp, &goes.temp, flags, learn, log).await
        }
        opened => opened,
    };
    let (file, new_mode) = opened.map_err(far)?;
    let there = match there {
        Ok(attrs) if attrs.is_regular() => Some(attrs),
        Ok(attrs) if attrs.is_dir() => {
            undo(sftp, &file, &goes.temp).await;
            return Err(Not::Directory);
        }
        Err(e) if e.is_missing() => None,
        odd => {
            undo(sftp, &file, &goes.temp).await;
            return Err(odd.map_or_else(far, |_| Not::plain("what has its name is no regular file")));
        }
    };
    let mut stamp = goes.stamp;
    if stamp.mode.is_none() {
        stamp.mode = there.map_or(new_mode, |attrs| bits::said(attrs.permissions));
    }
    let (_, rest) = meta::plan(&stamp, keep);
    let sum: Sum = Sha256::digest(goes.data).into();
    let (written, back) = send(sftp, &file, goes.data, rest).await;
    let (how, mtime) = match written {
        Ok((got, how, mtime)) if got == sum && same() => (how, mtime),
        // Another digest, or a source that changed: the other road copies it
        // again, and says so if it stays.
        Ok(_) => {
            let _ = sftp.remove(&goes.temp).await;
            return Err(Not::plain("the digests differ, or the source changed"));
        }
        Err(e) => {
            let not = far(e);
            if matches!(not, Not::Plain(_)) {
                match back {
                    true => drop(sftp.remove(&goes.temp).await),
                    false => undo(sftp, &file, &goes.temp).await,
                }
            }
            return Err(not);
        }
    };
    let not_atomic = match transfer::rename_raw(sftp, &goes.temp, goes.target, log).await {
        Ok(not_atomic) => not_atomic,
        Err(e) => {
            let not = far(e);
            if matches!(not, Not::Plain(_)) {
                let _ = sftp.remove(&goes.temp).await;
            }
            return Err(not);
        }
    };
    meta::times_after_rename(sftp, goes.target, &stamp, keep).await;
    Ok(Stored { sum, how, not_atomic, mtime })
}

/// The bytes, the sync, the mode, the look, the digest and the close, sent
/// together: the digest that the server holds, how it was taken, the file's
/// time of change; and whether the file is closed.
type Written = (Result<(Sum, &'static str, Option<u32>), SftpError>, bool);

async fn send(sftp: &Sftp, file: &FileHandle, data: &[u8], rest: FileAttributes) -> Written {
    let own = sftp.has(sums::SHA256);
    let set = async {
        match rest.permissions.is_none() && rest.mtime.is_none() {
            true => Ok(()),
            false => sftp.fsetstat(file, rest).await,
        }
    };
    // One byte more than went would show a file that grew (T-267).
    let held = async {
        if own {
            let reply = sftp.sums(file, 0, data.len() as u64 + 1, 0).await?;
            return Ok(reply.and_then(|r| r.sums.first().copied()).unwrap_or_default());
        }
        let back = sftp.read(file, 0, data.len() as u32 + 1).await?;
        Ok::<Sum, SftpError>(Sha256::digest(back.unwrap_or_default()).into())
    };
    let (wrote, synced, set, held, look, closed) =
        tokio::join!(sftp.write(file, 0, data), sftp.fsync(file), set, held, sftp.fstat(file), sftp.close(file));
    let shut = closed.is_ok();
    let all = || {
        wrote?;
        synced?;
        set?;
        let sum = held?;
        closed?;
        let how = if own { digest::BY_REQUEST } else { digest::READ_AGAIN };
        Ok((sum, how, look.ok().and_then(|attrs| attrs.mtime)))
    };
    (all(), shut)
}
