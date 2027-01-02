//! The files of a home: the registry, the guard's lock and stream, and for
//! each machine its lock, its record and its stream. A name of a machine is
//! free text, so a file has a key made of it. A lock says who runs; a record
//! only names it.
//!
//! A stream is a Unix socket beside the locks, or, where that path is too
//! long for a socket's address, in a short directory of this user's; on
//! Windows a named pipe with the digest of the home in its name, so two
//! homes never meet.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pod_core::lock::{FileLock, Mode};
use serde_json::{json, Value};

use super::answer::{Done, Fail};
use crate::mux::place::digest;

/// The variable that chooses the home where `--home` does not.
pub const HOME_ENV: &str = "PODSSH_MUX_HOME";
/// How long a try goes on while a reader holds a lock or a file for a moment.
pub const PATIENCE: Duration = Duration::from_secs(1);
/// The plain part of a key.
const KEPT: usize = 32;
/// What a socket's path takes before it is published: a dot and 8 letters.
#[cfg(unix)]
const TEMP: usize = 9;

/// The directory of one installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    pub dir: PathBuf,
    digest: String,
    /// `--no-start`: whoever has this one starts nothing in the home.
    no_start: bool,
    /// A client keeps the machine it chose across reconnects.
    pub(in crate::mux) revision: Option<u64>,
}

/// Who holds a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who<'a> {
    Guard,
    /// The process of all machines.
    All,
    /// The process of one machine, where each has its own.
    Machine(&'a str),
}

impl<'a> Who<'a> {
    /// The process of `only`, or that of all.
    pub fn of(only: Option<&'a str>) -> Who<'a> {
        only.map_or(Who::All, Who::Machine)
    }
}

impl Home {
    /// The home at `dir`, made when it is missing and `make`; never one of
    /// another user, whom its files and its processes obey.
    pub fn open(dir: &Path, make: bool) -> Done<Home> {
        let shown = dir.display();
        let full = std::path::absolute(dir).map_err(|e| Fail::config(format!("--home {shown}: {}", said(&e))))?;
        Home::check_owner(&full)?;
        if make {
            for part in [full.clone(), full.join("m"), full.join("run")] {
                if let Err(e) = podssh_relay::cache::own_dir(&part) {
                    // It became another's between the two looks.
                    Home::check_owner(&full)?;
                    return Err(Fail::config(format!("--home {}: {}", part.display(), said(&e))));
                }
            }
        }
        // Two spellings of one directory are one home.
        let real = std::fs::canonicalize(&full).unwrap_or_else(|_| full.clone());
        let text = real.to_string_lossy();
        let text = if cfg!(windows) { text.to_lowercase() } else { text.into_owned() };
        #[cfg(unix)]
        let dir = real;
        // A path of `\\?\` is no working directory for each program.
        #[cfg(not(unix))]
        let dir = full;
        Ok(Home { dir, digest: format!("{:016x}", digest(text.as_bytes())), no_start: false, revision: None })
    }

    pub(crate) fn at_revision(&self, revision: u64) -> Home {
        Home { revision: Some(revision), ..self.clone() }
    }

    /// The same home for a client that starts nothing in it, or that may.
    pub fn started_by_others(self, no_start: bool) -> Home {
        Home { no_start, ..self }
    }

    pub fn may_start(&self) -> bool {
        !self.no_start
    }

    /// 77 where `dir` is there and is another user's; nothing is passed that
    /// could not be judged.
    pub fn check_owner(dir: &Path) -> Done<()> {
        use std::io::ErrorKind::{NotADirectory, NotFound, PermissionDenied};
        match Home::whose(dir) {
            Ok(()) => Ok(()),
            // One that is missing, or no directory, is said where it is used.
            Err(e) if matches!(e.kind(), NotFound | NotADirectory) => Ok(()),
            Err(e) => {
                let text = format!("the home {}: {}; nothing in it was read or changed", dir.display(), said(&e));
                Err(if e.kind() == PermissionDenied { Fail::foreign(text) } else { Fail::config(text) })
            }
        }
    }

    /// The directory itself says it. One below a directory of the whole host
    /// can name nobody: then its `run` does, which every build made for its
    /// user alone; and one that holds nothing of podssh's is free to take.
    fn whose(dir: &Path) -> std::io::Result<()> {
        use podssh_relay::cache::{dir_owner, Whose};
        let there = |name: &str| match dir.join(name).symlink_metadata() {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        };
        match dir_owner(dir)? {
            Whose::Ours => return Ok(()),
            Whose::Nobody => {}
            other => return Err(other.refusal(dir)),
        }
        if there("run")? {
            let run = dir.join("run");
            return match dir_owner(&run)? {
                Whose::Ours => Ok(()),
                other => Err(other.refusal(dir)),
            };
        }
        match there("registry.json")? || there("guard.lock")? || there("m")? {
            true => Err(Whose::Nobody.refusal(dir)),
            false => Ok(()),
        }
    }

