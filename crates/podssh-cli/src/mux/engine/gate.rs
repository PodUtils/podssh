//! The lock file of a machine (`--lock-file FILE`): while it is there, each
//! new command, forward and stream is refused before anything is sent, with
//! the first line of the file. It is looked for at each request, and once more
//! at the moment that a command goes out; nothing of it is kept. What runs
//! goes on, and so does the connection.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use podssh_ssh::warm::upstream::{Kind, Refused};
use tokio::sync::watch;

/// The word of the contract for a refusal by the file.
pub(in crate::mux) const LOCKED: &str = "locked";
/// How soon what waits already hears of the file.
const LOOK: Duration = Duration::from_millis(500);
/// The most of its first line that is said, in characters.
const MOST: usize = 200;
/// The bytes that are read for it: spaces and what is not printed go first.
const READ: u64 = 4096;
/// The reason of a file that gives none.
const NO_REASON: &str = "the lock file gives no reason";

/// Why nothing goes out while the file at `path` is there; `None` where it is
/// not. One that cannot be looked for or read counts as there: who locks a
/// machine must not lose to a right that is missing or a disk that fails.
pub(in crate::mux) fn locked(path: &Path) -> Option<String> {
    let path = path.to_owned();
    bounded(move || read_lock(&path), READ_LIMIT)
}

const READ_LIMIT: Duration = Duration::from_millis(250);

fn bounded(read: impl FnOnce() -> Option<String> + Send + 'static, limit: Duration) -> Option<String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static ACTIVE: AtomicUsize = AtomicUsize::new(0);
    struct Reader;
    impl Drop for Reader {
        fn drop(&mut self) { ACTIVE.fetch_sub(1, Ordering::AcqRel); }
    }
    if ACTIVE.try_update(Ordering::AcqRel, Ordering::Acquire, |n| (n < 32).then_some(n + 1)).is_err() {
        return Some("all lock file readers are busy".into());
    }
    let reader = Reader;
    let (send, recv) = std::sync::mpsc::sync_channel(1);
    let thread = std::thread::Builder::new().name("mux-lock".into()).spawn(move || {
        let _reader = reader;
        let _ = send.send(read());
    });
    if thread.is_err() { return Some("cannot start a lock file reader".into()); }
    recv.recv_timeout(limit).unwrap_or_else(|_| Some("lock file read timed out".into()))
}

fn read_lock(path: &Path) -> Option<String> {
    let unread = |e: &std::io::Error| Some(format!("the lock file cannot be read: {}", podssh_ws::text::said(e)));
    match first_line(path) {
        Ok(line) if line.is_empty() => Some(NO_REASON.into()),
        Ok(line) => Some(line),
        Err(e) if is_absent(&e) => match std::fs::symlink_metadata(path) {
            Err(e) if is_absent(&e) => None,
            // A link to nothing is there; so is one that came this moment.
            Ok(_) => unread(&e),
            Err(e) => unread(&e),
        },
        Err(e) => unread(&e),
    }
}

fn is_absent(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory)
}

/// The first line of the file at `path`, printable and short; empty where it
/// has none, or is no regular file. A FIFO there holds nobody up.
fn first_line(path: &Path) -> std::io::Result<String> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK | libc::O_NOCTTY);
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Ok(String::new());
    }
    let mut bytes = Vec::new();
    file.take(READ).read_to_end(&mut bytes)?;
    let text = match bytes.strip_prefix(&[0xff, 0xfe]) {
        // As the PowerShell of Windows writes a file.
        Some(wide) => {
            let units = wide.as_chunks::<2>().0.iter().map(|two| u16::from_le_bytes(*two));
            char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
        }
        None => String::from_utf8_lossy(&bytes).into_owned(),
    };
    let line = text.trim_start_matches('\u{feff}').split(['\n', '\r']).next().unwrap_or_default();
    Ok(podssh_ws::text::one_line(line).chars().take(MOST).collect())
}

/// The refusal with the reason `why`, in the one form that each reader gets.
pub(in crate::mux) fn text(why: &str) -> String {
    format!("{LOCKED}: {why}")
}

