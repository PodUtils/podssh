//! The ids of the commands that went out to one machine, on disk, so that
//! they outlive the process that sent them: a drain after its death still
//! names them.
//!
//! **Cost.** One file for each machine and process, made once with room for
//! [`ROWS`] commands. A command writes its row in place, into the page cache,
//! with no new file, no new block and no flush: the record is for the death of
//! a process, not for that of this host. It is written beside the wait for the
//! client's answer, on no thread that serves other machines.
//!
//! **No end of room.** The file never grows, and one process after another
//! uses the same one. What has no row is a number in its first line. Where
//! the disk takes no row, as a full one, the commands go out all the same: the
//! file is empty then, and says by being there that nobody can name what a
//! process that died had sent. Only where not even that can be said, as in a
//! home that is read-only, is the command refused, with nothing sent.
//!
//! The lock of a file says that its process lives, and answers itself.

use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use podssh_ssh::warm::upstream::{Kind, Refused};
use tokio::runtime::Handle;

use super::place::now_ms;
use crate::mux::engine::sent::{Left, Row};
use crate::mux::frame::good_id;

/// The bytes of one row, and of the first line.
const ROW: usize = 96;
/// The commands that one file names; a server gives far fewer sessions.
const ROWS: usize = 256;
const HEAD: &str = "podssh mux commands 1";
const END: &str = ".ids";
/// How long a command waits for its row before it is refused.
const LIMIT: Duration = Duration::from_secs(2);

/// The rows of one machine in this process.
pub(in crate::mux) struct Records {
    dir: PathBuf,
    disk: Mutex<Disk>,
    /// What an earlier process left in the file that this one uses now.
    found: Mutex<Left>,
    /// The changes of rows that are not on the disk yet.
    under_way: AtomicUsize,
    runtime: Handle,
}

#[derive(Default)]
struct Disk {
    file: Option<(File, String)>,
    /// The file has the blocks of its rows.
    rows: bool,
    free: Vec<usize>,
    /// The rows of commands whose end nobody will hear, the oldest first.
    lost: VecDeque<usize>,
    /// The commands that have no row, or had one.
    unnamed: u64,
}

/// Where a command is written.
#[derive(Clone, Copy)]
enum Place {
    Row(usize),
    Number,
}

fn line(text: &str) -> [u8; ROW] {
    let mut row = [b' '; ROW];
    row[..text.len()].copy_from_slice(text.as_bytes());
    row[ROW - 1] = b'\n';
    row
}

#[cfg(unix)]
fn write_at(file: &File, at: usize, bytes: &[u8]) -> io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, bytes, at as u64)
}

#[cfg(windows)]
fn write_at(file: &File, mut at: usize, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        let n = std::os::windows::fs::FileExt::seek_write(file, bytes, at as u64)?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        (at, bytes) = (at + n, &bytes[n..]);
    }
    Ok(())
}

fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    options
}

impl Disk {
    /// The file of this process: one that a process before it left, else a
    /// new one. What it says of commands goes to `found`.
    fn open(&mut self, dir: &Path, found: &mut Left) -> io::Result<()> {
        if self.file.is_some() {
            return Ok(());
        }
        match std::fs::create_dir(dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            other => other?,
        }
        for entry in std::fs::read_dir(dir)?.flatten() {
            let Some(name) = entry.file_name().to_str().filter(|name| name.ends_with(END)).map(String::from) else {
                continue;
            };
            let Ok(file) = options().open(entry.path()) else { continue };
            // One that a drain removes just now is no place for a row.
            if file.try_lock().is_err() || !entry.path().exists() {
                continue;
            }
            let read = Content::of(&file)?;
            for (at, row) in read.rows {
                found.rows.push(row);
                self.lost.push_back(at);
            }
            found.unnamed = found.unnamed.saturating_add(read.unnamed);
            self.unnamed = read.unnamed;
            self.file = Some((file, name));
            break;
        }
        if self.file.is_none() {
            let name = format!("{:016x}{END}", rand::random::<u64>());
            let file = options().create_new(true).open(dir.join(&name))?;
            file.try_lock().map_err(io::Error::from)?;
            self.file = Some((file, name));
        }
        // Also a file that had no room before.
        let (file, _) = self.file.as_ref().expect("set above");
        let has = usize::try_from(file.metadata()?.len()).unwrap_or(0);
        let want = ROW * (ROWS + 1);
        self.rows = has >= want || {
            let blank: Vec<u8> = (0..=ROWS).flat_map(|_| line("")).collect();
            let wrote = self.head(file).and_then(|()| write_at(file, has.max(ROW), &blank[has.max(ROW)..]));
            wrote.is_ok()
        };
        if !self.rows {
            return self.empty();
        }
        self.free = (0..ROWS).filter(|at| !self.lost.contains(at)).collect();
        Ok(())
    }

