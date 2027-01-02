//! The lock file of a machine (`--lock-file FILE`): while it is there, each
//! new command, forward and stream is refused before anything is sent, with
//! the first line of the file. It is looked for at each request, and once more
//! at the moment that a command goes out; nothing of it is kept. What runs
//! goes on, and so does the connection.
//!
//! The end of its time (`--valid-until`) is looked at in the same moments, by
//! the clock of the PC, so a timer that is late after a sleep lets nothing out.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_ssh::warm::upstream::{Kind, Permission, Refused};
use tokio::sync::{watch, Semaphore};

/// The word of the contract for a refusal by the file.
pub(in crate::mux) const LOCKED: &str = "locked";
/// The same once the time of the machine is over.
pub(in crate::mux) const EXPIRED: &str = "expired";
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
    Readers::default().begin(path).end()
}

/// For who must answer soon, as a status.
const READ_LIMIT: Duration = Duration::from_millis(250);
/// For a command: a host that is very busy is no lock.
const LOOK_LIMIT: Duration = Duration::from_secs(2);
const LATE: &str = "lock file read timed out";
/// The looks of one machine at the same moment: more take turns.
const AT_ONCE: usize = 8;

/// The threads that read the files of one machine. Each has its own, so that
/// a file on a disk that answers nothing holds the looks of no other machine;
/// and while one of them is late no second one is sent after it.
#[derive(Clone)]
pub(in crate::mux) struct Readers {
    late: Arc<AtomicUsize>,
    turns: Arc<Semaphore>,
}

impl Default for Readers {
    fn default() -> Readers {
        Readers { late: Arc::default(), turns: Arc::new(Semaphore::new(AT_ONCE)) }
    }
}

/// Where a read is: it runs, it ended, or it runs on past its time.
const RUNS: u8 = 0;
const ENDED: u8 = 1;
const IS_LATE: u8 = 2;

/// One read, held by whoever waits for it. Given up past its time it counts
/// as late until it ends; one that nobody needs any more before that does not.
struct Reading {
    late: Arc<AtomicUsize>,
    state: Arc<AtomicU8>,
    due: Instant,
}