    pub fn registry(&self) -> PathBuf {
        self.dir.join("registry.json")
    }

    /// Keep why the process of `who` could not start, for who asks.
    pub fn keep_failure(&self, who: Who, fail: &Fail) {
        let text = json!({"text": fail.text, "code": fail.code, "kind": fail.kind.word(), "exit": fail.exit});
        let _ = replace(&with(&self.base(who), ".fail"), text.to_string().as_bytes());
    }

    pub fn forget_failure(&self, who: Who) {
        remove(&with(&self.base(who), ".fail"));
    }

    /// Whether the guard serves: it has its lock, and then its record, which
    /// it writes once its stream is there.
    pub fn guard_serves(&self) -> bool {
        self.held(Who::Guard) && self.record(Who::Guard).exists()
    }

    pub fn failure(&self, who: Who) -> Option<Fail> {
        let kept: Value = serde_json::from_str(&read(&with(&self.base(who), ".fail")).ok()??).ok()?;
        let word = |field: &str| kept[field].as_str().unwrap_or_default();
        let why = crate::mux::frame::Why::new(word("text"), word("code"), word("kind"));
        Some(Fail::said(&why, i32::try_from(kept["exit"].as_i64()?).ok()?))
    }

    /// There while `stop --all` holds: nobody starts a guard by itself.
    pub fn stopped(&self) -> PathBuf {
        self.dir.join("stopped")
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// The key of the files of the home itself; no two homes share it.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    fn base(&self, who: Who) -> PathBuf {
        match who {
            Who::Guard => self.dir.join("guard"),
            Who::All => self.dir.join("m").join("all"),
            Who::Machine(name) => self.dir.join("m").join(format!("m-{}", key(name))),
        }
    }

    pub fn lock(&self, who: Who) -> PathBuf {
        with(&self.base(who), ".lock")
    }

    /// Held by a new process while it takes over.
    pub fn take_lock(&self, who: Who) -> PathBuf {
        with(&self.base(who), ".take")
    }

    pub fn record(&self, who: Who) -> PathBuf {
        with(&self.base(who), ".json")
    }

    /// Held by each process that gave this name away, until it ends.
    pub fn leaving(&self, who: Who) -> PathBuf {
        with(&self.base(who), ".old")
    }

    /// There while `stop NAME` holds.
    pub fn off(&self, name: &str) -> PathBuf {
        with(&self.base(Who::Machine(name)), ".off")
    }

    /// The directory of the ids of its commands that are out.
    pub fn pending(&self, name: &str) -> PathBuf {
        with(&self.base(Who::Machine(name)), ".pending")
    }

    /// Why the last take-over was given up.
    pub fn why(&self, who: Who) -> PathBuf {
        with(&self.base(who), ".why")
    }

    /// The address of the stream of `who`.
    #[cfg(unix)]
    pub fn address(&self, who: Who) -> PathBuf {
        let near = with(&self.base(who), ".sock");
        if near.as_os_str().len() + TEMP < crate::pipe::unix::SUN_PATH {
            return near;
        }
        let name = match who {
            Who::Guard => "guard".to_string(),
            Who::All => "all".to_string(),
            Who::Machine(name) => format!("{:016x}", digest(key(name).as_bytes())),
        };
        self.short().join(format!("{name}.sock"))
    }

    /// `/tmp/podssh-UID/h-DIGEST`: short for each home.
    #[cfg(unix)]
    pub fn short(&self) -> PathBuf {
        // SAFETY: geteuid cannot fail.
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/tmp/podssh-{uid}/h-{}", self.digest))
    }

    #[cfg(windows)]
    pub fn address(&self, who: Who) -> PathBuf {
        let name = match who {
            Who::Guard => "guard".to_string(),
            Who::All => "all".to_string(),
            Who::Machine(name) => format!("m-{}", key(name)),
        };
        let user = crate::mux::win_pipe::user_tag().unwrap_or_default();
        PathBuf::from(format!(r"\\.\pipe\podssh-mux-{user}-h{}-{name}", self.digest))
    }

    #[cfg(not(any(unix, windows)))]
    pub fn address(&self, who: Who) -> PathBuf {
        self.base(who)
    }

    /// Whether a process holds the lock of `who`, whatever a record says.
    pub fn held(&self, who: Who) -> bool {
        is_held(&self.lock(who))
    }

