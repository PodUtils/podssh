//! The parts of a copy that both roads share: what a file done and a failure
//! are, the temporary name beside the destination, the digests compared,
//! and the rename onto the destination; and the copy within one server by
//! `copy-data`. The SFTP road's up and down are in [`super::bysftp`].
//!
//! **The destination's name never holds a file that was not verified.** The
//! bytes go to `.NAME.podssh-RANDOM.part` in the destination's directory,
//! created anew with mode 0600; after the digests agree, the file gets the
//! source's permission bits, and what `-p` and `--owner` keep (T-146,
//! [`super::meta`]), and is renamed onto the destination, at once where the
//! server has `posix-rename@openssh.com`. A failure before its first byte
//! removes the temporary file; a later one that cut the copy (a broken link, a
//! spent session, a signal) keeps it for the same command, and another (a
//! source that changed, a full disk, unequal digests) removes it (T-1291).

use std::path::{Path, PathBuf};

use podssh_ssh::sftp::{FileAttributes, OpenFlags, Sftp, SftpError};
use podssh_ssh::{Connection, Log};

use super::clobber::{self, Seen, Skip};
use super::delta::Delta;
use super::digest::{self, Sum};
use super::in_place;
use super::meta::{self, Stamp};
use super::pipe::Shape;
use crate::exitmap::Fault;

/// One file copied and verified, or moved; or left out, as `--no-clobber`
/// and `--update` ask (T-473).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Done {
    pub source: String,
    pub destination: String,
    pub bytes: u64,
    /// The SHA-256 of what was sent; none for a move that the server made
    /// by a rename, as no byte moved.
    pub sum: Option<Sum>,
    /// How the far digest was taken: a tool's name, "read again", or
    /// "rename".
    pub verified_by: String,
    /// An existing destination was removed before the rename: the server has
    /// no `posix-rename@openssh.com`.
    pub not_atomic: bool,
    /// For `mv`: whether the source is gone. `None` for `cp`.
    pub removed: Option<bool>,
    /// With `--delta` (T-470): the blocks that went, or why the whole file
    /// went. `None` without the flag.
    pub delta: Option<Delta>,
    /// With `--backup` (T-473): the name that holds the old file.
    pub backup: Option<String>,
    /// Why no byte went: the destination stays, as `--no-clobber` or
    /// `--update` asks; the run counts it as a skip.
    pub skipped: Option<Skip>,
    /// The bytes of `bytes` that an earlier run had sent: a copy that went
    /// on from its temporary file did not move them now (T-823).
    pub kept: u64,
}

/// What a failure leaves the copy able to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cause {
    /// An answer: a status of the server, a local error, a refusal.
    #[default]
    Answer,
    /// The connection broke under the step: a new one can continue the copy
    /// (T-136).
    Broke,
    /// The relay session is near its limits: a new one goes on at once
    /// (T-137).
    Spent,
    /// The digests differ.
    Digests,
}

/// A failure, and the fault that sets the exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub fault: Fault,
    pub message: String,
    pub cause: Cause,
}

impl Failed {
    /// A failure that is an answer, in the system's words without Rust's
    /// `(os error N)` (T-929).
    pub fn new(fault: Fault, message: String) -> Failed {
        Failed { fault, message: super::words::plain(&message), cause: Cause::Answer }
    }
}

fn failed(fault: Fault, message: String) -> Failed {
    Failed::new(fault, message)
}

/// The source changed while it was read: its size or its time of change
/// moved, or it held more than at the start. A copy stops there: one that
/// read on would not end while the source grows (T-267).
pub(super) fn changed(source: &str) -> Failed {
    failed(Fault::NoInput, format!("{source}: the file changed while it was read"))
}

/// Which side a failure is on: a source that cannot be read, or a
/// destination that cannot be written.
#[derive(Clone, Copy)]
pub(crate) enum Side {
    Source,
    Destination,
}

