//! The lock file of a machine (`--lock-file FILE`): while it is there, each
//! new command, forward and stream is refused before anything is sent, with
//! the first line of the file. It is looked for at each request, and once more
//! at the moment that a command goes out; nothing of it is kept. What runs
//! goes on, and so does the connection.

use podssh_ssh::warm::upstream::Permission;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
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

static READERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(32);

fn bounded(read: impl FnOnce() -> Option<String> + Send + 'static, limit: Duration) -> Option<String> {
    let until = std::time::Instant::now() + limit;
    let slot = loop {
        if let Ok(slot) = READERS.try_acquire() {
            break slot;
        }
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Some("all lock file readers are busy".into());
        }
        std::thread::sleep(left.min(Duration::from_millis(2)));
    };
    let (send, recv) = std::sync::mpsc::sync_channel(1);
    if let Err(why) = reader(move || {
        let _slot = slot;
        let _ = send.send(read());
    }) {
        return Some(why.into());
    }
    recv.recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
        .unwrap_or_else(|_| Some("lock file read timed out".into()))
}

async fn observe<T: Send + 'static>(
    read: impl FnOnce() -> T + Send + 'static,
    limit: Duration,
) -> Result<T, &'static str> {
    observe_with(&READERS, read, limit).await
}

async fn observe_with<T: Send + 'static>(
    slots: &'static tokio::sync::Semaphore,
    read: impl FnOnce() -> T + Send + 'static,
    limit: Duration,
) -> Result<T, &'static str> {
    // A burst of callers can share a small set of readers. Time spent
    // waiting for a slot counts against the same deadline as the read.
    let work = async {
        let slot = slots.acquire().await.map_err(|_| "lock file readers stopped")?;
        let (send, recv) = tokio::sync::oneshot::channel();
        reader(move || {
            let _slot = slot;
            let _ = send.send(read());
        })?;
        recv.await.map_err(|_| "lock file reader ended")
    };
    tokio::time::timeout(limit, work).await.map_err(|_| "lock file read timed out")?
}

fn reader(work: impl FnOnce() + Send + 'static) -> Result<(), &'static str> {
    std::thread::Builder::new()
        .name("mux-lock".into())
        .spawn(work)
        .map(drop)
        .map_err(|_| "cannot start a lock file reader")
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

pub(in crate::mux) type Retired = Arc<dyn Fn() -> Result<(Option<PathBuf>, Permission), Refused> + Send + Sync>;

pub(in crate::mux) fn refusal(why: &str) -> Refused {
    Refused::new(LOCKED, Kind::Refused, text(why))
}

pub(in crate::mux) struct Gate {
    path: watch::Sender<Option<PathBuf>>,
    retiring: watch::Sender<bool>,
    retired: Option<Retired>,
}

impl Default for Gate {
    fn default() -> Gate {
        Self::for_owner(watch::channel(false).0, None)
    }
}

impl Gate {
    pub(in crate::mux) fn for_owner(retiring: watch::Sender<bool>, retired: Option<Retired>) -> Self {
        Self { path: watch::channel(None).0, retiring, retired }
    }

    /// The file from now on.
    pub(in crate::mux) fn set(&self, file: Option<PathBuf>) {
        self.path.send_replace(file);
    }

    pub(in crate::mux) fn file(&self) -> Option<PathBuf> {
        self.path.borrow().clone()
    }

    /// The refusal of new work at this moment.
    pub(in crate::mux) fn check(&self) -> Result<(), Refused> {
        if *self.retiring.borrow() {
            return Err(super::places::ending());
        }
        match self.file().and_then(|file| locked(&file)) {
            Some(why) => Err(Refused::new(LOCKED, Kind::Refused, text(&why))),
            None => Ok(()),
        }
    }

    pub(in crate::mux) async fn check_async(&self) -> Result<(), Refused> {
        self.permission().await.map(drop)
    }

    pub(in crate::mux) async fn permission(&self) -> Result<Permission, Refused> {
        loop {
            let mut role = self.retiring.subscribe();
            let retired = *role.borrow_and_update();
            let mut set = self.path.subscribe();
            let file = set.borrow_and_update().clone();
            let until = tokio::time::Instant::now() + READ_LIMIT;
            let (path, permission) = if retired {
                let read = self.retired.clone().ok_or_else(super::places::ending)?;
                observe(move || read(), READ_LIMIT).await.map_err(refusal)??
            } else {
                (file, None)
            };
            // Keep the registry guard here so a timed-out file reader cannot
            // hold the registry lock for the lifetime of a stalled mount.
            if let Some(path) = path {
                let left = until.saturating_duration_since(tokio::time::Instant::now());
                if let Some(why) = observe(move || read_lock(&path), left).await.map_err(refusal)? {
                    return Err(refusal(&why));
                }
            }
            // A takeover or a path change during the read needs a fresh observation.
            if !role.has_changed().unwrap_or(true) && !set.has_changed().unwrap_or(true) {
                return Ok(permission);
            }
        }
    }

    pub(in crate::mux) async fn shuts(&self) -> Refused {
        let mut set = self.path.subscribe();
        let mut role = self.retiring.subscribe();
        loop {
            let configured = set.borrow_and_update().is_some();
            let retired = *role.borrow_and_update();
            if configured || retired {
                if let Err(why) = self.check_async().await {
                    return why;
                }
            }
            tokio::select! {
                _ = set.changed() => {},
                _ = role.changed() => {},
                _ = tokio::time::sleep(LOOK), if configured || retired => {},
            }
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

    #[tokio::test]
    async fn a_busy_reader_is_waited_for_within_the_budget() {
        static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
        let first = SLOT.acquire().await.unwrap();
        let next = observe_with(&SLOT, || 7, Duration::from_secs(1));
        tokio::pin!(next);
        assert!(futures_util::poll!(&mut next).is_pending());
        drop(first);
        assert_eq!(next.await, Ok(7));
    }

    #[tokio::test]
    async fn a_stalled_reader_has_a_deadline() {
        let (release, wait) = std::sync::mpsc::channel();
        let why = observe(
            move || {
                let _ = wait.recv_timeout(Duration::from_secs(2));
            },
            Duration::from_millis(20),
        )
        .await;
        assert_eq!(why, Err("lock file read timed out"));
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
