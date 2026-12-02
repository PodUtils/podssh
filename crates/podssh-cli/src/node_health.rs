//! The health of each road of a node (T-1075), for `podssh status`, which
//! asks no node: the node keeps one small private file for its label,
//! `roads-LABEL.json` in the cache, with each road's state (online,
//! connecting or ended), since when, and the line that said why it is not
//! online. A thread of its own process writes it at each change, and each
//! 30 s while nothing changes, so that a file whose `at_ms` stops moving
//! tells of a node that is gone without a word; a node that stops removes
//! it. The states come from each road's own words: the pair's road says
//! `online` at each socket that the relay took, and another line after each
//! try that gave none or each socket that ended (pod-relay's
//! `NodeConfig::say`); the DERP road's events have kinds (pod-derp's
//! `far::ONLINE`, `ENDED`, `UNREACHABLE`). A cache that takes no write loses
//! the field of `status` alone: the roads go on.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use podssh_relay::derp::{self, far};
use serde_json::{json, Value};

/// The names of the roads, as `status` shows them.
pub(crate) const PAIR: &str = "pair";
pub(crate) const DERP: &str = "derp";

/// How often the writer looks for a change.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// How often the file is written while nothing changes.
const BEAT_MS: i64 = 30_000;
/// A file older than this is of a node that stopped without a word: three
/// beats missed.
const STALE_MS: i64 = 3 * BEAT_MS;
/// The most characters of a road's last line kept.
const WHY_MOST: usize = 200;
/// The prefix and the suffix of each node's file.
const PREFIX: &str = "roads-";
const SUFFIX: &str = ".json";

/// The state of one road.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// The road takes sessions.
    Online,
    /// The road is down, and its loop connects again.
    Connecting,
    /// The road ended for good, as its last line says.
    Ended,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Online => "online",
            State::Connecting => "connecting",
            State::Ended => "ended",
        }
    }
}

/// One road's state, since when, and why it is not online.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Road {
    state: State,
    since_ms: i64,
    why: Option<String>,
}

/// The roads of this process's node.
struct Kept {
    label: String,
    roads: BTreeMap<&'static str, Road>,
    /// Moves at each change, so that the writer sees one.
    changes: u64,
    /// The node stopped: the writer removes the file and ends.
    done: bool,
}

static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();