/// The failure of an SFTP step: a status on a path names the side; a step
/// with no answer, or a session that broke, is a fault of the session.
pub(crate) fn from_sftp(e: SftpError, side: Side) -> Failed {
    let fault = match (&e, side) {
        (SftpError::Status { .. }, Side::Source) => Fault::NoInput,
        (SftpError::Status { .. }, Side::Destination) => Fault::CantCreate,
        (SftpError::NoSftp, _) => Fault::RelayUnreachable,
        _ => Fault::SessionFault,
    };
    // No reply, or a closed channel: the connection broke, and a new one
    // can go on.
    let cause = match e {
        SftpError::Closed(_) | SftpError::Timeout { .. } => Cause::Broke,
        _ => Cause::Answer,
    };
    Failed { fault, message: podssh_ws::text::said(&e), cause }
}

/// The failure of a write of the file `target` on the server: the step
/// names an offset alone, so the line names the file. A server's generic
/// failure of a write is most often a full disk (OpenSSH's sftp-server has
/// no code for ENOSPC), said as a likely cause, not as a fact.
pub(crate) fn write_failed(target: &str, e: SftpError) -> Failed {
    let generic = matches!(&e, SftpError::Status { code, .. } if *code == GENERIC_FAILURE);
    let mut failed = from_sftp(e, Side::Destination);
    failed.message = format!("{target}: {}", failed.message);
    if generic {
        failed.message.push_str("; the server's disk may be full");
    }
    failed
}

/// `SSH_FX_FAILURE`, a status that names no cause.
const GENERIC_FAILURE: u32 = 4;

/// The line of a destination `target` whose temporary file in `dir` could
/// not be made: the destination, and the directory where that is the cause,
/// never the hidden name of the temporary file alone (T-828).
pub(crate) fn not_made(target: &str, dir: &str, missing_dir: bool, why: &str) -> String {
    let dir = if dir.is_empty() { "." } else { dir };
    match missing_dir {
        true => format!("{target}: no such directory: {dir}"),
        false => format!("{target}: cannot be written in {dir}: {why}"),
    }
}

/// Whether the words of a failed write say that a directory is missing: a
/// server's status, or a shell's (dash and bash say it apart).
pub(crate) fn says_no_directory(why: &str) -> bool {
    let why = why.to_ascii_lowercase();
    why.contains("no such file") || why.contains("directory nonexistent") || why.contains("not found")
}

/// Whether `dir` (empty: the login directory) is a directory on the server:
/// then a "no such file" of a write in it is the file system's refusal of
/// the name, as /proc gives it, and no missing directory (T-1039).
pub(crate) async fn is_far_dir(sftp: &Sftp, dir: &str) -> bool {
    let dir = if dir.is_empty() { "." } else { dir };
    sftp.stat(dir).await.is_ok_and(|attrs| attrs.is_dir())
}

/// [`is_far_dir`] here.
pub(crate) fn is_local_dir(dir: &str) -> bool {
    Path::new(if dir.is_empty() { "." } else { dir }).is_dir()
}

/// `.NAME.podssh-RANDOM.part`: hidden, unique, and named for what it holds.
pub(super) fn temp_name(name: &str) -> String {
    format!(".{name}.podssh-{:016x}.part", rand::random::<u64>())
}

/// The far digest: by podssh's own request when the server lists it
/// (T-150), else by a command when the server can, else by a second read.
pub(crate) async fn far_digest(
    handle: &Connection,
    sftp: &Sftp,
    path: &str,
    size: u64,
    side: Side,
) -> Result<(Sum, String), Failed> {
    if let Some(sum) = digest::by_request(sftp, path, size).await {
        return Ok((sum, digest::BY_REQUEST.to_string()));
    }
    if let Ok(absolute) = sftp.realpath(path).await {
        if let Some(found) = digest::by_command(handle, &absolute, size).await {
            return Ok(found);
        }
    }
    let sum = digest::by_reading(sftp, path, size).await.map_err(|e| from_sftp(e, side))?;
    Ok((sum, digest::READ_AGAIN.to_string()))
}

