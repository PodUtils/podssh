//! The last good reading of each list that is a door of this process: the
//! net's document, the files of `--allow`, and the file of `--revoked`
//! (`super::watch` looks at them). When one changed, it takes the place of the
//! last, and then each open session asks again (`podssh_relay::e2e::door`).
//!
//! The net's document is signed, so one that reads is whole. The other files
//! have no such mark, and a person or a copy writes one in parts: a change of
//! them counts once the file stood still for [`SETTLE`], and until then a key
//! of each reading since the last good one is on the list. An allowlist with
//! nothing in it is no list, as a disk that is full leaves one.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use podssh_relay::cache::{self, Others};
use podssh_relay::e2e::Ask;
use podssh_relay::grant::Revoked;
use podssh_relay::identity::allow::Allowlist;
use podssh_relay::identity::PublicKey;

use crate::net::store::{self, Held, Place};

/// How often the files are looked at: a change of the net's document ends a
/// session this long after it, at most.
pub(super) const LOOK: Duration = Duration::from_secs(2);
/// How long a list with no signature must stand still before it counts, from
/// the last change that a look saw. So a key taken off `--allow`, or a serial
/// put into `--revoked`, ends its session about 12 s later, at most. A writer
/// that rests longer than this in the middle of the list is taken for done.
const SETTLE: Duration = Duration::from_secs(10);
/// How long the same text must stand in a file that somebody writes again and
/// again, as a tool of the host does: such a list must count too.
const REWRITTEN: Duration = Duration::from_secs(60);

/// A list with no signature, as its file was: two are compared by the text.
pub(crate) struct Plain<L> {
    text: String,
    /// When the file last changed, by its own word: a writer that puts the
    /// same text again is not done.
    at: Option<SystemTime>,
    list: L,
}

/// The keys of `--allow`.
pub(crate) type Keys = Plain<Allowlist>;
/// The serials of `--revoked`.
pub(super) type Serials = Plain<Revoked>;

/// Two readings of a list.
pub(super) trait Same {
    /// Whether a reading is whole when it reads at all.
    const SIGNED: bool = false;
    /// What holds while the list does not read, for the owner's line.
    const UNTIL: &str;
    /// They say the same.
    fn same(&self, other: &Self) -> bool;
    /// Nobody wrote the file between them.
    fn still(&self, other: &Self) -> bool {
        self.same(other)
    }
}

impl Same for Held {
    const SIGNED: bool = true;
    const UNTIL: &str = "nobody new comes in by the net";
    fn same(&self, other: &Held) -> bool {
        self.signed.bytes == other.signed.bytes
    }
}

impl Same for Keys {
    const UNTIL: &str = "no new session comes in by a key of it";
    fn same(&self, other: &Keys) -> bool {
        self.text == other.text
    }
    fn still(&self, other: &Keys) -> bool {
        self.same(other) && self.at == other.at
    }
}

impl Same for Serials {
    const UNTIL: &str = "this node takes no grant";
    fn same(&self, other: &Serials) -> bool {
        self.text == other.text
    }
    fn still(&self, other: &Serials) -> bool {
        self.same(other) && self.at == other.at
    }
}

/// One list: where it is, and its readings.
pub(super) struct List<K, T> {
    pub(super) at: K,
    /// The last good one, by which the open sessions stay.
    pub(super) last: Option<Arc<T>>,
    /// Each other one that was read since, the newest at the end: not settled
    /// yet. A new session can have come in by any of them.
    next: Vec<Arc<T>>,
    /// Since when the file of the newest one stands still.
    since: Instant,
    /// Since when it says the same.
    same_since: Instant,
    /// A new session's reading came between a look's read and its result.
    pub(super) seen: u64,
    /// Whether it does not read now, and whether that was said.
    fault: Option<bool>,
}

/// The most readings kept of a list that does not settle.
const READINGS: usize = 16;

impl<K, T: Same> List<K, T> {
    pub(super) fn new(at: K, first: Option<T>) -> List<K, T> {
        let now = Instant::now();
        let last = first.map(Arc::new);
        List { at, last, next: Vec::new(), since: now, same_since: now, seen: 0, fault: None }
    }

    /// `got`, a reading that is good, at `now`: whether the open sessions must
    /// be asked, as the last good one is another from now on, or as one that a
    /// session can have come in by went away.
    fn good(&mut self, got: T, now: Instant) -> bool {
        if self.last.as_ref().is_some_and(|last| last.same(&got)) {
            return !std::mem::take(&mut self.next).is_empty();
        }
        if !self.next.last().is_some_and(|next| next.still(&got)) {
            self.since = now;
            match self.next.last().is_some_and(|next| next.same(&got)) {
                true => drop(self.next.pop()),
                false => self.same_since = now,
            }
            self.next.push(Arc::new(got));
            if self.next.len() > READINGS {
                self.next.remove(0);
            }
        }
        let stands = |since, wait| now.duration_since(since) >= wait;
        if T::SIGNED || stands(self.since, SETTLE) || stands(self.same_since, REWRITTEN) {
            self.last = self.next.pop();
            self.next.clear();
            return true;
        }
        false
    }

