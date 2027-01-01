//! What a node keeps beside its key of the net that is its door: the net's
//! name, its owner, and the last serial seen, in `KEYFILE.net`. The net's
//! document is a file of the cache. The net stays the door until its
//! document is here. A member
//! that connects brings it: of the same owner, and of the last serial or a
//! later one (`super::store::take_known`).
//!
//! The file names the key that it is for, so that a new key under the same
//! name has the door of a node of no net. A file that is there and does not
//! say what it should still says that there was a net. Where the key's
//! directory takes no file, the cache keeps it. `PODSSH_NET=no` is the word
//! of the node's owner that no net is its door, and no such file is read then.
//! A key for one run only has none.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use podssh_relay::cache::{self, Others};
use podssh_relay::identity::{file, PublicKey};
use serde_json::{json, Value};

use super::sign::{self, Signed};
use super::store::{self, Place};

/// What the file's name adds to the key's.
pub(crate) const SUFFIX: &str = ".net";

/// The net that the file names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    pub net: String,
    /// The fingerprint of the owner's key.
    pub owner: String,
    pub serial: u64,
    /// The SHA-256 of the document's bytes, as an owner can sign two of one
    /// serial; none where the file does not say it.
    pub sum: Option<String>,
}

impl Seen {
    fn of(signed: &Signed) -> Seen {
        let doc = &signed.doc;
        let sum = Some(signed.sum());
        Seen { net: doc.name.clone(), owner: sign::owner_fingerprint(&doc.owner), serial: doc.serial, sum }
    }

    /// Nothing of `other` is newer. A document of another owner, or another
    /// net, that the node's door read is the word of the host's user.
    fn covers(&self, other: &Seen) -> bool {
        (&self.owner, &self.net) == (&other.owner, &other.net)
            && (self.serial > other.serial || (self.serial == other.serial && self.sum == other.sum))
    }
}

/// The file, and what it says: none for one that does not say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Last {
    pub file: PathBuf,
    pub seen: Option<Seen>,
}

impl Last {
    /// It says more of the same net, or a net where `one` says none.
    fn newer_than(&self, one: &Last) -> bool {
        match (&self.seen, &one.seen) {
            (Some(mine), Some(one)) => mine.owner == one.owner && mine.net == one.net && mine.serial > one.serial,
            (mine, one) => mine.is_some() && one.is_none(),
        }
    }
}

/// The last document of an owner that is known here, and the file that says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Known {
    pub serial: u64,
    pub sum: Option<String>,
    pub file: PathBuf,
}

impl Known {
    fn of(last: Last) -> Option<Known> {
        let seen = last.seen?;
        Some(Known { serial: seen.serial, sum: seen.sum, file: last.file })
    }

    /// Whether this one counts and not `signed`, of the same owner: by the
    /// serial, or as another one of the same serial.
    pub(crate) fn beats(&self, signed: &Signed) -> bool {
        let other = || self.sum.as_ref().is_some_and(|sum| *sum != signed.sum());
        signed.doc.serial < self.serial || (signed.doc.serial == self.serial && other())
    }
}

/// A node's key of this process.
struct Kept {
    key: PathBuf,
    /// What the file says, once it was written or read whole.
    seen: Option<Seen>,
    /// The file was there.
    there: bool,
    /// A file that was not kept was said.
    said: bool,
}

static KEYS: Mutex<BTreeMap<[u8; 32], Kept>> = Mutex::new(BTreeMap::new());
/// One writer at a time, so that the highest serial stays.
static WRITING: Mutex<()> = Mutex::new(());

fn keys() -> MutexGuard<'static, BTreeMap<[u8; 32], Kept>> {
    KEYS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The node's key `me` is in the file `key`.
pub(crate) fn know(me: &PublicKey, key: &Path) {
    let mut keys = keys();
    if keys.get(&me.0).is_none_or(|kept| kept.key != key) {
        keys.insert(me.0, Kept { key: key.to_path_buf(), seen: None, there: false, said: false });
    }
}

/// [`know`] of the key kept at `place`, when there is one: for a step before
/// the key is loaded. A key that does not read is its load's to say.
pub(crate) fn know_at(place: &file::Place) -> Option<PublicKey> {
    let path = file::kept_path(place).ok()??;
    let me = file::existing(&file::Place::File(path.clone())).ok()??.public();
    know(&me, &path);
    Some(me)
}