/// Compare the digests; a difference names both.
pub(super) fn compare(sent: &Sum, far: &Sum, how: &str, what: &str) -> Result<(), Failed> {
    if sent == far {
        return Ok(());
    }
    let message = format!(
        "{what}: the digests differ: SHA-256 {} sent, {} on the far side ({how}); the destination was not changed",
        digest::hex(sent),
        digest::hex(far)
    );
    Err(Failed { fault: Fault::SessionFault, message, cause: Cause::Digests })
}

/// Where a file named `name` goes on the server, for the destination
/// `dest`: into it when it is a directory (or is empty, the login
/// directory), else onto it.
pub(super) async fn remote_target(sftp: &Sftp, dest: &str, name: &str, many: bool) -> Result<String, Failed> {
    if dest.is_empty() {
        return Ok(name.to_string());
    }
    if dest.ends_with('/') {
        return Ok(format!("{dest}{name}"));
    }
    match sftp.stat(dest).await {
        Ok(attrs) if attrs.is_dir() => Ok(format!("{dest}/{name}")),
        Ok(_) if many => Err(super::into::not_into(dest, false)),
        Ok(_) => Ok(dest.to_string()),
        Err(e) if e.is_missing() && !many => Ok(dest.to_string()),
        Err(e) if e.is_missing() => Err(super::into::not_into(dest, true)),
        Err(e) => Err(from_sftp(e, Side::Destination)),
    }
}

/// `path` split into its directory, with its last `/`, and its name.
pub(crate) fn split_remote(path: &str) -> (&str, &str) {
    match path.rfind('/') {
        Some(i) => (&path[..=i], &path[i + 1..]),
        None => ("", path),
    }
}

/// The permission bits of a local file, for its copy.
pub(super) fn local_mode(meta: &std::fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o777
    }
    #[cfg(not(unix))]
    {
        if meta.permissions().readonly() {
            0o444
        } else {
            0o644
        }
    }
}

/// Rename the verified file onto its name. Without
/// `posix-rename@openssh.com` the rename of version 3 refuses an existing
/// name: it is removed first, which is said. Whether it was.
pub(super) async fn rename_onto(sftp: &Sftp, temp: &str, target: &str, log: &Log) -> Result<bool, Failed> {
    rename_raw(sftp, temp, target, log).await.map_err(|e| from_sftp(e, Side::Destination))
}

/// [`rename_onto`] with the server's own error, for `mv` to read its code.
pub(super) async fn rename_raw(sftp: &Sftp, from: &str, target: &str, log: &Log) -> Result<bool, SftpError> {
    let first = match sftp.rename(from, target).await {
        Ok(()) => return Ok(false),
        Err(e) => e,
    };
    if sftp.has("posix-rename@openssh.com") || sftp.stat(target).await.is_err() {
        return Err(first);
    }
    log.info(&format!(
        "{target}: the server has no posix-rename, so the old file is removed first; the replace is not atomic"
    ));
    sftp.remove(target).await?;
    sftp.rename(from, target).await?;
    Ok(true)
}