    /// The last good one, and each one that did not settle.
    fn each(&self) -> impl Iterator<Item = &Arc<T>> {
        self.last.iter().chain(&self.next)
    }

    /// What a look read: whether the open sessions must be asked, and the line
    /// to say. A fault is said at its second look, as most pass at once.
    pub(super) fn looked(
        &mut self,
        got: Result<Option<T>, String>,
        shown: &str,
        now: Instant,
    ) -> (bool, Option<String>) {
        let why = match got {
            Ok(Some(got)) => {
                let line = (self.fault.take() == Some(true)).then(|| format!("{shown} is read again"));
                return (self.good(got, now), line);
            }
            Ok(None) => "it is gone".to_string(),
            Err(why) => why,
        };
        // The file changed: what was read of it before starts anew.
        (self.since, self.same_since) = (now, now);
        // Nobody is open by a list that never read, and the start said why.
        if self.last.is_none() {
            return (false, None);
        }
        let line = (self.fault == Some(false)).then(|| {
            let until = T::UNTIL;
            format!(
                "{shown} is no good list now: {why}: the open sessions go on by the last good one, and {until} until \
                 this one is right"
            )
        });
        self.fault = Some(self.fault.is_some());
        (false, line)
    }
}

pub(super) struct Lists {
    pub(super) nets: Vec<List<Place, Held>>,
    pub(super) allows: Vec<List<PathBuf, Keys>>,
    pub(super) revoked: Vec<List<PathBuf, Serials>>,
    /// Look now, not at the next [`LOOK`].
    pub(super) asked: bool,
    /// A new session's reading changed what the open ones are asked by.
    pub(super) changed: bool,
    pub(super) changed_at: Option<Instant>,
}

pub(super) static LISTS: Mutex<Lists> = Mutex::new(Lists {
    nets: Vec::new(),
    allows: Vec::new(),
    revoked: Vec::new(),
    asked: false,
    changed: false,
    changed_at: None,
});
pub(super) static WAKE: Condvar = Condvar::new();

pub(super) fn lists() -> MutexGuard<'static, Lists> {
    LISTS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn at<'a, K: PartialEq, T>(all: &'a mut [List<K, T>], at: &K) -> Option<&'a mut List<K, T>> {
    all.iter_mut().find(|list| list.at == *at)
}

/// Look at the net's document of this process from now on.
pub(crate) fn watch_net() {
    let Ok(place) = store::place() else { return };
    if place == Place::Off || at(&mut lists().nets, &place).is_some() {
        return;
    }
    let first = store::latest_at(&place).ok().flatten();
    add(&mut lists().nets, place, first);
    super::watch::start();
}

/// Look at the allowlist at `path` from now on.
pub(crate) fn watch_allow(path: &Path) {
    let path = path.to_path_buf();
    if at(&mut lists().allows, &path).is_some() {
        return;
    }
    let first = keys(&path).ok().flatten();
    add(&mut lists().allows, path, first);
    super::watch::start();
}

/// Look at the file of revoked serials at `path` from now on.
pub(crate) fn watch_revoked(path: &Path) {
    let path = path.to_path_buf();
    if at(&mut lists().revoked, &path).is_some() {
        return;
    }
    let first = serials(&path).ok().flatten();
    add(&mut lists().revoked, path, first);
    super::watch::start();
}

fn add<K: PartialEq, T: Same>(all: &mut Vec<List<K, T>>, place: K, first: Option<T>) {
    if at(all, &place).is_none() {
        all.push(List::new(place, first));
    }
}

/// The file at `path`, whole, and when it last changed.
fn text_of(path: &Path) -> Result<Option<(String, Option<SystemTime>)>, String> {
    #[cfg(all(test, unix))]
    super::watch::tests::hook(path);
    let text = cache::read_own(path, Others::Read)?;
    let at = std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
    Ok(text.map(|text| (text, at)))
}

/// The allowlist at `path`. An empty one is a fault: a person means it seldom,
/// and an editor, a copy or a full disk leaves one.
pub(crate) fn keys(path: &Path) -> Result<Option<Keys>, String> {
    let Some((text, at)) = text_of(path)? else { return Ok(None) };
    if text.trim().is_empty() {
        return Err("it is empty (a line with # alone lets nobody in)".into());
    }
    let list = Allowlist::parse(&text);
    Ok(Some(Plain { text, at, list }))
}

/// The revoked serials in the file at `path`; an empty one revokes none, and
/// ends nobody.
pub(super) fn serials(path: &Path) -> Result<Option<Serials>, String> {
    let Some((text, at)) = text_of(path)? else { return Ok(None) };
    let list = Revoked::read(path)?;
    // The list is of this text only when nobody wrote between the two.
    match text_of(path)? {
        Some((after, _)) if after == text => Ok(Some(Plain { text, at, list })),
        _ => Err("it changes while it is read".into()),
    }
}

