//! The ECH cache kept across runs (T-1266): a [`pod_tls::ech::Store`] over
//! one private file of podssh's cache, so that a second run of a command
//! reads no HTTPS record for a name that the first one read.
//!
//! The file is `pod_core::files`'s: mode 0600 in a directory of this user's,
//! written whole under a random temporary name and renamed, and not read
//! when it is a symbolic link, another user's, open to others or larger than
//! [`MAX_FILE`]. Each change is a read, an edit and a write under a lock
//! file, so that two runs at once lose no entry. Every refusal here is silent:
//! the cache stays in memory, and the next run reads the record again.
//! Under `PODSSH_ECH=no` nothing is read or written.
//!
//! One line for each name: `NAME TAB END TAB TEXT`, `END` the wall-clock
//! second at which the entry ends and `TEXT` pod-tls's `list BASE64` or
//! `none`. A line that does not parse, an end in the past or past pod-tls's
//! ceiling, and a last line with no newline (a torn write) are dropped.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pod_core::files::{load_file_from, private_dir, store_file_in_first, MAX_FILE};
use pod_core::lock::{FileLock, Mode};
use pod_tls::ech::store::{expires_at, left_until};
use pod_tls::ech::{Lookup, Mode as EchMode, Store};

/// The file, in the cache.
pub const FILE: &str = "ech-lists.txt";
/// The lock of its changes, beside it.
const LOCK: &str = "ech-lists.lock";
const HEADER: &str = "# podssh ech lists v1";
/// The names kept; past it, the entry that ends first goes.
pub const MOST: usize = 64;
/// A line longer than this is no list that podssh wrote.
const LINE_MAX: usize = 4096;
/// A change waits this long for another run's lock, then is lost.
const LOCK_WAIT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    name: String,
    end: u64,
    text: String,
}

/// The seconds since the epoch; 0 on a clock before it, which ends each entry.
fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A name as the cache keys it: letters, digits, `.`, `-` and `_` alone, so
/// that no name breaks a line.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// The entries of `text` that are good at `now`.
fn parse(text: &str, now: u64) -> Vec<Entry> {
    // A last line with no newline may be cut short, and a cut list can still
    // decode.
    let Some(whole) = text.rfind('\n').map(|at| &text[..at]) else { return Vec::new() };
    let mut entries: Vec<Entry> = Vec::new();
    for line in whole.lines().filter(|l| !l.starts_with('#') && l.len() <= LINE_MAX) {
        let mut parts = line.splitn(3, '\t');
        let (Some(name), Some(end), Some(text)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Ok(end) = end.parse::<u64>() else { continue };
        if !valid_name(name) || left_until(end, now).is_none() || Lookup::from_text(text).is_none() {
            continue;
        }
        entries.retain(|e| e.name != name);
        entries.push(Entry { name: name.to_string(), end, text: text.to_string() });
    }
    entries
}

/// The file's text for `entries`, the ones that end last when it is too long.
fn render(mut entries: Vec<Entry>) -> String {
    entries.sort_by_key(|e| std::cmp::Reverse(e.end));
    entries.truncate(MOST);
    loop {
        let mut text = format!("{HEADER}\n");
        for e in &entries {
            text.push_str(&format!("{}\t{}\t{}\n", e.name, e.end, e.text));
        }
        if text.len() as u64 <= MAX_FILE || entries.pop().is_none() {
            return text;
        }
    }
}

/// What `dirs` keep for `name` at `now`, and the time left for it.
fn lookup_at(dirs: &[PathBuf], name: &str, now: u64) -> Option<(Lookup, Duration)> {
    let text = load_file_from(dirs, FILE)?;
    let entry = parse(&text, now).into_iter().find(|e| e.name == name)?;
    Some((Lookup::from_text(&entry.text)?, left_until(entry.end, now)?))
}

/// Edit the file of the first directory of `dirs` that takes it, under its
/// lock: `change` gets the entries good at `now` and says whether to write.
fn change_at(dirs: &[PathBuf], now: u64, change: impl Fn(&mut Vec<Entry>) -> bool) {
    for dir in dirs {
        if private_dir(dir).is_err() {
            continue;
        }
        let Ok(_lock) = FileLock::lock_within(&dir.join(LOCK), Mode::Exclusive, LOCK_WAIT) else { return };
        let one = std::slice::from_ref(dir);
        let mut entries = load_file_from(one, FILE).map(|t| parse(&t, now)).unwrap_or_default();
        if !change(&mut entries) {
            return;
        }
        if store_file_in_first(one, FILE, render(entries).as_bytes()).is_ok() {
            return;
        }
    }
}

fn save_at(dirs: &[PathBuf], name: &str, found: &Lookup, ttl: Duration, now: u64) {
    let Some(text) = found.to_text().filter(|_| valid_name(name)) else { return };
    let end = expires_at(now, ttl);
    change_at(dirs, now, |entries| {
        entries.retain(|e| e.name != name);
        entries.push(Entry { name: name.to_string(), end, text: text.clone() });
        true
    });
}

fn forget_at(dirs: &[PathBuf], name: &str, now: u64) {
    change_at(dirs, now, |entries| {
        let before = entries.len();
        entries.retain(|e| e.name != name);
        entries.len() != before
    });
}

/// The store of the process's cache of lists, over the directories of
/// podssh's cache.
pub struct FileStore {
    dirs: Vec<PathBuf>,
}

impl FileStore {
    pub fn new(dirs: Vec<PathBuf>) -> FileStore {
        FileStore { dirs }
    }

    /// Whether the process asks for ECH at all: under `no`, no file is
    /// touched.
    fn on(&self) -> bool {
        crate::ech::mode() != EchMode::Off
    }
}

impl Store for FileStore {
    fn load(&self, name: &str) -> Option<(Lookup, Duration)> {
        self.on().then(|| lookup_at(&self.dirs, name, now_secs())).flatten()
    }

    fn save(&self, name: &str, found: &Lookup, ttl: Duration) {
        if self.on() {
            save_at(&self.dirs, name, found, ttl, now_secs());
        }
    }

    fn forget(&self, name: &str) {
        if self.on() {
            forget_at(&self.dirs, name, now_secs());
        }
    }
}

#[cfg(test)]
#[path = "ech_store_tests.rs"]
mod tests;
