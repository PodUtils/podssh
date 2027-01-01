//! What a copy of many files has done (T-1309): one line for each file that
//! has its name, in a file of the cache directories (`podssh-cp-*.files`,
//! private), so that the same command run again after a kill does not send
//! those files once more. A file counts as done only while its source is what
//! it was and its destination is as the copy left it; each other one goes.
//!
//! It also keeps the tag of the run's temporary names: small files have no side
//! file of their own (`resume`), so the next run finds by the tag what a kill
//! left, and removes it. The journal goes when each file of the run is done.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use super::digest::{self, Sum};
use super::resume::{held, SideLock};

/// A file that is done, as its destination was left: its size, its time of
/// change where the copy saw it (seconds there, nanoseconds here), its digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub size: u64,
    pub mtime: Option<u128>,
    pub sum: Sum,
}

type Entries = HashMap<String, (String, Entry)>;

#[derive(Debug, Default)]
pub(crate) struct Journal {
    tag: String,
    went_on: std::sync::atomic::AtomicBool,
    into: Option<bool>,
    /// By destination: the state of the source, and the entry.
    before: Entries,
    /// None where no cache directory is, and while another run has the name.
    file: Mutex<Option<File>>,
    path: Option<PathBuf>,
    lock: Option<Arc<SideLock>>,
}

impl Journal {
    /// The journal of the copy that `parts` name: the server, the current
    /// directory, the paths and what the copy keeps.
    pub(super) fn open(parts: &[&str]) -> Journal {
        Journal::open_in(podssh_relay::cache::candidate_dirs(), parts)
    }

    pub(super) fn open_in(dirs: Vec<PathBuf>, parts: &[&str]) -> Journal {
        let tag = format!("{:016x}", rand::random::<u64>());
        let alone = Journal { tag: tag.clone(), ..Journal::default() };
        let mut hasher = Sha256::new();
        for part in parts {
            hasher.update(part.as_bytes());
            hasher.update([0]);
        }
        let sum: Sum = hasher.finalize().into();
        let name = format!("podssh-cp-{}.files", &digest::hex(&sum)[..16]);
        let Some(lock) = held(&dirs, &name) else { return alone };
        // One line per copied file. The token cache's 64 KiB limit fits only a few hundred.
        let saved = dirs.iter().find_map(|dir| {
            use podssh_relay::cache::{read_own_bytes, Others};
            let bytes = read_own_bytes(&dir.join(&name), Others::NoAccess, 256 << 20).ok()??;
            // A kill can split the last UTF-8 character as well as the JSON object.
            let end = bytes.iter().rposition(|&byte| byte == b'\n')?;
            read(std::str::from_utf8(&bytes[..end]).ok()?)
        });
        let went_on = saved.is_some();
        let (tag, into, before) = saved.unwrap_or_else(|| (tag, None, HashMap::new()));
        // Written whole once, which also drops a last line that a kill cut.
        let mut body = format!("{}\n", serde_json::json!({ "v": 1, "tag": tag, "into": into }));
        for (dest, (state, entry)) in &before {
            body.push_str(&line(dest, state, entry));
        }
        let Ok(path) = podssh_relay::cache::store_file_in_first(&dirs, &name, body.as_bytes()) else { return alone };
        let file = std::fs::OpenOptions::new().append(true).open(&path).ok();
        Journal { tag, went_on: went_on.into(), into, before, file: Mutex::new(file), path: Some(path), lock }
    }

    /// The temporary name of `leaf` in this copy, as `transfer::temp_name`
    /// makes them, the same in each run that goes on.
    pub(super) fn temp(&self, leaf: &str) -> String {
        format!(".{leaf}.podssh-{}.part", self.tag)
    }