/// Copy `source` to `dest` on one server with `copy-data`: no byte comes
/// through here, and both digests are taken there. With `--inplace`, into
/// the destination itself (T-147).
pub async fn within(
    sftp: &Sftp,
    handle: &Connection,
    source: &str,
    dest: &str,
    shape: Shape,
    log: &Log,
) -> Result<Done, Failed> {
    let (keep, inplace) = (shape.keep, shape.inplace);
    let attrs = sftp.stat(source).await.map_err(|e| from_sftp(e, Side::Source))?;
    if !attrs.is_regular() {
        return Err(failed(Fault::NoInput, format!("{source}: not a regular file; podssh cp copies files")));
    }
    let size = attrs.size.unwrap_or(0);
    let (_, name) = split_remote(source.trim_end_matches('/'));
    let target = remote_target(sftp, dest, name, false).await?;
    // A device or a FIFO there: never a rename over it (T-1038).
    if let Some(kind) = sftp.stat(&target).await.ok().as_ref().and_then(super::special::far) {
        return Err(super::special::not_within(&target, kind.what()));
    }
    let (dir, leaf) = split_remote(&target);
    let temp = if inplace { target.clone() } else { format!("{dir}{}", temp_name(leaf)) };
    if inplace {
        in_place::check_far(sftp, &target).await?;
    }
    // --no-clobber and --update look first (T-473).
    if let Some(kept) =
        clobber::before_far(sftp, source, &target, Seen::of_far(&attrs), shape.clobber, false, log).await?
    {
        return Ok(kept);
    }
    let from = sftp
        .open_file(source, OpenFlags::READ, FileAttributes::default())
        .await
        .map_err(|e| from_sftp(e, Side::Source))?;
    let new = FileAttributes { permissions: Some(0o600), ..FileAttributes::default() };
    let flags = OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE;
    let opened = match inplace {
        true => in_place::open_far(sftp, &target).await,
        false => sftp.open_file(&temp, flags, new).await.map_err(|e| from_sftp(e, Side::Destination)),
    };
    let to = match opened {
        Ok(to) => to,
        Err(failed) => {
            let _ = sftp.close(&from).await;
            return Err(failed);
        }
    };
    log.verbose(&format!("{source}: copy-data to {temp} on the server"));
    let copied = async {
        // A copy on the server's disk: 60 s, and 1 s more for each 16 MiB.
        let limit = podssh_ssh::sftp::DATA_WAIT + std::time::Duration::from_secs(size / (16 << 20));
        sftp.copy_data(&from, &to, limit).await.map_err(|e| from_sftp(e, Side::Destination))?;
        sftp.close(&to).await.map_err(|e| from_sftp(e, Side::Destination))?;
        if inplace {
            // The old bytes past the new end go.
            let cut = FileAttributes { size: Some(size), ..FileAttributes::default() };
            sftp.setstat(&temp, cut).await.map_err(|e| from_sftp(e, Side::Destination))?;
        }
        let (sum, how) = far_digest(handle, sftp, source, size, Side::Source).await?;
        let (copy, _) = far_digest(handle, sftp, &temp, size, Side::Destination).await?;
        compare(&sum, &copy, &how, source)?;
        let stamp = Stamp::of_far(&attrs, 0o777);
        meta::set_far(sftp, &temp, &stamp, keep, log).await?;
        let mut placed = clobber::Placed::default();
        if !inplace {
            placed = clobber::place_far(sftp, &temp, &target, shape.clobber, log).await?;
        }
        // A name that came during the copy stays as it is (T-473).
        if let Some(skip) = placed.skipped {
            return Ok(clobber::skipped(source, &target, skip));
        }
        if !inplace {
            meta::times_after_rename(sftp, &target, &stamp, keep).await;
        }
        Ok(Done {
            source: source.into(),
            destination: target.clone(),
            bytes: size,
            sum: Some(sum),
            verified_by: how,
            not_atomic: placed.not_atomic,
            backup: placed.backup,
            ..Done::default()
        })
    }
    .await;
    let _ = sftp.close(&from).await;
    if copied.is_err() {
        let _ = sftp.close(&to).await;
        if inplace {
            return copied.map_err(|f| in_place::damaged(f, &target));
        }
        let _ = sftp.remove(&temp).await;
    }
    copied
}

