//! Whether the directory of a home was deleted under what runs in it: nobody
//! reaches such a mux any more, and it would keep its logins for ever. The
//! process keeps the directory open and asks the system about that one, not
//! about the path: a home that was moved, or whose path leads nowhere for a
//! moment, is no deleted one, and an error is no answer.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// How often it is looked at.
const LOOK: Duration = Duration::from_secs(30);

/// The directory of a home, as this process found it at its start.
#[derive(Clone)]
pub struct Kept(Option<Arc<Dir>>);

impl Kept {
    pub fn of(dir: &Path) -> Kept {
        Kept(Dir::open(dir).map(Arc::new))
    }

    /// Resolves once the directory is deleted. A disk that does not answer
    /// holds a thread of its own, and nothing else.
    pub async fn deleted(&self) {
        let Some(dir) = &self.0 else { return std::future::pending().await };
        loop {
            tokio::time::sleep(LOOK).await;
            let dir = dir.clone();
            if tokio::task::spawn_blocking(move || dir.is_deleted()).await.unwrap_or(false) {
                return;
            }
        }
    }
}

#[cfg(unix)]
struct Dir(std::fs::File);

#[cfg(unix)]
impl Dir {
    fn open(dir: &Path) -> Option<Dir> {
        std::fs::File::open(dir).ok().map(Dir)
    }

    fn is_deleted(&self) -> bool {
        use std::os::unix::fs::MetadataExt;
        // A directory has a link as long as it has a name, but on macOS.
        self.0.metadata().is_ok_and(|meta| meta.is_dir() && meta.nlink() == 0) || self.is_named_deleted()
    }

    /// Some file systems count no links of a directory; Linux says it beside.
    #[cfg(target_os = "linux")]
    fn is_named_deleted(&self) -> bool {
        use std::os::fd::AsRawFd;
        use std::os::unix::ffi::OsStrExt;
        let shown = std::fs::read_link(format!("/proc/self/fd/{}", self.0.as_raw_fd()));
        // One that is there under such a name is none.
        shown.is_ok_and(|path| {
            path.as_os_str().as_bytes().ends_with(b" (deleted)") && matches!(path.try_exists(), Ok(false))
        })
    }

    /// macOS keeps links of a deleted directory, and gives the path that the
    /// open one has now: nothing is there, or another one. Asked twice, as a
    /// directory can move between the two questions.
    #[cfg(target_os = "macos")]
    fn is_named_deleted(&self) -> bool {
        use std::os::unix::fs::MetadataExt;
        let gone = || {
            let Ok(own) = self.0.metadata() else { return false };
            let missing = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
            match self.path_now().and_then(std::fs::symlink_metadata) {
                Ok(there) => (there.dev(), there.ino()) != (own.dev(), own.ino()),
                Err(e) => missing(&e),
            }
        };
        gone() && gone()
    }

    #[cfg(target_os = "macos")]
    fn path_now(&self) -> std::io::Result<std::path::PathBuf> {
        use std::os::fd::AsRawFd;
        use std::os::unix::ffi::OsStringExt;
        let mut name = vec![0u8; libc::PATH_MAX as usize];
        // SAFETY: the file stays open, and F_GETPATH writes PATH_MAX bytes at
        // most, the last one a NUL.
        if unsafe { libc::fcntl(self.0.as_raw_fd(), libc::F_GETPATH, name.as_mut_ptr()) } == -1 {
            return Err(std::io::Error::last_os_error());
        }
        name.truncate(name.iter().position(|byte| *byte == 0).unwrap_or(0));
        Ok(std::ffi::OsString::from_vec(name).into())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn is_named_deleted(&self) -> bool {
        false
    }
}

/// Ask about the open directory itself. A path can disappear on a
/// disconnected drive or come to name a replacement directory.
#[cfg(windows)]
struct Dir(std::fs::File);

#[cfg(windows)]
impl Dir {
    fn open(dir: &Path) -> Option<Dir> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES};
        // The default sharing mode allows deletion.
        std::fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)
            .ok()
            .map(Dir)
    }

    fn is_deleted(&self) -> bool {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FileStandardInfo, GetFileInformationByHandleEx, FILE_STANDARD_INFO,
        };
        let mut info = FILE_STANDARD_INFO::default();
        // SAFETY: the file stays open and the buffer has the type and size
        // required by FileStandardInfo.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                self.0.as_raw_handle(),
                FileStandardInfo,
                std::ptr::from_mut(&mut info).cast(),
                std::mem::size_of::<FILE_STANDARD_INFO>() as u32,
            )
        };
        ok != 0 && info.Directory && info.DeletePending
    }
}

#[cfg(not(any(unix, windows)))]
struct Dir;

#[cfg(not(any(unix, windows)))]
impl Dir {
    fn open(_: &Path) -> Option<Dir> {
        None
    }
    fn is_deleted(&self) -> bool {
        false
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn only_a_directory_that_was_deleted_is() {
        let base = std::env::temp_dir().join(format!("podssh-mux-gone-{:016x}", rand::random::<u64>()));
        let (one, two) = (base.join("one"), base.join("two"));
        std::fs::create_dir_all(&one).unwrap();
        let kept = Dir::open(&one).unwrap();
        assert!(!kept.is_deleted());
        std::fs::rename(&one, &two).unwrap();
        assert!(!kept.is_deleted(), "it was moved");
        std::fs::create_dir(&one).unwrap();
        std::fs::remove_dir(&two).unwrap();
        assert!(kept.is_deleted(), "another one has its name");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