impl Drop for Reading {
    fn drop(&mut self) {
        if Instant::now() < self.due {
            return;
        }
        self.late.fetch_add(1, Ordering::SeqCst);
        if self.state.compare_exchange(RUNS, IS_LATE, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            self.late.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

impl Readers {
    fn start(&self, due: Instant, work: impl FnOnce() + Send + 'static) -> Result<Reading, &'static str> {
        if self.late.load(Ordering::SeqCst) > 0 {
            return Err(LATE);
        }
        let (late, state) = (self.late.clone(), Arc::new(AtomicU8::new(RUNS)));
        let reading = Reading { late: late.clone(), state: state.clone(), due };
        let read = move || {
            work();
            if state.swap(ENDED, Ordering::SeqCst) == IS_LATE {
                late.fetch_sub(1, Ordering::SeqCst);
            }
        };
        let began = std::thread::Builder::new().name("mux-lock".into()).spawn(read);
        began.map(|_| reading).map_err(|_| "cannot start a lock file reader")
    }

    /// Begin a look at `path`, for a thread that may wait.
    pub(in crate::mux) fn begin(&self, path: &Path) -> Look {
        let (send, answer) = std::sync::mpsc::sync_channel(1);
        let path = path.to_owned();
        let due = Instant::now() + READ_LIMIT;
        Look(self.start(due, move || drop(send.send(read_lock(&path)))).map(|reading| (answer, reading)))
    }

    /// What `read` gives, within `limit`.
    async fn read<T: Send + 'static>(
        &self,
        read: impl FnOnce() -> T + Send + 'static,
        limit: Duration,
    ) -> Result<T, &'static str> {
        let due = Instant::now() + limit;
        let work = async {
            let _turn = self.turns.acquire().await.map_err(|_| LATE)?;
            let (send, answer) = tokio::sync::oneshot::channel();
            let _reading = self.start(due, move || drop(send.send(read())))?;
            answer.await.map_err(|_| "lock file reader ended")
        };
        tokio::time::timeout(limit, work).await.map_err(|_| LATE)?
    }
}

/// A look that goes on.
pub(in crate::mux) struct Look(Result<(Receiver<Option<String>>, Reading), &'static str>);

impl Look {
    /// What it saw, within [`READ_LIMIT`] of its begin: see [`locked`].
    pub(in crate::mux) fn end(self) -> Option<String> {
        match self.0 {
            Ok((answer, reading)) => {
                let left = reading.due.saturating_duration_since(Instant::now());
                answer.recv_timeout(left).unwrap_or_else(|_| Some(LATE.into()))
            }
            Err(why) => Some(why.into()),
        }
    }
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

pub(in crate::mux) type Retired =
    Arc<dyn Fn() -> Result<(Option<PathBuf>, Option<i64>, Permission), Refused> + Send + Sync>;

pub(in crate::mux) fn refusal(why: &str) -> Refused {
    Refused::new(LOCKED, Kind::Refused, text(why))
}

/// Whether the time that ends at the second `end` since 1970 is over at `now`.
/// A clock that stands before 1970 is wrong, and no time has ended by it.
pub(in crate::mux) fn expired(end: Option<i64>, now: std::time::SystemTime) -> bool {
    let now = || now.duration_since(std::time::UNIX_EPOCH).ok().map(|since| since.as_secs());
    end.is_some_and(|end| now().is_some_and(|now| i64::try_from(now).map_or(true, |now| now >= end)))
}

/// Why nothing new goes out after `end`.
pub(in crate::mux) fn ended(end: i64) -> String {
    format!("{EXPIRED}: the time of the machine ended at {}", crate::mux::given::utc(end))
}

/// The refusal where the time that ends at `end` is over now.
pub(in crate::mux) fn in_time(end: Option<i64>) -> Result<(), Refused> {
    match end.filter(|end| expired(Some(*end), std::time::SystemTime::now())) {
        Some(end) => Err(Refused::new(EXPIRED, Kind::Refused, ended(end))),
        None => Ok(()),
    }
}

/// Nobody can say whether the machine may still be used, and no lock was seen.
pub(in crate::mux) fn unread() -> Refused {
    let text = "the registry of the home was not read in time; nothing was sent";
    Refused::new("busy_elsewhere", Kind::Retry, text)
}

#[path = "gate_rounds.rs"]
mod rounds;

/// What the registry says: the lock file and the end of the time, and the
/// registry's guard, held by all that share the read.
type Shared = Result<((Option<PathBuf>, Option<i64>), Option<Arc<dyn Send + Sync>>), Refused>;

pub(in crate::mux) struct Gate {
    /// The lock file, and the end of the time.
    kept: watch::Sender<(Option<PathBuf>, Option<i64>)>,
    retiring: watch::Sender<bool>,
    retired: Option<Retired>,
    readers: Readers,
    /// Those of the registry, whose disk may be another, and one read for all
    /// that wait at a moment: after a restart that is each waiting command.
    registry: Readers,
    rounds: rounds::Rounds<Shared>,
}

impl Default for Gate {
    fn default() -> Gate {
        Self::for_owner(watch::channel(false).0, None)
    }
}

impl Gate {
    pub(in crate::mux) fn for_owner(retiring: watch::Sender<bool>, retired: Option<Retired>) -> Self {
        let (readers, registry, rounds) = Default::default();
        Self { kept: watch::channel((None, None)).0, retiring, retired, readers, registry, rounds }
    }

    /// The file and the end of the time from now on.
    pub(in crate::mux) fn set(&self, file: Option<PathBuf>, end: Option<i64>) {
        self.kept.send_replace((file, end));
    }

    /// A look at the file for a status, begun now.
    pub(in crate::mux) fn look(&self) -> Option<(PathBuf, Look)> {
        self.file().map(|file| (file.clone(), self.readers.begin(&file)))
    }

    pub(in crate::mux) fn file(&self) -> Option<PathBuf> {
        self.kept.borrow().0.clone()
    }

    /// The refusal of new work at this moment.
    pub(in crate::mux) fn check(&self) -> Result<(), Refused> {
        if *self.retiring.borrow() {
            return Err(super::places::ending());
        }
        let (file, end) = self.kept.borrow().clone();
        in_time(end)?;
        match file.and_then(|file| self.readers.begin(&file).end()) {
            Some(why) => Err(refusal(&why)),
            // The look at the file takes its time.
            None => in_time(end),
        }
    }

    pub(in crate::mux) async fn check_async(&self) -> Result<(), Refused> {
        self.permission().await.map(drop)
    }

    pub(in crate::mux) async fn permission(&self) -> Result<Permission, Refused> {
        loop {
            let mut role = self.retiring.subscribe();
            let retired = *role.borrow_and_update();
            let mut set = self.kept.subscribe();
            let (file, end) = set.borrow_and_update().clone();
            let (path, end, permission) = if retired {
                let ((path, end), guard) = self.rounds.ask(|| self.registered()).await?;
                (path, end, guard.map(|guard| Box::new(guard) as Box<dyn Send + Sync>))
            } else {
                (file, end, None)
            };
            in_time(end)?;
            // Keep the registry guard here so a timed-out file reader cannot
            // hold the registry lock for the lifetime of a stalled mount.
            if let Some(path) = path {
                // Its own time: a registry that was slow makes no lock.
                if let Some(why) = self.readers.read(move || read_lock(&path), LOOK_LIMIT).await.map_err(refusal)? {
                    return Err(refusal(&why));
                }
            }
            // A takeover or a path change during the read needs a fresh observation.
            if !role.has_changed().unwrap_or(true) && !set.has_changed().unwrap_or(true) {
                in_time(end)?;
                return Ok(permission);
            }
        }
    }

    async fn registered(&self) -> Shared {
        let read = self.retired.clone().ok_or_else(super::places::ending)?;
        let (path, end, guard) = self.registry.read(move || read(), LOOK_LIMIT).await.map_err(|_| unread())??;
        Ok(((path, end), guard.map(Arc::from)))
    }

    pub(in crate::mux) async fn shuts(&self) -> Refused {
        let mut set = self.kept.subscribe();
        let mut role = self.retiring.subscribe();
        loop {
            let configured = {
                let kept = set.borrow_and_update();
                kept.0.is_some() || kept.1.is_some()
            };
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

    /// All paths refuse at the deadline itself.
    #[tokio::test]
    async fn the_end_of_the_time_is_looked_at_in_the_last_moment() {
        let gate = Gate::default();
        gate.set(None, Some(i64::MAX));
        assert!(gate.permission().await.is_ok() && gate.check().is_ok());
        gate.set(None, Some(0));
        let refused = [gate.permission().await.err(), gate.check().err(), Some(gate.shuts().await)];
        for why in refused.into_iter().map(Option::unwrap) {
            let text = "expired: the time of the machine ended at 1970-01-01T00:00:00Z";
            assert_eq!((why.code, why.kind, &*why.text), (EXPIRED, Kind::Refused, text));
        }
        let at = |seconds| std::time::UNIX_EPOCH + Duration::from_secs(seconds);
        assert!(!expired(Some(7), at(6)) && expired(Some(7), at(7)) && !expired(None, at(7)));
        assert!(!expired(Some(7), std::time::UNIX_EPOCH - Duration::from_secs(9)));
    }

    /// Many looks at once take turns, and each is a look of its own.
    #[tokio::test]
    async fn a_burst_of_looks_waits_for_its_turns() {
        let readers = Readers::default();
        let looks = (0..200).map(|n| {
            let readers = readers.clone();
            async move { readers.read(move || n, Duration::from_secs(20)).await }
        });
        let seen = futures_util::future::join_all(looks).await;
        assert_eq!(seen, (0..200).map(Ok).collect::<Vec<_>>());
    }

    /// One disk that answers nothing: its machine hears so in time, then at
    /// once and with no thread more, and the looks of the others go on.
    #[tokio::test]
    async fn a_file_that_stalls_holds_only_its_own_machine() {
        let (stalled, well) = (Readers::default(), Readers::default());
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let why = stalled.read(move || wait.recv().is_ok(), Duration::from_millis(20)).await;
        assert_eq!(why, Err(LATE));
        let ran = Arc::new(AtomicUsize::new(0));
        for _ in 0..1000 {
            let ran = ran.clone();
            let why = stalled.read(move || ran.fetch_add(1, Ordering::SeqCst), Duration::from_secs(20)).await;
            assert_eq!(why, Err(LATE));
        }
        assert_eq!(ran.load(Ordering::SeqCst), 0, "a thread for each look at a dead disk");
        assert_eq!(stalled.begin(Path::new("none")).end().as_deref(), Some(LATE));
        assert_eq!(well.read(|| 7, Duration::from_secs(20)).await, Ok(7));
        drop(release);
        let back = async {
            while stalled.read(|| (), Duration::from_secs(20)).await.is_err() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), back).await.expect("it looks again once the disk answers");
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
        gate.set(Some(file.clone()), None);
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
