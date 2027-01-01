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
//! `far::ONLINE`, `ENDED`, `UNREACHABLE`); a tunnel of Cloudflare's says
//! `registered at ...` for each connection that the edge took, and another
//! line for each that it lost (`quick::keep`); the iroh road is online while
//! its endpoint holds a connection to a home relay, as the endpoint's own
//! status of its relays says, with the relay and whether direct paths may
//! take UDP as its path (`via`). A cache that takes no write loses the field
//! of `status` alone: the roads go on.

// One startup decision over the same set of roads (T-1377).
#[path = "node_start.rs"]
pub(crate) mod start;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use podssh_relay::derp::{self, far};
use serde_json::{json, Value};

/// The names of the roads, as `status` shows them.
pub(crate) const PAIR: &str = "pair";
pub(crate) const DERP: &str = "derp";
pub(crate) const TUNNEL: &str = "tunnel";
#[cfg_attr(not(feature = "iroh"), allow(dead_code))]
pub(crate) const IROH: &str = "iroh";

/// How often the writer looks for a change.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// How often the file is written while nothing changes.
const BEAT_MS: i64 = 30_000;
/// A file older than this is of a node that stopped without a word: three
/// beats missed.
const STALE_MS: i64 = 3 * BEAT_MS;
/// The most characters of a road's last line kept.
const WHY_MOST: usize = 200;
/// What the iroh road says while it dials its first relay.
const DIALLING: &str = "dialling the iroh relay";
const NO_HOME: &str = "no home relay";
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

/// One road's state, since when, why it is not online, and its path where
/// the road has one (the iroh road's relay).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Road {
    state: State,
    since_ms: i64,
    why: Option<String>,
    /// The last reason why it was not online, kept once it is (T-1377).
    last_failure: Option<String>,
    via: Option<String>,
    /// When the relay first answered `409` to the road, until it is online
    /// (T-1154): `reconnect.409_since_ms` in the file.
    conflict_since_ms: Option<i64>,
}

/// The roads of this process's node.
struct Kept {
    label: String,
    roads: BTreeMap<&'static str, Road>,
    /// Moves at each change, so that the writer sees one.
    changes: u64,
    /// The node stopped: the writer removes the file and ends.
    done: bool,
    /// The binary after an upgrade has the file. On Windows this process waits
    /// for that one, and would write its own old roads over the new ones.
    away: bool,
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
    let fresh = Kept { label: label.to_string(), roads: BTreeMap::new(), changes: 0, done: false, away: false };
    if KEPT.set(Mutex::new(fresh)).is_err() {
        // Again after a binary that did not start: the file is this one's.
        if let Some(mut kept) = kept() {
            kept.away = false;
        }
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
        if kept.away {
            continue;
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
        let (state, since_ms) = (road.state.word(), road.since_ms);
        let reconnect = road.conflict_since_ms.map(|ms| json!({ "409_since_ms": ms }));
        json!({ "road": name, "state": state, "since_ms": since_ms, "why": road.why, "last_failure": road.last_failure, "via": road.via, "reconnect": reconnect })
    });
    json!({ "label": kept.label, "at_ms": at_ms, "pid": std::process::id(), "roads": roads.collect::<Vec<_>>() })
}

/// The road `road` is now in `state`, for `why`. A retry can change the reason
/// without moving the start of the outage.
pub(crate) fn tell(road: &'static str, state: State, why: Option<&str>) {
    tell_via(road, state, why, None);
}

/// [`tell`] with the road's path: a new path in the same state is a change
/// too (the iroh road's home relay moved), which keeps its `since_ms`.
fn tell_via(road: &'static str, state: State, why: Option<&str>, via: Option<String>) {
    let Some(mut guard) = kept() else { return };
    let kept = &mut *guard;
    let old = kept.roads.get(road);
    let next = after(old, state, why, via, crate::pairs::now_ms());
    if old == Some(&next) {
        return;
    }
    kept.roads.insert(road, next);
    kept.changes += 1;
}

