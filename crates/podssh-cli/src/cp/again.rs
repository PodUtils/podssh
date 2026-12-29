//! The far temporary file of a copy up that goes on (T-136), as
//! `resume::local_temp` is the one here of a copy down.

use podssh_ssh::sftp::{FileAttributes, FileHandle, OpenFlags, Sftp};
use podssh_ssh::Log;

use super::resume::{self, Progress};

/// The temporary file that `progress` names, open, when it holds the bytes
/// below its offset and the source of `len` bytes has as many; else it goes,
/// and the copy starts over. With `holes` it may be shorter, as a hole at its
/// end is no byte of it. With `new` the server decides the mode of the file.
pub(super) async fn far_temp(
    sftp: &Sftp,
    progress: &Progress,
    len: u64,
    holes: bool,
    new: bool,
    log: &Log,
) -> Option<(String, FileHandle)> {
    let temp = progress.temp.clone()?;
    let far = sftp.stat(&temp).await.ok().and_then(|a| a.size);
    // One that broke before its first byte can be open to others still, and
    // its mode is not known: another takes its place (T-1387).
    let unknown = new && progress.new_mode.is_none();
    let fits = progress.offset <= len
        && far.is_some_and(|size| holes || size >= progress.offset)
        && !(unknown && progress.is_empty());
    // With holes the size becomes the offset: a hole at the end counts,
    // and what a write past it left goes, so the next hole reads as zeros.
    let size = FileAttributes { size: Some(progress.offset), ..FileAttributes::default() };
    if fits && (!holes || sftp.setstat(&temp, size).await.is_ok()) {
        if unknown {
            log.verbose(&format!("{temp}: the mode of a new file there is not known, so it stays as it is"));
        }
        return sftp.open_file(&temp, OpenFlags::WRITE, FileAttributes::default()).await.ok().map(|f| (temp, f));
    }
    if resume::is_temp(&temp) {
        let _ = sftp.remove(&temp).await;
    }
    None
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::super::bits::{self, NewFiles};
    use super::*;

    /// Against podssh's own SFTP server, which starts requests side by side:
    /// the mode learned is that of a file made there, its first file is
    /// private, and the second open asks nothing. A part with no byte whose
    /// mode nobody knows goes, as others may have it open; each other stays.
    #[tokio::test]
    async fn the_mode_of_a_new_file_is_learned_and_an_open_part_goes() {
        let dir = std::env::temp_dir().join(format!("podssh-again-{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let mode = |name: &str| std::fs::metadata(dir.join(name)).unwrap().permissions().mode() & 0o777;
        std::fs::write(dir.join("own"), b"").unwrap();
        let (near, far) = tokio::io::duplex(1 << 20);
        let (input, output) = tokio::io::split(far);
        let limit = podssh_ssh::server::sftp::CALL_LIMIT;
        tokio::spawn(podssh_ssh::server::sftp::serve(input, output, dir.clone(), limit));
        let sftp = Sftp::over(near, podssh_ssh::sftp::Limits::default()).await.unwrap();
        let (log, new, flags) =
            (Log::new(podssh_ssh::LogLevel::Quiet), NewFiles::default(), OpenFlags::CREATE | OpenFlags::WRITE);
        for name in ["first", "second"] {
            let (_, bits) = bits::open(&sftp, name, flags, Some(&new), &log).await.unwrap();
            assert_eq!((bits, mode(name)), (Some(mode("own")), 0o600), "{name}");
        }
        let (_, bits) = bits::open(&sftp, "third", flags, None, &log).await.unwrap();
        assert_eq!((bits, mode("third")), (None, 0o600));

        let temp = ".f.podssh-0123456789abcdef.part";
        for (offset, new_mode, new, stays) in [
            (0, None, true, false),
            (0, Some(0o644), true, true),
            (0, None, false, true),
            (3, None, true, true),
            (4, Some(0o644), true, false),
        ] {
            std::fs::write(dir.join(temp), b"abc").unwrap();
            let mut progress = Progress::default();
            (progress.temp, progress.offset, progress.new_mode) = (Some(temp.into()), offset, new_mode);
            let kept = far_temp(&sftp, &progress, 9, false, new, &log).await.is_some();
            assert_eq!((kept, dir.join(temp).exists()), (stays, stays), "{offset} {new_mode:?} {new}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