    /// No row can be written: the empty file says it.
    fn empty(&mut self) -> io::Result<()> {
        let (file, _) = self.file.as_ref().ok_or(io::ErrorKind::NotFound)?;
        file.set_len(0)?;
        self.rows = false;
        self.free.clear();
        self.lost.clear();
        Ok(())
    }

    fn head(&self, file: &File) -> io::Result<()> {
        write_at(file, 0, &line(&format!("{HEAD} {}", self.unnamed)))
    }

    /// The number of those with no row, on disk too where it has a place.
    fn count(&mut self, unnamed: u64) -> io::Result<()> {
        self.unnamed = unnamed;
        match &self.file {
            Some((file, _)) if self.rows => self.head(file),
            _ => Ok(()),
        }
    }

    fn write(&self, at: usize, text: &str) -> io::Result<()> {
        let (file, _) = self.file.as_ref().ok_or(io::ErrorKind::NotFound)?;
        write_at(file, ROW * (at + 1), &line(text))
    }

    fn put(&mut self, id: &str) -> io::Result<Place> {
        match self.row(id) {
            Err(_) => self.empty().map(|()| Place::Number),
            put => put,
        }
    }

    fn row(&mut self, id: &str) -> io::Result<Place> {
        if !self.rows {
            return Ok(Place::Number);
        }
        if self.free.is_empty() {
            // The oldest lost one becomes a number for its row.
            if let Some(at) = self.lost.pop_front() {
                self.count(self.unnamed.saturating_add(1))?;
                self.free.push(at);
            }
        }
        let Some(at) = self.free.pop() else {
            return self.count(self.unnamed.saturating_add(1)).map(|()| Place::Number);
        };
        self.write(at, &format!("{:013} {id}", now_ms())).map(|()| Place::Row(at))
    }

    /// The command of `place` is over.
    fn clear(&mut self, place: Place) {
        // A disk that fails here leaves one name too many, and no fault.
        match place {
            _ if !self.rows => {}
            Place::Row(at) => {
                let _ = self.write(at, "");
                self.free.push(at);
            }
            Place::Number => drop(self.count(self.unnamed.saturating_sub(1))),
        }
    }
}

impl Records {
    pub(in crate::mux) fn of(dir: PathBuf) -> Arc<Records> {
        let (disk, found, under_way) = Default::default();
        let records = Arc::new(Records { dir, disk, found, under_way, runtime: Handle::current() });
        // While the disk has room, and before the first command asks.
        let own = records.clone();
        records.runtime.spawn_blocking(move || drop(own.disk()));
        records
    }

