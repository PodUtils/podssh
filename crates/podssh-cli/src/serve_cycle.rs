//! A reload that cycles the roads of `podssh serve NAME` whose settings
//! changed (T-1076): at each SIGHUP, after its keys, serve reads again what
//! a road was started with and can change while it runs: the pair (stored
//! under NAME, or the file of `--pair-file`, which names the relay host) and
//! the token of `--tunnel-token-file`. A road whose setting changed loses
//! its link, as a network loss would, and connects again at once with the
//! new setting; a road whose setting did not change keeps its link, so that
//! no session on it is touched. The sessions of the resumable layer are the
//! keeper's, never a link's, so a client resumes its session on the road's
//! new link or on another road. The pair's run ends by being dropped, not by
//! a stop: a stop would send each session's `close`, which ends it for good
//! (`serve_cycle_runs`). The door (`--allow`, the net's document) is read at
//! each login on each road, so a change of it cycles no road; the reload
//! says what it holds. One line for each road cycled, or one that says none
//! was; a road that ended is said, and no reload brings it back.

// A reload is SIGHUP's, which Windows has not: there the roads keep the
// setting of their start, and the reading of a new one is never called.
#![cfg_attr(not(unix), allow(dead_code))]

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

use podssh_relay::identity::file::{self as key_file, Place};
use podssh_relay::pair::Pair;
use podssh_relay::quick::{api, token};
use sha2::Digest;
use tokio::sync::watch;

use crate::node_rotate::Held;
pub(crate) use crate::serve_cycle_runs::pair_runs;

/// A road of serve NAME, as a reload finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Road {
    /// It does not run in this process.
    Off,
    /// It runs on the setting of this mark.
    Runs(String),
    /// It ended for good (an expiry, a refusal): no reload brings it back.
    Ended,
}

/// What the roads of this process's serve NAME were started with.
struct Kept {
    label: String,
    pair_file: Option<String>,
    token_file: Option<String>,
    allow: Option<PathBuf>,
    /// Where the node's key is, whose net is the door without `--allow`.
    place: Option<Place>,
    /// The pair's road, the next pair that a reload read for it, and the
    /// pair that its renewal and rotation hold (`node_rotate`), which an
    /// expiry's repair moves too.
    pair: Road,
    next_pair: Option<Pair>,
    held: Option<Held>,
    /// The named tunnel's road, the same.
    tunnel: Road,
    next_tunnel: Option<api::Tunnel>,
}

/// The kept settings, and a sender of cycles for each road.
struct Roads {
    kept: Mutex<Kept>,
    pair: watch::Sender<u64>,
    tunnel: watch::Sender<u64>,
}

static ROADS: OnceLock<Roads> = OnceLock::new();

fn kept(roads: &Roads) -> MutexGuard<'_, Kept> {
    // A thread that panicked with the lock leaves the settings as they were.
    roads.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// serve NAME's roads, once a process, before its node starts: the files
/// that a reload reads again, and where the node's key is. Nothing for
/// another node.
pub(crate) fn start(
    label: &str,
    pair_file: Option<&str>,
    token_file: Option<&str>,
    allow: Option<PathBuf>,
    place: Option<Place>,
) {
    let kept = Kept {
        label: label.to_string(),
        pair_file: pair_file.map(str::to_string),
        token_file: token_file.map(str::to_string),
        allow,
        place,
        pair: Road::Off,
        next_pair: None,
        held: None,
        tunnel: Road::Off,
        next_tunnel: None,
    };
    let roads = Roads { kept: Mutex::new(kept), pair: watch::channel(0).0, tunnel: watch::channel(0).0 };
    let _ = ROADS.set(roads);
}

/// What tells one pair from another: its relay and its name. A pair that a
/// relay renewed, or whose tokens the node rotated, is the same pair; a new
/// pair has a new name.
pub(crate) fn pair_mark(pair: &Pair) -> String {
    format!("{} at {}:{}", pair.name, pair.relay.host, pair.relay.port)
}

/// What tells one named tunnel from another: its id and its account.
fn tunnel_id(tunnel: &api::Tunnel) -> String {
    format!("{} of the account {}", token::shown_id(&tunnel.id), tunnel.account_tag)
}

/// [`tunnel_id`] and a digest of the secret, so that a secret that the
/// account rotated cycles the road too: the connections register with the
/// secret of their start. The mark goes in no line.
pub(crate) fn tunnel_mark(tunnel: &api::Tunnel) -> String {
    let digest = sha2::Sha256::digest(&tunnel.secret[..]);
    let short: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("{} #{short}", tunnel_id(tunnel))
}

/// A receiver that never hears a cycle: a road of another node.
pub(crate) fn never() -> watch::Receiver<u64> {
    // The sender goes at once: [`cycled`] then waits for ever.
    watch::channel(0).1
}

