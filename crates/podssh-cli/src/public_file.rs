//! The one reader of each file that a user names and that holds nothing
//! secret (T-1235): a net's document and its signature, a policy, a
//! relay's document, a certificate and its key, a list of excludes. Each
//! once read with no bound and an open that waits: `net take /dev/zero`
//! read until the kernel killed the process, and a FIFO with no writer hung
//! the run. pod-core's reader opens with no wait, refuses a file that is
//! not a regular one at once and stops at the caller's bound; this module
//! gives its failures in podssh's words. A secret file has its own reader,
//! `secret_file`, which checks the owner and the mode as well.

use std::io::{Error, ErrorKind};
use std::path::Path;

/// The bytes of `path`, at most `most`. The error keeps its kind, so that
/// each caller maps it to its documented exit code: `NotFound` and
/// `PermissionDenied` of the open, `InvalidInput` for a file that is not a
/// regular one (a directory, a FIFO, a device), `FileTooLarge` past `most`.
pub fn read_public(path: &Path, most: u64) -> std::io::Result<Vec<u8>> {
    pod_core::files::read_public(path, most)
}

/// [`read_public`] of a text file: bytes that are not UTF-8 are
/// `InvalidData`.
pub fn read_public_text(path: &Path, most: u64) -> std::io::Result<String> {
    pod_core::files::read_public_text(path, most)
}

/// `path` opened with no wait, and refused at once when it is not a
/// regular file, for a reader that streams it (a recording, an audit log)
/// or checks its owner on the open file before [`read_open_public`]. A
/// FIFO with no writer once held such a read for ever (T-1239).
pub fn open_public(path: &Path) -> std::io::Result<(std::fs::File, std::fs::Metadata)> {
    pod_core::files::open_public(path)
}

/// The bytes of a file that [`open_public`] gave with its metadata, at
/// most `most`: `FileTooLarge` past it, also when it grows during the read.
pub fn read_open_public(file: &std::fs::File, meta: &std::fs::Metadata, most: u64) -> std::io::Result<Vec<u8>> {
    pod_core::files::read_up_to(file, meta, most)
}

/// Whether `e` refused a file past its bound: a caller says that as a file
/// that is no document of its kind, not as one that cannot be read.
pub fn too_large(e: &Error) -> bool {
    e.kind() == ErrorKind::FileTooLarge
}

/// Why [`read_public`] of `path` failed, with no path in it (the caller puts
/// the flag and the path in front): the kind of a file that is not a
/// regular one, "no such file", the bound, or the system's words of the
/// rest with no `(os error N)`.
pub fn public_said(path: &Path, e: &Error) -> String {
    match e.kind() {
        ErrorKind::NotFound => podssh_ws::text::file_said(path, e),
        ErrorKind::FileTooLarge => podssh_ws::text::said(e),
        // Windows refuses the open of a directory as a denied access: the
        // kind of the path says what it is on both.
        _ => kind_said(path).unwrap_or_else(|| podssh_ws::text::said(e)),
    }
}

/// The words of a path that is there and is not a regular file, read from
/// its metadata alone: no open, so no wait.
fn kind_said(path: &Path) -> Option<String> {
    let kind = std::fs::metadata(path).ok()?.file_type();
    if kind.is_dir() {
        return Some("a directory, not a file: name a file".to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if kind.is_fifo() {
            return Some("a pipe (FIFO), not a regular file: podssh does not wait for a writer; name a file".into());
        }
        if kind.is_char_device() || kind.is_block_device() {
            return Some("a device, not a regular file: name a file".to_string());
        }
        if kind.is_socket() {
            return Some("a socket, not a regular file: name a file".to_string());
        }
    }
    None
}

#[cfg(all(test, unix))]
#[path = "public_file_tests.rs"]
mod tests;