fn kept() -> Option<MutexGuard<'static, Kept>> {
    // A thread that panicked with the lock leaves the roads as they were.
    KEPT.get().map(|kept| kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

/// The file of `label`, or none for a label that the store refuses.
fn file(label: &str) -> Option<String> {
    podssh_relay::pair::file_name(label).ok().map(|_| format!("{PREFIX}{label}{SUFFIX}"))
}

/// Keep the roads of the node `label`, once a process, with a writer of
/// their file; a label that the store refuses keeps none.
pub(crate) fn keep(label: &str) {
    let Some(name) = file(label) else { return };
    let fresh = Kept { label: label.to_string(), roads: BTreeMap::new(), changes: 0, done: false };
    if KEPT.set(Mutex::new(fresh)).is_err() {
        return;
    }
    // A thread, not a task: the roads run their own runtimes.
    let _ = std::thread::Builder::new().name("road-health".into()).spawn(move || write_each(&name));
}

/// The writer: the file at each change and each beat, until the node
/// stops. It writes under the lock, so that [`forget`]'s removal comes
/// after the last write, never before it.
fn write_each(name: &str) {
    let (mut written, mut last_ms) = (None, 0_i64);
    loop {
        std::thread::sleep(LOOK_EVERY);
        let now = crate::pairs::now_ms();
        let Some(kept) = kept() else { return };
        if kept.done {
            return;
        }
        if written == Some(kept.changes) && now.saturating_sub(last_ms) < BEAT_MS {
            continue;
        }
        if podssh_relay::cache::store_file(name, body(&kept, now).to_string().as_bytes()).is_ok() {
            (written, last_ms) = (Some(kept.changes), now);
        }
    }
}

/// The file's body: the node's label, when it was written, this process,
/// and each road.
fn body(kept: &Kept, at_ms: i64) -> Value {
    let roads = kept.roads.iter().map(|(name, road)| {
        json!({ "road": name, "state": road.state.word(), "since_ms": road.since_ms, "why": road.why })
    });
    json!({ "label": kept.label, "at_ms": at_ms, "pid": std::process::id(), "roads": roads.collect::<Vec<_>>() })
}

/// The road `road` is now in `state`, for `why`. The first line of a state
/// stays its why, as the lines of a retry say the same again.
pub(crate) fn tell(road: &'static str, state: State, why: Option<&str>) {
    let Some(mut kept) = kept() else { return };
    if kept.roads.get(road).is_some_and(|now| now.state == state) {
        return;
    }
    let why = why.map(|line| line.chars().take(WHY_MOST).collect::<String>());
    kept.roads.insert(road, Road { state, since_ms: crate::pairs::now_ms(), why });
    kept.changes += 1;
}

/// The node stopped: its file goes now, and nothing more is written.
pub(crate) fn forget() {
    let Some(mut kept) = kept() else { return };
    kept.done = true;
    if let Some(name) = file(&kept.label) {
        podssh_relay::cache::remove_named_from(&podssh_relay::cache::candidate_dirs(), &name);
    }
}

/// The pair's road's lines, `say` beside them: `online` is the road up,
/// each other line of the road a try that gave no socket, or one that ended.
pub(crate) fn pair_say(label: &str, say: crate::node_expiry::Say) -> crate::node_expiry::Say {
    keep(label);
    tell(PAIR, State::Connecting, None);
    Arc::new(move |line: String| {
        match state_of_pair_line(&line) {
            State::Online => tell(PAIR, State::Online, None),
            other => tell(PAIR, other, Some(&line)),
        }
        say(line)
    })
}

/// The state that a line of the pair's road says.
fn state_of_pair_line(line: &str) -> State {
    match line.starts_with("online") {
        true => State::Online,
        false => State::Connecting,
    }
}

/// The DERP road's events as lines of `say`, as `derp::events` makes them,
/// each telling the road's health too.
pub(crate) fn derp_events(say: derp::Say) -> Arc<dyn pod_core::Events> {
    tell(DERP, State::Connecting, None);
    Arc::new(move |event: pod_core::Event| {
        if let Some(state) = state_of_derp(event.kind) {
            let why = (state != State::Online).then_some(event.text.as_str());
            tell(DERP, state, why);
        }
        say(event.text)
    })
}

/// The state that an event of the DERP road says; none for one that
/// changes none (a retry's wait, a move, a server's word).
fn state_of_derp(kind: &str) -> Option<State> {
    match kind {
        far::ONLINE => Some(State::Online),
        far::ENDED | far::UNREACHABLE => Some(State::Connecting),
        _ => None,
    }
}

/// `roads` of `podssh status`: each node's roads that the cache holds, by
/// its label; an empty list with none.
pub(crate) fn status_value() -> Value {
    let now = crate::pairs::now_ms();
    let names = podssh_relay::cache::names_from(&podssh_relay::cache::read_dirs(), PREFIX, SUFFIX);
    let each = names.iter().filter_map(|name| of_text(&podssh_relay::cache::load_file(name)?, now));
    Value::Array(each.collect())
}

/// One node's entry of `roads` from its file's text; none for a text that
/// does not read as one. `stale`: the node wrote nothing for three beats.
fn of_text(text: &str, now_ms: i64) -> Option<Value> {
    let kept: Value = serde_json::from_str(text).ok()?;
    let label = kept["label"].as_str()?;
    let at_ms = kept["at_ms"].as_i64()?;
    let roads = kept["roads"].as_array()?;
    let stale = now_ms.saturating_sub(at_ms) > STALE_MS;
    Some(json!({ "label": label, "at_ms": at_ms, "pid": kept["pid"], "stale": stale, "roads": roads }))
}

#[cfg(test)]
#[path = "node_health_tests.rs"]
mod tests;