/// The lock of one machine; with no file it is always open.
pub(in crate::mux) struct Gate(watch::Sender<Option<PathBuf>>, std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Default for Gate {
    fn default() -> Gate {
        Gate::for_owner(Default::default())
    }
}

impl Gate {
    pub(super) fn for_owner(retiring: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        Self(watch::channel(None).0, retiring)
    }

    /// The file from now on.
    pub(in crate::mux) fn set(&self, file: Option<PathBuf>) {
        self.0.send_replace(file);
    }

    pub(in crate::mux) fn file(&self) -> Option<PathBuf> {
        self.0.borrow().clone()
    }

    /// The refusal of new work at this moment.
    pub(in crate::mux) fn check(&self) -> Result<(), Refused> {
        if self.1.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(super::places::ending());
        }
        match self.file().and_then(|file| locked(&file)) {
            Some(why) => Err(Refused::new(LOCKED, Kind::Refused, text(&why))),
            None => Ok(()),
        }
    }

    pub(in crate::mux) async fn check_async(&self) -> Result<(), Refused> {
        let mut set = self.0.subscribe();
        let file = set.borrow_and_update().clone();
        let reason = match file {
            None => None,
            Some(path) => tokio::task::spawn_blocking(move || locked(&path)).await
                .unwrap_or_else(|_| Some("lock file reader ended".into())),
        };
        if self.1.load(std::sync::atomic::Ordering::SeqCst) { return Err(super::places::ending()); }
        if set.has_changed().unwrap_or(true) {
            return Err(Refused::new(LOCKED, Kind::Refused, text("lock file changed during check")));
        }
        match reason {
            Some(why) => Err(Refused::new(LOCKED, Kind::Refused, text(&why))),
            None => Ok(()),
        }
    }

    /// Until the file is there, and its refusal.
    pub(in crate::mux) async fn shuts(&self) -> Refused {
        let mut set = self.0.subscribe();
        loop {
            // With no file nothing wakes who waits for long, as a tunnel does.
            if set.borrow_and_update().is_none() {
                let _ = set.changed().await;
                continue;
            }
            if let Err(why) = self.check_async().await {
                return why;
            }
            tokio::time::sleep(LOOK).await;
        }
    }

    /// Until it is not there.
    pub(in crate::mux) async fn opens(&self) {
        while self.check_async().await.is_err() {
            tokio::time::sleep(LOOK).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_owner_refuses_even_without_a_file() {
        let retiring = std::sync::Arc::default();
        let gate = Gate::for_owner(std::sync::Arc::clone(&retiring));
        retiring.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(gate.check().is_err());
    }

    #[test]
    fn a_stalled_reader_has_a_deadline() {
        let (release, wait) = std::sync::mpsc::channel();
        let why = bounded(move || { let _ = wait.recv_timeout(Duration::from_secs(2)); None }, Duration::from_millis(20));
        assert_eq!(why.as_deref(), Some("lock file read timed out"));
        let _ = release.send(());
    }

    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("podssh-gate-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Whatever the file holds, it locks, and its reason is one printable line
    /// of a bounded length.
    #[test]
    fn the_first_line_is_the_reason_and_each_file_locks() {
        let dir = scratch();
        let file = dir.join("lock");
        assert_eq!(locked(&file), None);
        assert_eq!(locked(&dir.join("none/lock")), None);
        let wide: Vec<u8> = "\u{feff}held by b\u{f6}b\r\nmore".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for (bytes, want) in [
            (&b"held by bob\nsecond line\n"[..], "held by bob"),
            (b"held by bob\r\nsecond\r\n", "held by bob"),
            (b"  no line end  ", "no line end"),
            (b"\xef\xbb\xbfheld by bob\n", "held by bob"),
            (&wide, "held by b\u{f6}b"),
            (b"", NO_REASON),
            (b"\nsecond line\n", NO_REASON),
        ] {
            std::fs::write(&file, bytes).unwrap();
            assert_eq!(locked(&file).as_deref(), Some(want), "{bytes:?}");
        }
        std::fs::write(&file, b"a\x1b[2Jb\x00\xffc").unwrap();
        let said = locked(&file).unwrap();
        assert!(!said.chars().any(char::is_control) && said.starts_with('a') && said.ends_with('c'), "{said:?}");
        std::fs::write(&file, "\u{f6}".repeat(100_000)).unwrap();
        let said = locked(&file).unwrap();
        assert_eq!(said, "\u{f6}".repeat(MOST));
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(locked(&file).is_some(), "a directory, which Windows does not open");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One that nobody can read, a link to nothing, and a FIFO with nobody at
    /// its other end.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_locks_and_holds_nobody_up() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch();
        let (link, fifo, shut) = (dir.join("link"), dir.join("fifo"), dir.join("shut"));
        std::os::unix::fs::symlink(dir.join("nothing"), &link).unwrap();
        let name = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: a path of this test's own.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        std::fs::write(&shut, "a reason").unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o0)).unwrap();
        let none = Some("the lock file cannot be read: No such file or directory");
        assert_eq!((locked(&link).as_deref(), locked(&fifo).as_deref()), (none, Some(NO_REASON)));
        // Root reads it all the same.
        // SAFETY: geteuid cannot fail.
        let want = if unsafe { libc::geteuid() } == 0 {
            "a reason"
        } else {
            "the lock file cannot be read: Permission denied"
        };
        assert_eq!(locked(&shut).as_deref(), Some(want));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What waits hears of the file within a second, and what waits for its
    /// end too; the file is never remembered.
    #[tokio::test]
    async fn a_wait_ends_within_a_second_of_the_file() {
        let dir = scratch();
        let (gate, file) = (Gate::default(), dir.join("lock"));
        assert!(tokio::time::timeout(Duration::from_millis(50), gate.shuts()).await.is_err(), "no file is set");
        gate.set(Some(file.clone()));
        assert!(tokio::time::timeout(Duration::from_millis(50), gate.shuts()).await.is_err());
        for reason in ["one", "two"] {
            let write = async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                std::fs::write(&file, reason).unwrap();
                tokio::time::Instant::now()
            };
            let (why, at) = tokio::join!(gate.shuts(), write);
            assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
            assert_eq!((why.code, why.kind, &*why.text), (LOCKED, Kind::Refused, &*text(reason)));
            assert!(gate.check().is_err());
            std::fs::remove_file(&file).unwrap();
            assert!(gate.check().is_ok(), "it is looked for each time");
            gate.opens().await;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