/// Where a file named `name` goes here, for the destination `dest`.
pub(super) fn local_target(dest: &str, name: &str, many: bool) -> Result<PathBuf, Failed> {
    let path = PathBuf::from(dest);
    // `DIR/` names a directory, there or not: a missing one is then said as
    // missing, never the rename's "Not a directory" (T-1224).
    let slash = dest.ends_with('/') || (cfg!(windows) && dest.ends_with('\\'));
    if path.is_dir() || slash {
        return Ok(path.join(name));
    }
    if many {
        return Err(super::into::not_into(dest, !path.exists()));
    }
    Ok(path)
}

/// A new local file, readable by its owner only.
pub(super) fn create_private(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_path_splits_at_its_last_slash() {
        assert_eq!(split_remote("/srv/a/b.txt"), ("/srv/a/", "b.txt"));
        assert_eq!(split_remote("b.txt"), ("", "b.txt"));
        assert_eq!(split_remote("dir/"), ("dir/", ""));
    }

    /// One table (T-1224): a directory, and each name with a trailing `/`,
    /// there or not, take the file under its name; a name without one is
    /// the file itself.
    #[test]
    fn a_local_destination_with_a_slash_is_a_directory() {
        let dir = std::env::temp_dir().join(format!("podssh-target-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(dir.join("there")).unwrap();
        let at = |name: &str| format!("{}/{name}", dir.display());
        for (dest, want) in [
            (at("there"), dir.join("there").join("f")),
            (at("there/"), dir.join("there/").join("f")),
            (at("nodir/"), dir.join("nodir/").join("f")),
            (at("nodir"), dir.join("nodir")),
        ] {
            assert_eq!(local_target(&dest, "f", false).expect("a target"), want, "{dest}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_temporary_name_is_hidden_and_unique() {
        let (a, b) = (temp_name("x.bin"), temp_name("x.bin"));
        assert!(a.starts_with(".x.bin.podssh-") && a.ends_with(".part"), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn a_status_names_its_side_and_the_rest_is_the_session() {
        let missing = SftpError::Status { what: "stat a".into(), code: 2, message: String::new() };
        assert_eq!(from_sftp(missing.clone(), Side::Source).fault, Fault::NoInput);
        assert_eq!(from_sftp(missing, Side::Destination).fault, Fault::CantCreate);
        assert_eq!(from_sftp(SftpError::Closed("gone".into()), Side::Source).fault, Fault::SessionFault);
        assert_eq!(from_sftp(SftpError::NoSftp, Side::Destination).fault, Fault::RelayUnreachable);
    }

    /// A failed write names its file; a generic failure adds the likely
    /// cause, and another status does not.
    #[test]
    fn a_failed_write_names_its_file() {
        let status = |code: u32, message: &str| SftpError::Status {
            what: "write at 1044480".into(),
            code,
            message: message.into(),
        };
        for (e, want) in [
            (
                status(4, "Failure"),
                "far/a.bin: write at 1044480: the server could not do it (the server says: Failure); the server's \
                 disk may be full",
            ),
            (status(3, ""), "far/a.bin: write at 1044480: permission denied"),
        ] {
            let failed = write_failed("far/a.bin", e);
            assert_eq!((failed.fault, failed.message.as_str()), (Fault::CantCreate, want));
        }
    }

    /// A "no such file" of a write names a missing directory only where the
    /// directory is missing; in one that is there (/proc) the line is the
    /// refusal, with the system's words (T-1039).
    #[test]
    fn no_such_file_in_a_directory_that_is_there_is_its_refusal() {
        let here = std::env::temp_dir().display().to_string();
        for (dir, there) in [(here.as_str(), true), ("", true), ("/no/such/podssh-dir/", false)] {
            assert_eq!(is_local_dir(dir), there, "{dir:?}");
            let why = "No such file or directory";
            let line = not_made("/x/qa12", dir, says_no_directory(why) && !there, why);
            let shown = if dir.is_empty() { "." } else { dir };
            let want = match there {
                true => format!("/x/qa12: cannot be written in {shown}: {why}"),
                false => format!("/x/qa12: no such directory: {shown}"),
            };
            assert_eq!(line, want);
        }
    }
}
