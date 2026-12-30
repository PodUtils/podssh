//! The sessions that a binary before v1.1.0-beta.5 hands over (T-1319). Its
//! state has the operator's key, and not what let the session in, nor what it
//! asked. So the door is asked now, with the last good lists:
//!
//! * it lets the key in: the session stays, and asks again at each change, as
//!   each other one;
//! * the net's owner removed the key: the session ends;
//! * no list names the key: a grant or a bearer let it in, or somebody took it
//!   off a list meanwhile, and that binary ended no session then. It stays
//!   only when no list changed since the process started, and then until the
//!   first change. Else it ends.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
#[cfg(unix)]
use std::time::Duration;
use std::time::SystemTime;

use podssh_relay::e2e::ends::Node;
use podssh_relay::e2e::hold::{ChannelState, Stay};
use podssh_relay::e2e::Ask;
use podssh_relay::identity::PublicKey;
use podssh_relay::reverse::routes::Route;
use podssh_relay::session::SessionId;
use zeroize::Zeroizing;

/// What the operator hears of a session that ended here: no reason, as in
/// `pod-e2e`'s words of a session that the door refuses at a take.
pub(crate) const SHUT: &str = "the node lets its key in no more";

/// The targets of this process's node, by which a session's connection says
/// what it asked. A road gives them before it takes the sessions.
static TARGETS: Mutex<Vec<Route>> = Mutex::new(Vec::new());

pub(crate) fn serves(targets: &[Route]) {
    *TARGETS.lock().unwrap_or_else(PoisonError::into_inner) = targets.to_vec();
}

/// The sessions of one take that ended here: the key of each, and why.
#[derive(Default)]
pub(crate) struct Ended(Mutex<Vec<(PublicKey, String)>>);

impl Ended {
    fn put(&self, key: PublicKey, why: String) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push((key, why));
    }

    /// The node's one line of them.
    pub(crate) fn line(&self) -> Option<String> {
        let ended = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let each: Vec<String> = ended.iter().map(|(key, why)| format!("{key}: {why}")).collect();
        let sessions = if ended.len() == 1 { "session" } else { "sessions" };
        (!ended.is_empty()).then(|| {
            format!("ended {} {sessions} of the binary before this one at the door: {}", ended.len(), each.join("; "))
        })
    }
}

/// The state `channel` as `node` goes on with it, whose target is at `to`.
/// `Err` ends the session, noted in `ended`. A state that says by what its
/// session stays is left as it is.
pub(crate) fn judged(
    channel: Zeroizing<Vec<u8>>,
    to: Option<SocketAddr>,
    node: &Node,
    id: SessionId,
    ended: &Ended,
) -> Result<Zeroizing<Vec<u8>>, String> {
    // What does not read is refused by the resume, in its words.
    let Ok(mut state) = ChannelState::decode(&channel) else { return Ok(channel) };
    if state.stay != Stay::UntilChange {
        return Ok(channel);
    }
    let peer = PublicKey(state.peer);
    if let Some(ask) = asks(to).into_iter().find(|ask| (super::moved(node, id).admit)(&peer, ask).is_ok()) {
        state.stay = Stay::Admitted { ask };
        return Ok(state.encode());
    }
    let removed = super::net_was().and_then(|held| {
        let doc = &held.signed.doc;
        doc.removed_key(&peer).map(|serial| format!("the owner of the net {} removed it in serial {serial}", doc.name))
    });
    if removed.is_none() && unchanged(super::lists::files().as_deref(), started()) {
        return Ok(channel);
    }
    let unknown = "no list of the door lets it in now, and that binary did not say whether a grant did";
    ended.put(peer, removed.unwrap_or_else(|| unknown.to_string()));
    Err(SHUT.to_string())
}

/// What a session whose target is at `to` can have asked.
fn asks(to: Option<SocketAddr>) -> Vec<Ask> {
    let mut targets = TARGETS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(shared) = crate::share::serve::shared() {
        targets.extend(shared());
    }
    let unix: Vec<String> = crate::node_unix::routes().iter().map(|route| route.name.clone()).collect();
    asks_of(&targets, &unix, crate::node_exit::asked(), to)
}

/// [`asks`] of a node with these `targets`, these routes to a Unix socket, and
/// an `exit`, the likely ones first: each target at that address, then the
/// exit's, unless a target names the address itself; else each target. A Unix
/// socket has no address.
fn asks_of(targets: &[Route], unix: &[String], exit: bool, to: Option<SocketAddr>) -> Vec<Ask> {
    let ask = |target: &Route| target.name.clone().map_or(Ask::Target, Ask::Route);
    let mut asks = Vec::new();
    let mut named = false;
    if let Some(to) = to {
        let ip = to.ip().to_canonical();
        for target in targets.iter().filter(|target| target.port == to.port()) {
            match target.host.parse::<std::net::IpAddr>() {
                Ok(host) if host.to_canonical() != ip => {}
                host => {
                    named |= host.is_ok();
                    asks.push(ask(target));
                }
            }
        }
        if exit && !named {
            asks.push(Ask::Exit { host: ip.to_string(), port: to.port() });
        }
    } else {
        asks.extend(unix.iter().cloned().map(Ask::Route));
    }
    if asks.is_empty() || to.is_none() {
        asks.extend(targets.iter().map(ask));
    }
    if asks.is_empty() {
        asks.push(Ask::Target);
    }
    asks
}

/// Whether each file of `files` is as it was when the process started, at
/// `started`; no when one of them does not read, or the start is not known.
fn unchanged(files: Option<&[std::path::PathBuf]>, started: Option<SystemTime>) -> bool {
    let (Some(files), Some(started)) = (files, started) else { return false };
    files.iter().all(|file| changed(file).is_some_and(|at| at < started))
}

/// When the file last changed, by the time that no copy and no person sets.
#[cfg(unix)]
fn changed(file: &Path) -> Option<SystemTime> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(file).ok()?;
    let secs = u64::try_from(meta.ctime()).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::new(secs, meta.ctime_nsec().try_into().ok()?))
}

#[cfg(not(unix))]
fn changed(_file: &Path) -> Option<SystemTime> {
    None
}

/// When this process started: the first binary of the node, as an upgrade in
/// place keeps the process. Two seconds early, as the kernel counts the boot
/// in whole seconds.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn started() -> Option<SystemTime> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    // The name before the last ')' can hold spaces; the start is field 22.
    let ticks: u64 = stat.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()?;
    let all = std::fs::read_to_string("/proc/stat").ok()?;
    let boot: u64 = all.lines().find_map(|line| line.strip_prefix("btime "))?.trim().parse().ok()?;
    // SAFETY: a read of one constant of the system.
    let each = u64::try_from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) }).ok().filter(|each| *each > 0)?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs((boot + ticks / each).checked_sub(2)?))
}

/// Not known elsewhere; on Windows the node is a new process.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn started() -> Option<SystemTime> {
    None
}

#[cfg(test)]
#[path = "older_tests.rs"]
mod tests;