/// The pair's road runs on `pair` now: the receiver of its next cycle.
pub(crate) fn pair_road(pair: &Pair) -> watch::Receiver<u64> {
    let Some(roads) = ROADS.get() else { return never() };
    kept(roads).pair = Road::Runs(pair_mark(pair));
    roads.pair.subscribe()
}

/// The cycles of the pair's road from now on, beside the road's own receiver.
pub(crate) fn pair_cycles() -> watch::Receiver<u64> {
    ROADS.get().map_or_else(never, |roads| roads.pair.subscribe())
}

/// The pair that the renewal and the rotation hold (`node_expiry::watch`).
pub(crate) fn hold(held: &Held) {
    if let Some(roads) = ROADS.get() {
        kept(roads).held = Some(held.clone());
    }
}

/// The renewal and the rotation of the pair follow the pair that the road
/// takes now (T-592, T-615): the pair before is renewed no more, and the
/// new one is renewed before its end.
pub(crate) fn follow(pair: &Pair) {
    let held = ROADS.get().and_then(|roads| kept(roads).held.clone());
    follow_in(held.as_ref(), pair);
}

/// [`follow`] for the pair that `held` holds.
fn follow_in(held: Option<&Held>, pair: &Pair) {
    if let Some(held) = held {
        held.move_to(pair);
    }
}

/// The named tunnel's road runs on `tunnel` now: the receiver of its next
/// cycle. A quick tunnel has nothing to read again: it never cycles.
pub(crate) fn tunnel_road(tunnel: &api::Tunnel) -> watch::Receiver<u64> {
    let Some(roads) = ROADS.get() else { return never() };
    let mut kept = kept(roads);
    // Only the token's tunnel names no host; a quick tunnel's name is new.
    if kept.token_file.is_none() || !tunnel.hostname.is_empty() {
        return never();
    }
    kept.tunnel = Road::Runs(tunnel_mark(tunnel));
    roads.tunnel.subscribe()
}

/// The road ended for good, as its guard drops: a later reload says so,
/// and cycles nothing on it.
pub(crate) struct Ends(bool);

impl Ends {
    /// The pair's road.
    pub(crate) fn pair() -> Ends {
        Ends(true)
    }
    /// The named tunnel's road.
    pub(crate) fn tunnel() -> Ends {
        Ends(false)
    }
}

impl Drop for Ends {
    fn drop(&mut self) {
        let Some(roads) = ROADS.get() else { return };
        let mut kept = kept(roads);
        end(if self.0 { &mut kept.pair } else { &mut kept.tunnel });
    }
}

/// A road that ran has ended; one that never ran stays off.
fn end(road: &mut Road) {
    if matches!(road, Road::Runs(_)) {
        *road = Road::Ended;
    }
}

/// The pair that the last cycle read, for the pair's road to take.
pub(crate) fn next_pair() -> Option<Pair> {
    kept(ROADS.get()?).next_pair.take()
}

/// The named tunnel that the last cycle read.
pub(crate) fn next_tunnel() -> Option<api::Tunnel> {
    kept(ROADS.get()?).next_tunnel.take()
}

/// Until the road's next cycle; for ever where none can come.
pub(crate) async fn cycled(cycle: &mut watch::Receiver<u64>) {
    if cycle.changed().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// How a road's setting reads again.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// No such road runs, or its setting is the same: it keeps its link.
    Same,
    /// The setting changed: the road cycles.
    Changed,
    /// It could not be read again: the road keeps its link, for this reason.
    Kept(String),
}

/// The verdict of a road that runs on `before` (none: no such road), whose
/// setting reads `now` (none: it is gone).
pub(crate) fn verdict(before: Option<&str>, now: &Result<Option<String>, String>) -> Verdict {
    match (before, now) {
        (None, _) => Verdict::Same,
        (Some(_), Err(why)) => Verdict::Kept(why.clone()),
        (Some(_), Ok(None)) => Verdict::Kept("it is gone".to_string()),
        (Some(before), Ok(Some(now))) if before == now => Verdict::Same,
        (Some(_), Ok(Some(_))) => Verdict::Changed,
    }
}

/// The pair as it reads now: `--pair-file`'s, else the one stored under the
/// label; an expired one is a reason.
fn pair_now(kept: &Kept) -> Result<Pair, String> {
    let pair = match &kept.pair_file {
        Some(file) => crate::pairs::from_file(file).and_then(|pair| crate::pairs::usable(pair, &kept.label)),
        None => crate::pairs::stored(&kept.label),
    };
    pair.map_err(|refusal| refusal.message)
}

/// The line of a road that ended: a reload cycles nothing on it.
fn ended(road: &str, label: &str) -> String {
    format!("the {road} road has ended, so no reload cycles it: a new start of serve {label} brings it back")
}