    /// The open file; only on a thread that may wait for the disk.
    fn disk(&self) -> io::Result<MutexGuard<'_, Disk>> {
        let mut disk = self.disk.lock().unwrap_or_else(PoisonError::into_inner);
        if disk.file.is_none() {
            let mut found = Left::default();
            disk.open(&self.dir, &mut found)?;
            found.files.extend(disk.file.iter().map(|(_, name)| name.clone()));
            *self.found.lock().unwrap_or_else(PoisonError::into_inner) = found;
        }
        Ok(disk)
    }

    /// Write `id`, beside whatever else its command waits for.
    pub(in crate::mux) fn put(self: &Arc<Self>, id: &str) -> Written {
        let (own, id) = (self.clone(), id.to_string());
        let put = move || -> io::Result<Pending> {
            let place = own.disk()?.put(&id)?;
            Ok(Pending { records: own, place: Mutex::new(Some(place)), admitted: false })
        };
        Written(self.runtime.spawn_blocking(put))
    }

    /// What an earlier process left of this machine, and the file, whose rows
    /// this process knows all.
    pub(in crate::mux) fn found(&self) -> Left {
        self.found.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Until what was over by now is off the disk, [`LIMIT`] at most.
    pub(in crate::mux) async fn settle(self: &Arc<Self>) {
        let own = self.clone();
        let settled = async {
            let _ = self.runtime.spawn_blocking(move || drop(own.disk())).await;
            while self.under_way.load(Ordering::SeqCst) > 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        let _ = tokio::time::timeout(LIMIT, settled).await;
    }
}

/// A row that is being written.
pub(in crate::mux) struct Written(tokio::task::JoinHandle<io::Result<Pending>>);

impl Written {
    pub(in crate::mux) async fn done(self) -> Result<Pending, Refused> {
        let why = |reason: &str| {
            Refused::new("command_record", Kind::Retry, format!("cannot record the command's id: {reason}"))
        };
        match tokio::time::timeout(LIMIT, self.0).await {
            Ok(Ok(Ok(pending))) => Ok(pending),
            Ok(Ok(Err(e))) => Err(why(&super::place::said(&e))),
            Ok(Err(e)) => Err(why(&podssh_ws::text::said(&e))),
            Err(_) => Err(why("the disk of the home gives no answer")),
        }
    }
}

/// The row of one command.
pub(in crate::mux) struct Pending {
    records: Arc<Records>,
    place: Mutex<Option<Place>>,
    /// It went out: from here on only its end clears the row.
    pub admitted: bool,
}

impl Pending {
    fn then(&self, act: impl FnOnce(&mut Disk, Place) + Send + 'static) {
        let Some(place) = self.place.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
        let records = self.records.clone();
        records.under_way.fetch_add(1, Ordering::SeqCst);
        self.records.runtime.spawn_blocking(move || {
            act(&mut records.disk.lock().unwrap_or_else(PoisonError::into_inner), place);
            records.under_way.fetch_sub(1, Ordering::SeqCst);
        });
    }

    pub(in crate::mux) fn over(&self) {
        self.then(Disk::clear);
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.admitted {
            return self.over();
        }
        // Nobody will hear of its end; the row stays.
        self.then(|disk, place| {
            if let (Place::Row(at), true) = (place, disk.rows) {
                disk.lost.push_back(at);
            }
        });
    }
}

/// What a file says.
#[derive(Default)]
struct Content {
    rows: Vec<(usize, Row)>,
    unnamed: u64,
}

impl Content {
    fn of(file: &File) -> io::Result<Content> {
        let mut bytes = Vec::new();
        file.take((ROW * (ROWS + 1)) as u64).read_to_end(&mut bytes)?;
        let mut content = Content::default();
        let (lines, rest) = bytes.as_chunks::<ROW>();
        let text = |line: &[u8; ROW]| std::str::from_utf8(line).unwrap_or("?").trim_end().to_string();
        let head = lines.first().and_then(|head| text(head).strip_prefix(HEAD)?.trim().parse().ok());
        // No first line: its process could name nothing.
        content.unnamed = head.unwrap_or(1) + u64::from(!rest.is_empty());
        for (at, line) in lines.iter().skip(1).enumerate() {
            let line = text(line);
            let row = line.split_once(' ').and_then(|(ms, id)| {
                let then: u64 = ms.parse().ok()?;
                good_id(id).then(|| Row::unknown(id, Duration::from_millis(now_ms().saturating_sub(then))))
            });
            match row {
                Some(row) => content.rows.push((at, row)),
                None if line.is_empty() => {}
                None => content.unnamed = content.unnamed.saturating_add(1),
            }
        }
        Ok(content)
    }
}

/// Add to `left` what the files of processes that died say, and give the
/// files that this report accounts for. The caller removes them only after
/// the report is in the stop mark.
pub(super) fn collect(dir: &Path, left: &mut Left) -> io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut known = HashMap::<String, usize>::new();
    for row in &left.rows {
        *known.entry(row.id.clone()).or_default() += 1;
    }
    let mut reported = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(END) {
            continue;
        }
        let path = entry.path();
        // Its process said itself what it knows.
        if left.files.contains(&name) {
            reported.push(path);
            continue;
        }
        let file = match options().open(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            file => file?,
        };
        match file.try_lock() {
            // Of a process that lives: a new one, or one that `unnamed` counts.
            Err(std::fs::TryLockError::WouldBlock) => continue,
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
            Ok(()) => {}
        }
        let content = Content::of(&file)?;
        for (_, row) in content.rows {
            match known.get_mut(&row.id).filter(|n| **n > 0) {
                Some(n) => *n -= 1,
                None => left.rows.push(row),
            }
        }
        left.unnamed = left.unnamed.saturating_add(content.unnamed);
        reported.push(path);
    }
    left.files.clear();
    Ok(reported)
}

#[cfg(test)]
#[path = "pending_tests.rs"]
mod tests;
