//! One reader of each file that holds a secret (T-1081): a token, a lease,
//! a credential, a shared secret, a file of share links with their
//! passwords. A token in a file that others can read is no secret, and a
//! link lets whoever can change it point the read at another file. So the
//! file is read only when it is a regular file of this user, closed to the
//! others (on Unix, `mode & 0o077 == 0`), whose last name is no symbolic
//! link, and, on Unix, that no other name links to (`st_nlink == 1`): a
//! hard link, made from a directory that others can write, gives another
//! private file of the user a second name. The directories above the last
//! name are not checked, as OpenSSH does not check those of a key: a link
//! among them, or one that others can change, is the user's own setting.
//!
//! The check and the read are on one open file, never on the name twice: on
//! Unix the open itself refuses a link at the last name (`O_NOFOLLOW`), and
//! the owner, the mode and the count of names come from the open file
//! (`fstat`). On Windows the
//! open takes the link itself (`FILE_FLAG_OPEN_REPARSE_POINT`), whose handle
//! says that it is one, and the owner and the access list come from the
//! handle, as OpenSSH for Windows reads a key (`pod_core::files::closed`).
//!
//! Each refusal is one line that names the file and the cause, never a byte
//! of the file; the caller adds the flag or the variable that named it, and
//! refuses with [`EXIT`]. pod-core's `read_private` follows a link that the
//! user gives; this reader does not, and podcrates is asked for it, so that
//! the two become one.

use std::io::Read;
use std::path::Path;

use zeroize::Zeroize;

use crate::exitmap::sysexits;

// The reader of a file that holds nothing secret sits beside this one, as
// the crate's root has no room for another module.
#[path = "public_file.rs"]
mod public_file;
pub use public_file::{open_public, public_said, read_open_public, read_public, read_public_text, too_large};

/// The most bytes of a secret file: a token, a lease or a list of share
/// links fits many times over.
pub const MOST: u64 = 64 * 1024;

/// The exit of a run whose secret file is refused: a setting that names a
/// file that podssh cannot use (`EX_CONFIG`).
pub const EXIT: i32 = sysexits::EX_CONFIG;

/// Where a secret file's path came from, as its refusal names it: the flag
/// when the command line gave the path, else the variable that did
/// (T-1108), so that a value of `PODSSH_VIA_AUTH_FILE` is never said as
/// `--via-auth-file`.
pub fn source<'a>(flag: &'a str, variable: &'a str, from_flag: bool) -> &'a str {
    if from_flag {
        flag
    } else {
        variable
    }
}

/// The one form of the line of a secret file refused (T-1108): its source,
/// a colon, and why, which names the file once at its start, as each
/// refusal of [`read`] does. A refusal of what the file holds, which names
/// no file, is `SOURCE FILE: why` instead.
pub fn refused(source: &str, why: &str) -> String {
    format!("{source}: {why}")
}

/// The text of the secret file at `path`, at most [`MOST`] bytes; or the
/// one line of why not.
pub fn read(path: &Path) -> Result<String, String> {
    read_up_to(path, MOST)
}

/// [`read`] of a file that may hold `most` bytes.
pub fn read_up_to(path: &Path, most: u64) -> Result<String, String> {
    let shown = path.display();
    let file = open(path).map_err(|e| not_opened(path, &e))?;
    let meta = file.metadata().map_err(|e| format!("{shown}: {}", podssh_ws::text::said(&e)))?;
    if meta.file_type().is_symlink() {
        return Err(link(path));
    }
    if !meta.is_file() {
        return Err(format!("{shown} is not a regular file, and a secret file is one"));
    }
    private(path, &file, &meta)?;
    if meta.len() > most {
        return Err(format!("{shown} holds more than {} KiB, more than a secret file holds", most >> 10));
    }
    let mut bytes = Vec::new();
    // One byte past the most: a file that grew after the check is refused too.
    let got = (&file).take(most + 1).read_to_end(&mut bytes);
    if let Err(e) = got {
        bytes.zeroize();
        return Err(format!("{shown}: {}", podssh_ws::text::said(&e)));
    }
    if bytes.len() as u64 > most {
        bytes.zeroize();
        return Err(format!("{shown} holds more than {} KiB, more than a secret file holds", most >> 10));
    }
    String::from_utf8(bytes).map_err(|e| {
        e.into_bytes().zeroize();
        format!("{shown} is not text (UTF-8), so it holds no secret that podssh reads")
    })
}

/// The words of a link refused.
fn link(path: &Path) -> String {
    format!(
        "{} is a symbolic link, and a secret file is read only at its own path: name the file itself",
        path.display()
    )
}

/// Why the open failed: a link (the open refuses one, `ELOOP` on Linux and
/// macOS, `EMLINK` on FreeBSD), a missing file, or the system's words. The
/// look at the name after the open only picks the words: the refusal came
/// from the open.
fn not_opened(path: &Path, e: &std::io::Error) -> String {
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return link(path);
    }
    format!("{}: {}", path.display(), podssh_ws::text::file_said(path, e))
}

/// The file at `path` opened to read, never through a link at its last
/// name; a FIFO does not hang the run (`O_NONBLOCK`, which a regular file's
/// read ignores), and a terminal does not become the run's (`O_NOCTTY`).
#[cfg(unix)]
fn open(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY).open(path)
}

/// The file at `path` opened to read; a link (a symbolic link or a
/// junction) is opened as itself, so that its handle says it is one.
#[cfg(windows)]
fn open(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

/// Elsewhere, the name is looked at first: the best that such a system
/// allows.
#[cfg(not(any(unix, windows)))]
fn open(path: &Path) -> std::io::Result<std::fs::File> {
    if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "a symbolic link"));
    }
    std::fs::File::open(path)
}

/// Whether the open file is this user's and closed to each other user: on
/// Unix its owner, its mode and its one name, said exactly.
#[cfg(unix)]
fn private(path: &Path, _file: &std::fs::File, meta: &std::fs::Metadata) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let shown = path.display();
    // SAFETY: geteuid has no preconditions and cannot fail.
    let me = unsafe { libc::geteuid() };
    if meta.uid() != me {
        return Err(format!(
            "{shown} belongs to the uid {}, not to this user (uid {me}), and a secret file is the user's own",
            meta.uid()
        ));
    }
    let mode = meta.mode() & 0o7777;
    if mode & 0o077 != 0 {
        return Err(format!(
            "{shown} has the mode {mode:04o}, so others can read it or change it; make it private (chmod 600 {shown})"
        ));
    }
    // A hard link shows nothing at the name; the count of names does.
    if meta.nlink() > 1 {
        return Err(format!(
            "{shown} has {} names (a hard link), so another name may be the file that is read; copy it to a file of \
             its own",
            meta.nlink()
        ));
    }
    Ok(())
}

/// On Windows the owner and the access list of the handle, as OpenSSH for
/// Windows reads a key: you, SYSTEM and the Administrators alone. The count
/// of a file's names is not read: the standard library gives it only on
/// nightly.
#[cfg(windows)]
fn private(path: &Path, file: &std::fs::File, _meta: &std::fs::Metadata) -> Result<(), String> {
    pod_core::files::closed(path, file, pod_core::files::Others::NoAccess)
}

#[cfg(not(any(unix, windows)))]
fn private(_path: &Path, _file: &std::fs::File, _meta: &std::fs::Metadata) -> Result<(), String> {
    Ok(())
}
