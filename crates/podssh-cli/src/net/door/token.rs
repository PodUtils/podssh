//! The open sessions that the pair's token alone let in, before a net was the
//! node's door (`crate::net::stays`), by the layer's id of each. The next
//! binary gets them with the sessions, as a part of the run: the state of a
//! session says that the door let it in, and not that no list did.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use podssh_relay::session::SessionId;

use crate::node_upgrade::parts;

/// The part of the run.
const PART: &str = "door-token";
const ID: usize = 16;
/// The most that a part takes, under its 64 KiB; the sessions past them are
/// asked as each other one.
const MOST: usize = 4_000;
/// From how many on the ended ones are looked for.
const PRUNE: usize = 256;

/// Each session of this run, while its admission lives.
static HERE: Mutex<BTreeMap<[u8; ID], Weak<()>>> = Mutex::new(BTreeMap::new());

fn here() -> MutexGuard<'static, BTreeMap<[u8; ID], Weak<()>>> {
    HERE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The token let the session `id` in; its admission keeps the mark.
pub(super) fn mark(id: SessionId) -> Arc<()> {
    let mark = Arc::new(());
    let mut here = here();
    if here.len() >= PRUNE {
        here.retain(|_, mark| mark.strong_count() > 0);
    }
    here.insert(id.0, Arc::downgrade(&mark));
    mark
}

/// Whether the token let the session `id` in, in this run or before.
pub(super) fn was(id: &SessionId) -> bool {
    here().contains_key(&id.0) || handed().contains(&id.0)
}

fn handed() -> BTreeSet<[u8; ID]> {
    let body = parts::part(PART);
    body.map(|body| body.as_chunks::<ID>().0.iter().copied().collect()).unwrap_or_default()
}

/// The sessions `ids` go to the next binary: those of the token among them
/// are the part. The marks of a session that moves are gone by now, and its
/// place here is not.
pub(crate) fn hand(ids: impl Iterator<Item = SessionId>) {
    let ours: Vec<SessionId> = ids.filter(was).take(MOST).collect();
    match ours.is_empty() {
        true => parts::forget(PART),
        false => parts::keep(PART, &ours.iter().flat_map(|id| id.0).collect::<Vec<u8>>()),
    }
}

/// The next binary knows the part alone.
#[cfg(test)]
pub(super) fn tests_forget() {
    here().clear();
}