/// A new session read `held` as the net's document: from now on it is the
/// last good one, so that no open session is asked by an older one.
pub(crate) fn saw_net(held: &Held) {
    let Ok(place) = store::place() else { return };
    let mut lists = lists();
    let Some(list) = at(&mut lists.nets, &place) else { return };
    if list.last.as_ref().is_some_and(|last| last.same(held)) {
        return;
    }
    list.good(held.clone(), Instant::now());
    list.seen += 1;
    lists.changed = true;
    WAKE.notify_all();
}

/// A new session came in by the allowlist at `path`: what the file says now is
/// a reading of it too.
pub(crate) fn saw_allow(path: &Path) {
    let Ok(Some(got)) = keys(path) else { return };
    let mut lists = lists();
    let Some(list) = at(&mut lists.allows, &path.to_path_buf()) else { return };
    let last = list.next.last().or(list.last.as_ref());
    if last.is_some_and(|last| last.same(&got)) {
        return;
    }
    let ask = list.good(got, Instant::now());
    list.seen += 1;
    lists.changed |= ask;
    WAKE.notify_all();
}

/// Look at the files now: this process wrote one.
pub(crate) fn look_now() {
    lists().asked = true;
    WAKE.notify_all();
}

/// The last good document of the net; none when none was read in this run.
pub(crate) fn net_was() -> Option<Arc<Held>> {
    let place = store::place().ok()?;
    at(&mut lists().nets, &place)?.last.clone()
}

/// Whether the last good list at `path` gives `key` what a session asked;
/// `None` when none was read in this run. An exit's target is never one of a
/// key of the list.
pub(crate) fn allows(path: &Path, key: &PublicKey, ask: &Ask) -> Option<Result<(), String>> {
    let (last, each) = {
        let mut lists = lists();
        let list = at(&mut lists.allows, &path.to_path_buf())?;
        (list.last.clone()?, list.each().cloned().collect::<Vec<_>>())
    };
    let last = &last.list;
    let gives = |list: &Allowlist| match ask {
        Ask::Target => list.reaches_target(key),
        Ask::Route(route) => list.grants(key, route),
        Ask::Exit { .. } => false,
    };
    if each.iter().any(|one| gives(&one.list)) {
        return Some(Ok(()));
    }
    Some(Err(match (last.admits(key), ask) {
        (true, Ask::Route(route)) => format!("{} does not give it the route {route}", path.display()),
        (true, _) => format!("its lines in {} do not give it the target with no route", path.display()),
        (false, _) => format!("it is not in {}", path.display()),
    }))
}

/// The file of each list of this process; `None` when one of them did not
/// read, as nobody knows then what it said.
pub(crate) fn files() -> Option<Vec<PathBuf>> {
    let lists = lists();
    let mut files = Vec::new();
    for net in &lists.nets {
        match (&net.last, &net.at) {
            (Some(held), _) => files.push(held.path.clone()),
            // A host with no net has no such file.
            (None, Place::Cache) => {}
            (None, _) => return None,
        }
    }
    let read = |last: bool, path: &PathBuf| last.then(|| path.clone());
    for list in &lists.allows {
        files.push(read(list.last.is_some(), &list.at)?);
    }
    for list in &lists.revoked {
        files.push(read(list.last.is_some(), &list.at)?);
    }
    Some(files)
}

/// Whether the last good list at `path` has a line of `key`.
#[cfg_attr(not(feature = "iroh"), allow(dead_code))]
pub(crate) fn lists_key(path: &Path, key: &PublicKey) -> bool {
    let mut lists = lists();
    let Some(list) = at(&mut lists.allows, &path.to_path_buf()) else { return false };
    list.each().any(|one| one.list.admits(key))
}

/// When the open sessions were last asked again.
#[cfg_attr(not(feature = "iroh"), allow(dead_code))]
pub(crate) fn changed_at() -> Option<Instant> {
    lists().changed_at
}

/// The open sessions are asked again now.
#[cfg(all(test, feature = "iroh"))]
pub(crate) fn tests_changed() {
    lists().changed_at = Some(Instant::now());
}

/// `Err` when the last good list of `path` names the grant `serial` of
/// `issuer`; a list that was never read names none.
pub(crate) fn serial(path: &Path, issuer: &PublicKey, serial: u64) -> Result<(), String> {
    let last = at(&mut lists().revoked, &path.to_path_buf()).and_then(|list| list.last.clone());
    let Some(last) = last else { return Ok(()) };
    last.list.check(issuer, serial).map_err(|why| format!("{why} in {}", path.display()))
}

#[cfg(test)]
#[path = "lists_tests.rs"]
mod tests;
