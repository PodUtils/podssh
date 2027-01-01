//! The permission bits that a copy gives a file or a directory, beside the
//! source's own (T-1373, T-1387): what was there keeps its bits, as with `cp`
//! and `scp`, and a host with no such bits makes up none. A new file from
//! there then gets what the server gives one by itself, by its umask or the
//! default ACL of the directory, which podssh reads from the first new file
//! and never guesses: a guess of 0644 opened keys to others.

use std::collections::BTreeMap;
use std::fs::Metadata;
use std::sync::{Arc, Mutex};

use podssh_ssh::sftp::{FileAttributes, FileHandle, OpenFlags, Sftp, SftpError};
use podssh_ssh::Log;

use super::meta::{Keep, Stamp};
use super::transfer;

impl Stamp {
    /// What a copy gives a directory that was there before it: its times and
    /// its owner as asked, and its permission bits with `-p` alone, as `cp` and
    /// `scp` do. The target can be a home directory, whose bits sshd judges.
    pub fn for_present(self, keep: Keep) -> Stamp {
        Stamp { mode: self.mode.filter(|_| keep.times), ..self }
    }

    /// The bits that a new directory is made with: the source's, and its
    /// owner's right to fill it.
    pub fn while_filled(&self) -> Option<u32> {
        self.mode.map(|mode| mode & 0o777 | 0o700)
    }
}

/// Whether a file of this host has permission bits of its own. Windows has
/// none, so a copy from there over a file leaves that file its own: a key of
/// 0600 stays private. A build for tests can play such a host.
pub fn own_bits() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os(crate::mux::home::names_tests::NO_FILE_MODES).is_some() {
        return false;
    }
    cfg!(unix)
}

/// The permission bits of a local file or directory, for its copy.
pub(super) fn of_local(meta: &Metadata) -> Option<u32> {
    #[cfg(unix)]
    let bits = Some(std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777);
    #[cfg(not(unix))]
    let bits = {
        let _ = meta;
        None
    };
    bits.filter(|_| own_bits())
}

/// The bits that the server gives a new file by itself, by the directory, as
/// one connection learned them; `None` where it told none, or refuses to set
/// one: a file is then left as its open made it.
#[derive(Debug, Clone, Default)]
pub struct NewFiles(Arc<Mutex<BTreeMap<String, Learned>>>);

type Learned = Arc<tokio::sync::Mutex<Option<Option<u32>>>>;

/// The permission bits that a server told of a file. One that knows none can
/// say 0, which would shut the file to its owner too: it told none.
pub(super) fn said(permissions: Option<u32>) -> Option<u32> {
    permissions.map(|bits| bits & 0o7777).filter(|bits| *bits != 0)
}

/// Open the far file `path` for the bytes of a copy: a new one is private
/// until its end. With `learn` it is a new file whose own bits the server
/// decides, and they come back: known in this connection, else read from this
/// file, which is opened with no mode and made private before its first byte.
/// The two requests go together: one round trip more, once for a directory.
pub async fn open(
    sftp: &Sftp,
    path: &str,
    flags: OpenFlags,
    learn: Option<&NewFiles>,
    log: &Log,
) -> Result<(FileHandle, Option<u32>), SftpError> {
    let private = || FileAttributes { permissions: Some(0o600), ..FileAttributes::default() };
    let (dir, _) = transfer::split_remote(path);
    let Some(new) = learn else {
        return Ok((sftp.open_file(path, flags, private()).await?, None));
    };
    // Only the first open needs to learn the mode. Other directories need
    // not wait for this one, and a cancelled open leaves no stale answer.
    let learned = new.0.lock().unwrap().entry(dir.to_owned()).or_default().clone();
    let mut guard = learned.lock().await;
    if let Some(bits) = *guard {
        drop(guard);
        return Ok((sftp.open_file(path, flags, private()).await?, bits));
    }
    let file = sftp.open_file(path, flags, FileAttributes::default()).await?;
    // A server takes the requests on one file in their order.
    let (told, shut) = tokio::join!(sftp.fstat(&file), sftp.fsetstat(&file, private()));
    let shown = if dir.is_empty() { "." } else { dir };
    let bits = match (told, shut) {
        // Only an answer of the server says what it can do.
        (Err(e), _) | (_, Err(e)) if !matches!(e, SftpError::Status { .. }) => return Err(e),
        (_, Err(_)) => {
            log.verbose(&format!(
                "{shown}: the server refuses to set a mode, so this new file keeps what the server gave it, and each \
                 later one there is made 0600 and stays so"
            ));
            None
        }
        (told, Ok(())) => match told.ok().and_then(|far| said(far.permissions)).map(|bits| bits & 0o777) {
            Some(bits) => {
                log.verbose(&format!("{shown}: the server gives a new file the mode {bits:04o}"));
                Some(bits)
            }
            None => {
                log.verbose(&format!("{shown}: the server told no mode of a new file, so one there stays 0600"));
                None
            }
        },
    };
    *guard = Some(bits);
    Ok((file, bits))
}

/// The bits that the far file ends with, into `stamp`: those `asked` before
/// all, then the source's own, then those of the file that the copy takes the
/// place of, then `new`, those of a new file. With none, the file stays as it
/// is. With `inplace` the name holds the copy itself, private if it is new.
pub async fn of_target(
    sftp: &Sftp,
    target: &str,
    stamp: &mut Stamp,
    asked: Option<u32>,
    new: Option<u32>,
    inplace: bool,
) {
    if asked.is_some() || own_bits() {
        stamp.mode = asked.or(stamp.mode);
        return;
    }
    stamp.mode = match (inplace, new) {
        (true, Some(new)) => Some(new),
        _ => match sftp.stat(target).await {
            Ok(there) => said(there.permissions).filter(|_| there.is_regular()),
            Err(_) => new,
        },
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of this host gets no made-up bits: from Windows it was
    /// 0644 at the far side, which nobody can enter.
    #[test]
    fn a_directory_s_bits_are_its_own_or_none() {
        let dir = std::fs::metadata(std::env::temp_dir()).unwrap();
        let stamp = Stamp::of_local(&dir);
        assert_eq!(stamp.mode.is_some(), cfg!(unix));
        assert!(stamp.mode.is_none_or(|mode| mode & 0o100 != 0), "{stamp:?}");
        let keep = |times| Keep { times, owner: false, sparse: false };
        let odd = Stamp { mode: Some(0o2550), mtime: Some(1), ..Stamp::default() };
        assert_eq!((odd.while_filled(), Stamp::default().while_filled()), (Some(0o750), None));
        assert_eq!((odd.for_present(keep(false)).mode, odd.for_present(keep(true)).mode), (None, Some(0o2550)));
        assert_eq!(odd.for_present(keep(false)).mtime, Some(1));
    }
}