    /// Whether an earlier run wrote here, which can have left temporary files.
    pub(super) fn went_on(&self) -> bool {
        self.went_on.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub(super) fn broken(&self) {
        self.went_on.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// A destination created by a partial run must not become the parent
    /// of a second copy of the same tree on restart.
    pub(super) fn use_subdirectory(&self, proposed: bool) -> bool {
        if let Some(into) = self.into {
            return into;
        }
        if let Some(file) = self.file.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = writeln!(file, "{}", serde_json::json!({"into": proposed}));
        }
        proposed
    }

    /// The entry of `dest`, when an earlier run copied it from a source in the
    /// state `state`.
    pub(super) fn done(&self, dest: &str, state: &str) -> Option<&Entry> {
        self.before.get(dest).filter(|(was, _)| was == state).map(|(_, entry)| entry)
    }

    pub(super) fn knows(&self, dest: &str) -> bool {
        self.before.contains_key(dest)
    }

    /// Whether an earlier run did any file.
    pub(super) fn any(&self) -> bool {
        !self.before.is_empty()
    }

    /// `dest` has its name. A disk that takes no more costs the next run a copy.
    pub(super) fn add(&self, dest: &str, state: &str, entry: &Entry) {
        if let Some(file) = self.file.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = file.write_all(line(dest, state, entry).as_bytes());
        }
    }

    /// Each file is done: nothing is left to go on with.
    pub(super) fn finish(self) {
        drop(self.file.into_inner());
        if let Some(path) = &self.path {
            let _ = std::fs::remove_file(path);
        }
        if let Some(lock) = &self.lock {
            lock.unlink();
        }
    }
}

fn line(dest: &str, state: &str, entry: &Entry) -> String {
    let object = serde_json::json!({
        "to": dest,
        "from": state,
        "size": entry.size,
        "mtime": entry.mtime.map(|n| n.to_string()),
        "sha256": digest::hex(&entry.sum),
    });
    format!("{object}\n")
}

/// The tag and the entries of a journal; a line that is not whole is no entry.
fn read(text: &str) -> Option<(String, Option<bool>, Entries)> {
    let mut lines = text.lines().filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok());
    let header = lines.next()?;
    let tag = header.get("tag")?.as_str()?.to_string();
    let mut into = header["into"].as_bool();
    if tag.len() != 16 || !tag.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let entry = |v: serde_json::Value| {
        let text = |name: &str| v.get(name).and_then(|t| t.as_str());
        let mtime = match v.get("mtime")? {
            serde_json::Value::Null => None,
            t => Some(t.as_str()?.parse().ok()?),
        };
        let entry = Entry { size: v.get("size")?.as_u64()?, mtime, sum: digest::from_hex(text("sha256")?)? };
        Some((text("to")?.to_string(), (text("from")?.to_string(), entry)))
    };
    let entries = lines
        .filter_map(|v| {
            if into.is_none() {
                into = v["into"].as_bool();
            }
            entry(v)
        })
        .collect();
    Some((tag, into, entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_run_knows_what_the_first_did_and_its_temporary_names() {
        let dir = std::env::temp_dir().join(format!("podssh-journal-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let open = || Journal::open_in(vec![dir.clone()], &["host", "a", "b"]);
        let entry = Entry { size: 3, mtime: Some(7), sum: [9; 32] };
        let first = open();
        assert!(!first.went_on() && !first.any());
        assert!(super::super::resume::is_temp(&first.temp("x y")), "a name that the copy may remove");
        let temp = first.temp("f");
        // A name with a line end is one line here.
        first.add("dst/a\nb", "local 3 1 1:1", &entry);
        // A tree journal outgrows the relay cache limit after a few hundred files.
        for n in 0..1024 {
            first.add(&n.to_string(), "local 3 1 1:1", &entry);
        }
        drop(first);
        // A kill in the middle of a line.
        let path = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).next().unwrap();
        let mut text = std::fs::read(&path).unwrap();
        text.extend_from_slice(b"{\"to\":\"dst/\xe2");
        std::fs::write(&path, text).unwrap();
        let second = open();
        assert!(second.went_on());
        assert_eq!(second.temp("f"), temp);
        assert_eq!(second.done("dst/a\nb", "local 3 1 1:1"), Some(&entry));
        assert_eq!(second.done("dst/a\nb", "local 4 2 1:1"), None, "the source changed");
        assert_eq!(second.before.len(), 1025);
        second.finish();
        assert!(!open().went_on(), "a copy that ended leaves nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