/// The mark of the pair that the road holds now: the renewal's, which an
/// expiry's repair moves too, else the one of the road's start.
fn before_of(kept: &Kept, mark: String) -> String {
    kept.held.as_ref().map_or(mark, |held| pair_mark(&held.pair()))
}

/// The pair's road: its line, if any, after the pair was read again.
fn pair_line(roads: &Roads, kept: &mut Kept) -> Option<String> {
    let mark = match kept.pair.clone() {
        Road::Off => return None,
        Road::Ended => return Some(ended("pair's", &kept.label)),
        Road::Runs(mark) => mark,
    };
    let before = before_of(kept, mark);
    let read = pair_now(kept);
    let now = read.as_ref().map(|pair| Some(pair_mark(pair))).map_err(Clone::clone);
    match (verdict(Some(&before), &now), read) {
        (Verdict::Changed, Ok(pair)) => {
            // The relay and the end; the pair's name goes in no line.
            let shown = format!("the one at {} until {}", pair.relay.host, crate::pairs::utc(pair.expires_ms));
            kept.next_pair = Some(pair);
            roads.pair.send_modify(|n| *n = n.wrapping_add(1));
            Some(format!(
                "the pair's road cycled: its pair is now {shown}; the resumable layer keeps its sessions for their \
                 clients to resume"
            ))
        }
        (Verdict::Kept(why), _) => {
            kept.next_pair = None;
            Some(format!("the pair's road keeps its link: the pair: {why}"))
        }
        // The same again: a pair read before and not yet taken stays out.
        _ => {
            kept.next_pair = None;
            None
        }
    }
}

/// The named tunnel's road: its line, if any, after the token was read again.
fn tunnel_line(roads: &Roads, kept: &mut Kept) -> Option<String> {
    let before = match kept.tunnel.clone() {
        Road::Off => return None,
        Road::Ended => return Some(ended("tunnel's", &kept.label)),
        Road::Runs(mark) => mark,
    };
    let file = kept.token_file.clone()?;
    let read = crate::funnel::read_token(&file).map_err(|refusal| refusal.message);
    let now = read.as_ref().map(|tunnel| Some(tunnel_mark(tunnel))).map_err(Clone::clone);
    match (verdict(Some(&before), &now), read) {
        (Verdict::Changed, Ok(tunnel)) => {
            let shown = token::shown_id(&tunnel.id);
            // The same tunnel with a new secret, or another tunnel; no secret is said.
            let what = match before.starts_with(&format!("{} #", tunnel_id(&tunnel))) {
                true => format!("the token holds a new secret of the tunnel {shown}"),
                false => format!("the token names the tunnel {shown} now"),
            };
            kept.next_tunnel = Some(tunnel);
            roads.tunnel.send_modify(|n| *n = n.wrapping_add(1));
            Some(format!("the tunnel's road cycled: {what}"))
        }
        (Verdict::Kept(why), _) => {
            kept.next_tunnel = None;
            Some(format!("the tunnel's road keeps its link: {why}"))
        }
        _ => {
            kept.next_tunnel = None;
            None
        }
    }
}

/// Who may come in now, as the start's door said it: `--allow`'s keys; else
/// the net that names the node's key; else, on the pair's road, the pair's
/// connect token; else nobody, which the start refused.
fn door(kept: &Kept) -> String {
    if let Some(allow) = kept.allow.as_deref() {
        return crate::channel::who_may(Some(allow));
    }
    let me = kept.place.as_ref().and_then(|place| key_file::existing(place).ok().flatten());
    let net = me.and_then(|identity| crate::net::admit::line(&identity.public()));
    match (net.or_else(crate::net::remote::door_closed), &kept.pair) {
        (Some(line), _) => format!("with no --allow, the net is the door: {line}"),
        (None, Road::Runs(_)) => crate::channel::who_may(None),
        (None, _) => "with no --allow and no net that names the node's key, no operator may come in".to_string(),
    }
}

/// Read each road's setting again, cycle each road whose setting changed,
/// and write one line for each, or one that none was. SIGHUP's, after the
/// keys; nothing for a node of another kind.
pub(crate) fn reload(err: &mut dyn Write) {
    let Some(roads) = ROADS.get() else { return };
    let mut kept = kept(roads);
    let mut lines: Vec<String> = Vec::new();
    lines.extend(pair_line(roads, &mut kept));
    lines.extend(tunnel_line(roads, &mut kept));
    if lines.iter().all(|line| !line.contains(" cycled: ")) {
        lines.push("no road's settings changed; each road that runs keeps its link".to_string());
    }
    // The door is read at each login on each road: no road cycles for it.
    lines.push(format!("the door is read at each login, so no road cycles for it: {}", door(&kept)));
    for line in lines {
        let _ = writeln!(err, "podssh serve: SIGHUP: {line}");
    }
}

#[cfg(test)]
#[path = "serve_cycle_tests.rs"]
mod tests;