/// The road `old` once it is told of `state` at `now_ms`: the same state
/// keeps its start and takes the newer reason, and the last failure stays
/// across a recovery.
fn after(old: Option<&Road>, state: State, why: Option<&str>, via: Option<String>, now_ms: i64) -> Road {
    let same = old.filter(|road| road.state == state);
    let why = why
        .map(|line| pod_core::text::one_line(line).chars().take(WHY_MOST).collect::<String>())
        .or_else(|| same.and_then(|road| road.why.clone()));
    // The words of a dial that is under way are no failure.
    let last_failure = why
        .clone()
        .filter(|line| !line.starts_with(DIALLING) && line != NO_HOME)
        .or_else(|| old.and_then(|road| road.last_failure.clone()));
    let since_ms = same.map_or(now_ms, |road| road.since_ms);
    Road { state, why, via, last_failure, since_ms, conflict_since_ms: same.and_then(|road| road.conflict_since_ms) }
}

/// An upgrade takes the node to the next binary, and its file with it.
pub(crate) fn hand_over() {
    if let Some(mut kept) = kept() {
        kept.away = true;
    }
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
/// A line of `pod-relay`'s node carries the system's words of a dial with
/// Rust's "(os error N)": said, and kept for `podssh status`, without it
/// (T-1126).
pub(crate) fn pair_say(label: &str, say: crate::node_expiry::Say) -> crate::node_expiry::Say {
    pair_say_to(label, say.clone(), say)
}

/// [`pair_say`] with the node's own line of a held name, once a minute
/// (T-1154), to `aged`: beside other roads `say` passes a loss once (T-1377).
pub(crate) fn pair_say_to(
    label: &str,
    say: crate::node_expiry::Say,
    aged: crate::node_expiry::Say,
) -> crate::node_expiry::Say {
    keep(label);
    tell(PAIR, State::Connecting, None);
    let conflict = Mutex::new(crate::node_conflict::Conflict::default());
    Arc::new(move |line: String| {
        let line = podssh_ws::text::plain(&line);
        match state_of_pair_line(&line) {
            State::Online => tell(PAIR, State::Online, None),
            other => tell(PAIR, other, Some(&line)),
        }
        // The age of the relay's hold, in the file and once a minute in a line (T-1154).
        let noted = {
            let mut c = conflict.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let noted = c.note(&line, std::time::Instant::now(), crate::pairs::now_ms());
            // The end of a node's `409` window in a terminal (T-1193).
            crate::node_window::note(c.first(), line.starts_with("online"));
            noted
        };
        set_conflict(PAIR, noted.0);
        // The end of a host with no reverse road is said once, by `finish`.
        if crate::relay_reverse_host::is_crate_line(&line) {
            return;
        }
        say(line);
        if let Some(own) = noted.1 {
            aged(own)
        }
    })
}

/// The road's `409_since_ms`, none once it is online; a change counts for
/// the writer.
fn set_conflict(road: &'static str, since_ms: Option<i64>) {
    let Some(mut guard) = kept() else { return };
    let kept = &mut *guard;
    if let Some(now) = kept.roads.get_mut(road).filter(|now| now.conflict_since_ms != since_ms) {
        now.conflict_since_ms = since_ms;
        kept.changes += 1;
    }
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
pub(crate) fn derp_events(say: derp::Say, start: crate::node_health::start::Start) -> Arc<dyn pod_core::Events> {
    tell(DERP, State::Connecting, None);
    Arc::new(move |event: pod_core::Event| {
        if let Some(state) = state_of_derp(event.kind) {
            let why = (state != State::Online).then_some(event.text.as_str());
            tell(DERP, state, why);
            start.change(DERP, state == State::Online, &event.text);
            return;
        }
        if event.kind == far::RETRY {
            return;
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

/// The lines of a tunnel of Cloudflare's (`quick::keep`), `say` beside
/// them: the road is online while one of its two connections (T-402) is
/// registered, and connecting while none is.
pub(crate) fn tunnel_say(
    say: podssh_relay::quick::keep::Say,
    start: Option<crate::node_health::start::Start>,
) -> podssh_relay::quick::keep::Say {
    tell(TUNNEL, State::Connecting, None);
    let up = Mutex::new([false; 2]);
    Arc::new(move |line: String| {
        if let Some((connection, now)) = tunnel_line(&line) {
            let mut up = up.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            up[connection] = now;
            match up.iter().any(|up| *up) {
                true => tell(TUNNEL, State::Online, None),
                false => tell(TUNNEL, State::Connecting, Some(&line)),
            }
            if let Some(start) = &start {
                start.change(TUNNEL, up.iter().any(|up| *up), &line);
                return;
            }
        }
        say(line)
    })
}

/// The connection that a line of the tunnel names, 0 or 1, and whether it
/// is registered now; none for a line that changes neither (a road that gave
/// way to the winner of a race). A line of the
/// first connection names none; another's starts `connection N: `, and N
/// moves to its pair's index (0 and 2, 1 and 3) after a GOAWAY.
fn tunnel_line(line: &str) -> Option<(usize, bool)> {
    // A line of the first connection that starts with the same word is its own.
    let named = line.strip_prefix("connection ").and_then(|rest| rest.split_once(": "));
    let (index, words) = named.and_then(|(index, words)| Some((index.parse::<u8>().ok()?, words))).unwrap_or((0, line));
    let connection = usize::from(index % 2);
    if words.starts_with("registered at ") {
        return Some((connection, true));
    }
    let again = words.ends_with(" s") && (words.contains("connecting again in ") || words.contains("trying again in "));
    // A draining link carries existing visitors but accepts no new ones.
    let draining = words.contains(": a new connection now; its visitors stay up to ");
    let down =
        again || draining || words.starts_with("unregistered") || words.ends_with("the node keeps one connection");
    down.then_some((connection, false))
}

/// One look of the iroh endpoint at a home relay: its host, whether the
/// endpoint holds a connection to it, and the cause of its last failed dial.
#[cfg_attr(not(feature = "iroh"), allow(dead_code))]
#[derive(Clone, Debug)]
pub(crate) struct Look {
    pub host: String,
    pub connected: bool,
    pub error: Option<String>,
}

/// The iroh road's health from one look at its home relays; `udp`: the
/// endpoint keeps UDP sockets for direct paths (its probe at the start).
#[cfg_attr(not(feature = "iroh"), allow(dead_code))]
pub(crate) fn iroh_look(looks: &[Look], udp: bool) {
    let (state, mut why, via) = iroh_state(looks, udp);
    // A dial alone is no failure, unless it follows a live connection.
    if state == State::Connecting
        && kept().is_some_and(|k| k.roads.get(IROH).is_some_and(|r| r.state == State::Online))
        && !looks.iter().any(|l| l.error.is_some())
    {
        why = Some("the iroh relay connection ended".into());
    }
    tell_via(IROH, state, why.as_deref(), via);
}

/// The state, the why and the path that a look at the home relays says:
/// online while one relay holds a connection, which is the path; else
/// connecting, with the first relay's failed dial as the why.
#[cfg_attr(not(feature = "iroh"), allow(dead_code))]
fn iroh_state(looks: &[Look], udp: bool) -> (State, Option<String>, Option<String>) {
    if let Some(home) = looks.iter().find(|look| look.connected) {
        let direct = match udp {
            true => "direct paths may take UDP",
            false => "the relay carries each byte",
        };
        return (State::Online, None, Some(format!("the iroh relay {}; {direct}", home.host)));
    }
    let why = match looks.iter().find(|look| look.error.is_some()).or(looks.first()) {
        Some(Look { host, error: Some(error), .. }) => format!("no connection to the iroh relay {host}: {error}"),
        Some(look) => format!("{DIALLING} {}", look.host),
        None => NO_HOME.to_string(),
    };
    (State::Connecting, Some(why), None)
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