fn beside(key: &Path) -> PathBuf {
    let mut name = key.file_name().unwrap_or_default().to_os_string();
    name.push(SUFFIX);
    key.with_file_name(name)
}

/// The file's name in the cache, where the key's directory takes none.
fn elsewhere(me: &PublicKey) -> String {
    format!("net-door-{}", &me.hex()[..16])
}

/// What is kept of the net that is the door of the node `me`: none when no
/// net was; `Err` when that cannot be read now.
pub(crate) fn of(me: &PublicKey) -> Result<Option<Last>, String> {
    let Some(key) = keys().get(&me.0).map(|kept| kept.key.clone()) else { return Ok(None) };
    if matches!(store::place(), Ok(Place::Off)) {
        return Ok(None);
    }
    let mut last = read(me, &beside(&key))?;
    let name = elsewhere(me);
    // A directory that this user may not look into has no file of this node.
    let mut other = cache::candidate_dirs().into_iter().map(|dir| dir.join(&name));
    if let Some(path) = other.find(|path| std::fs::symlink_metadata(path).is_ok()) {
        last = match (last, read(me, &path)) {
            (None, other) => other?,
            // Beside the key it is as old as the last write that the
            // directory took; the cache's is newer then.
            (Some(one), Ok(Some(other))) if other.newer_than(&one) => Some(other),
            (one, _) => one,
        };
    }
    if last.is_some() {
        there(me);
    }
    Ok(last)
}

fn there(me: &PublicKey) {
    if let Some(kept) = keys().get_mut(&me.0) {
        kept.there = true;
    }
}

/// Whether the file was there when this run last looked; no file is read.
pub(crate) fn known(me: &PublicKey) -> bool {
    keys().get(&me.0).is_some_and(|kept| kept.there || kept.seen.is_some())
}

fn read(me: &PublicKey, path: &Path) -> Result<Option<Last>, String> {
    let Some(bytes) = cache::read_own_bytes(path, Others::Read, cache::MAX_FILE)? else { return Ok(None) };
    let whole: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    if whole["key"].as_str().is_some_and(|key| key != me.fingerprint()) {
        return Ok(None);
    }
    let text = |field: &str| whole[field].as_str().filter(|text| !text.is_empty()).map(String::from);
    let seen = (|| {
        Some(Seen { net: text("net")?, owner: text("owner")?, serial: whole["serial"].as_u64()?, sum: text("sum") })
    })();
    Ok(Some(Last { file: path.to_path_buf(), seen }))
}

/// `signed` is a net of the nodes of this process that it names, as a member
/// or as a removed key: each keeps it.
pub(crate) fn note_each(signed: &Signed) {
    for me in all().iter().filter(|me| super::netted::names(&signed.doc, me)) {
        note(me, signed);
    }
}

/// The document `signed`, which names the node `me`, is its door.
pub(crate) fn note(me: &PublicKey, signed: &Signed) {
    let seen = Seen::of(signed);
    let covered = |kept: &Kept| kept.seen.as_ref().is_some_and(|held| held.covers(&seen));
    if keys().get(&me.0).is_none_or(covered) {
        return;
    }
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let held = of(me).ok().flatten().and_then(|last| last.seen);
    let kept = match held.filter(|held| held.covers(&seen)) {
        Some(held) => Some(held),
        None => write(me, Some(&seen)).then_some(seen),
    };
    if let (Some(kept), Some(entry)) = (kept, keys().get_mut(&me.0)) {
        entry.seen = Some(kept);
    }
}

/// A net is the door of the node `me`, as a hand-over says alone: which net is
/// not known.
pub(crate) fn note_some(me: &PublicKey) {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    if matches!(of(me), Ok(None)) {
        write(me, None);
    }
}