    /// Whether anything of this home runs: the guard, or one of `names`.
    pub fn runs<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> bool {
        self.held(Who::Guard) || self.held(Who::All) || names.into_iter().any(|name| self.held(Who::Machine(name)))
    }

    /// Write who holds the name now: this process, which took it at `taken`.
    pub fn write_record(&self, who: Who, taken: u64) -> std::io::Result<()> {
        let name = match who {
            Who::Guard | Who::All => None,
            Who::Machine(name) => Some(name),
        };
        let pid = std::process::id();
        let record = json!({"pid": pid, "born": super::process::born(pid), "name": name,
            "version": super::version(), "taken_ms": taken});
        let (path, record) = (self.record(who), record.to_string());
        // The one before is the place of this one where the disk has no room
        // for a new file: a record of a process that is gone would hold up
        // whoever waits for the new one.
        replace(&path, record.as_bytes()).or_else(|e| over(&path, &record).map_err(|_| e))
    }

    pub fn read_record(&self, who: Who) -> Option<Value> {
        serde_json::from_str(&read(&self.record(who)).ok()??).ok()
    }
}

/// `path` with `end` after its whole name.
fn with(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    PathBuf::from(name)
}

/// The key of a name: the name where it is short and plain, else its plain
/// part and a digest. A letter that is not small gives a digest too, as a
/// file system may take two such names for one; on Windows the names
/// themselves are equal then.
pub fn key(name: &str) -> String {
    let name = if cfg!(windows) { name.to_lowercase() } else { name.to_string() };
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-');
    if !name.is_empty() && name.len() <= KEPT && name.bytes().all(plain) {
        return name;
    }
    let kept: String = name.bytes().take(KEPT).map(|b| if plain(b) { char::from(b) } else { '_' }).collect();
    format!("{kept}+{:016x}", digest(name.as_bytes()))
}

/// Whether a process holds the lock at `path`; a file that cannot be tried
/// counts as free, as nobody can hold it either.
pub fn is_held(path: &Path) -> bool {
    match FileLock::try_lock_existing(path, Mode::Shared) {
        Ok(Some(_)) => false,
        Ok(None) => true,
        Err(_) => false,
    }
}

/// The lock at `path`, tried for `bound`, as a reader holds it for a moment.
pub async fn take(path: &Path, bound: Duration) -> Done<Option<FileLock>> {
    let until = tokio::time::Instant::now() + bound;
    loop {
        match FileLock::try_lock(path, Mode::Exclusive) {
            Ok(Some(lock)) => return Ok(Some(lock)),
            Ok(None) if tokio::time::Instant::now() >= until => return Ok(None),
            Ok(None) => tokio::time::sleep(Duration::from_millis(15)).await,
            Err(e) => return Err(Fail::config(podssh_ws::text::said(&e))),
        }
    }
}

/// Replace a private file whole. Windows refuses it while somebody reads
/// the file, so it is tried again for a while.
pub fn replace(path: &Path, body: &[u8]) -> std::io::Result<()> {
    persist(|| podssh_relay::cache::replace_private(path, body, 0o600, false).map(|_| ()))
}

/// `text` over the bytes of the file at `path`, which keeps its length: that
/// takes no room on the disk. Spaces after a JSON document say nothing.
fn over(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().write(true).open(path)?;
    let long = usize::try_from(file.metadata()?.len()).unwrap_or(0).max(text.len());
    file.write_all(format!("{text:long$}").as_bytes())
}

/// A file that says something by being there. With no room for its words an
/// empty one says the same.
pub fn mark(path: &Path) -> std::io::Result<()> {
    replace(path, b"podssh mux start removes this\n").or_else(|e| {
        let made = std::fs::OpenOptions::new().write(true).create_new(true).open(path);
        match made {
            Err(there) if there.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            made => made.map(drop).map_err(|_| e),
        }
    })
}

/// The text of a file; none where there is none.
pub fn read(path: &Path) -> std::io::Result<Option<String>> {
    match persist(|| std::fs::read_to_string(path)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn remove(path: &Path) {
    let _ = persist(|| std::fs::remove_file(path));
}

/// How long a file that another process has open on Windows is tried again.
const PERSIST: Duration = Duration::from_secs(3);

fn persist<T>(mut act: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let until = std::time::Instant::now() + PERSIST;
    loop {
        match act() {
            // ERROR_ACCESS_DENIED, _SHARING_VIOLATION, _LOCK_VIOLATION.
            Err(e)
                if cfg!(windows)
                    && matches!(e.raw_os_error(), Some(5 | 32 | 33))
                    && std::time::Instant::now() < until =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return done,
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

pub fn said(e: &std::io::Error) -> String {
    podssh_ws::text::said(e)
}