/// Keep `seen` for `me`: whether a file took it. One that did not is said
/// once, with what the node's owner can do.
fn write(me: &PublicKey, seen: Option<&Seen>) -> bool {
    let Some(key) = keys().get(&me.0).map(|kept| kept.key.clone()) else { return false };
    if matches!(store::place(), Ok(Place::Off)) {
        return false;
    }
    let mut whole = json!({ "key": me.fingerprint() });
    if let Some(seen) = seen {
        whole["net"] = json!(seen.net);
        whole["owner"] = json!(seen.owner);
        whole["serial"] = json!(seen.serial);
        whole["sum"] = json!(seen.sum);
    }
    let body = format!("{whole}\n");
    let path = beside(&key);
    let Err(why) = store::replace(&path, body.as_bytes()) else {
        // One file says it, which the node's owner can take away.
        cache::remove_named_from(&cache::candidate_dirs(), &elsewhere(me));
        return true;
    };
    let (kept, line) = match cache::store_file(&elsewhere(me), body.as_bytes()) {
        Ok(other) => (true, format!("{} goes to the cache, {}: {why}", path.display(), other.display())),
        Err(also) => (
            false,
            format!(
                "podssh cannot keep that a net is this node's door ({why}; {also}): keep the net's document in its \
                 place, or give the node an --allow file"
            ),
        ),
    };
    let said = keys().get_mut(&me.0).is_some_and(|kept| std::mem::replace(&mut kept.said, true));
    if !said {
        podssh_ssh::err_line!("podssh: the net: {line}");
    }
    kept
}

/// The nodes of this process.
fn all() -> Vec<PublicKey> {
    keys().keys().map(|key| PublicKey(*key)).collect()
}

/// The net of the nodes of this process, by which the channel takes
/// its document. None where two nodes have two nets.
pub(crate) fn net() -> Option<(Seen, PathBuf)> {
    let all = all();
    let mut last = all.iter().filter_map(|me| of(me).ok().flatten()).filter_map(|last| Some((last.seen?, last.file)));
    let first = last.next()?;
    last.try_fold(first, |a, b| match (&a.0.owner, &a.0.net) == (&b.0.owner, &b.0.net) {
        true => Some(if b.0.serial > a.0.serial { b } else { a }),
        false => None,
    })
}

/// Whether `signed`, which a member brought, is of the net `seen` and has a
/// node of this process, as a member or as a removed key: one of the same
/// owner that has neither says nothing of this door.
pub(crate) fn is_ours(signed: &Signed, seen: &Seen) -> Result<(), String> {
    let doc = &signed.doc;
    if doc.name != seen.net {
        return Err(format!("it is the net {}, and the net {} is this node's door", doc.name, seen.net));
    }
    let all = all();
    match all.iter().any(|me| super::netted::names(doc, me)) {
        true => Ok(()),
        false => Err(format!(
            "its serial {} does not name this node: the net's owner adds it with podssh net add NAME {}",
            doc.serial,
            all.first().map(ToString::to_string).unwrap_or_default()
        )),
    }
}

/// The last document of the net of `owner` that a node of this process saw.
pub(crate) fn last_of(owner: &str) -> Option<Known> {
    let all = all();
    let last = all.iter().filter_map(|me| of(me).ok().flatten());
    let of_owner = last.filter(|last| last.seen.as_ref().is_some_and(|seen| seen.owner == owner));
    of_owner.filter_map(Known::of).max_by_key(|known| known.serial)
}

/// The last document of the same net that the node `me` saw, when it is not
/// the one that is here, `signed`: the node reads the last one or a later
/// one.
pub(crate) fn newer(me: &PublicKey, signed: &Signed) -> Option<Known> {
    let doc = &signed.doc;
    let is = |seen: &Seen| seen.owner == sign::owner_fingerprint(&doc.owner) && seen.net == doc.name;
    // What this run read already needs no file.
    let (read, key) = keys().get(&me.0).map(|kept| (kept.seen.clone(), kept.key.clone()))?;
    if let Some(Seen { serial, sum, .. }) = read.filter(|seen| is(seen) && seen.serial >= doc.serial) {
        return (serial > doc.serial).then(|| Known { serial, sum, file: beside(&key) });
    }
    let last = of(me).ok().flatten().filter(|last| last.seen.as_ref().is_some_and(is))?;
    Known::of(last).filter(|known| doc.serial < known.serial)
}

/// [`newer`] of each node of this process.
pub(crate) fn newer_here(signed: &Signed) -> Option<Known> {
    all().iter().find_map(|me| newer(me, signed))
}

/// The process of the node `me` ends here, for a test.
#[cfg(test)]
pub(super) fn tests_end(me: &PublicKey) {
    keys().remove(&me.0);
    crate::node_upgrade::parts::forget(&super::netted::part(me));
}

#[cfg(test)]
#[path = "latch_tests.rs"]
mod tests;
