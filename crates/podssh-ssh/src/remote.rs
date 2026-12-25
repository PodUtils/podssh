//! The channels of `-R` (T-035, T-365): the server takes a connection on a
//! port, or on a socket path, that podssh asked it to listen on, and opens a
//! `forwarded-tcpip` or a `forwarded-streamlocal@openssh.com` channel;
//! podssh joins it to the forward's target (`remote_join`). A channel for a
//! port or a path that podssh did not ask for is refused, in the handler.
//! `~C` asks for one more, or stops one (T-291).

use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use russh::client::{Handle, Msg};
use russh::Channel;

use crate::handler::Client;
use crate::log::Log;
use crate::options::{Options, RemoteForward, RemoteListen};
use crate::run::HopError;
use crate::tally::State;

/// Where the server listens for a forward that it took: the port that it
/// chose when the forward asked for 0, or the path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listening {
    Port(u32),
    Path(String),
}

/// A forward that the server took, with where it listens.
#[derive(Debug, Clone)]
pub struct Bound {
    pub at: Listening,
    pub forward: RemoteForward,
}

/// The forwards that the server took, shared with the handler, which reads
/// it for each channel that the server opens.
pub type Table = Arc<Mutex<Vec<Bound>>>;

/// The destination's table, where a control master adds the forwards of
/// `-O forward -R` (T-039). It is kept in the record of the session
/// ([`crate::outcome`]): the process's, which runs one chain of connections,
/// or a session's own, as two connections of a warm mux to one destination
/// live side by side.
pub fn set_destination(table: Table) {
    crate::outcome::here().with(|r| *r.destination.lock().unwrap_or_else(|e| e.into_inner()) = Some(table));
}

pub fn destination() -> Option<Table> {
    crate::outcome::here().with(|r| r.destination.lock().unwrap_or_else(|e| e.into_inner()).clone())
}

/// The table of each connection that lives, by the connection's session
/// identifier (RFC 4253, section 7.2), which no two connections share.
static TABLES: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
type Kept = (Vec<u8>, Weak<Mutex<Vec<Bound>>>);

fn session_id(handle: &Handle<Client>) -> Option<&[u8]> {
    handle.agent_session_binding().map(|binding| binding.session_id().as_ref())
}

/// `table` is the one of the connection behind `handle`.
pub(crate) fn keep(handle: &Handle<Client>, table: &Table) {
    let Some(id) = session_id(handle) else { return };
    let mut tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
    tables.retain(|(_, table)| table.strong_count() > 0);
    tables.push((id.to_vec(), Arc::downgrade(table)));
}

/// The table of the connection behind `handle`, and never that of another
/// connection which the process made since: a forward that one asked for is
/// not found in the other's.
pub fn of(handle: &Handle<Client>) -> Option<Table> {
    let id = session_id(handle)?;
    let tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
    tables.iter().find(|(of, _)| of == id).and_then(|(_, table)| table.upgrade())
}

/// Ask the server for each forward of `opts`, after the login. A refused one
/// ends the run when `ExitOnForwardFailure` asks for it, as in OpenSSH, and
/// is a warning else. After a loss of `--persist`, a refused one is asked
/// again first, as `opts.forwards_again` says (T-042).
pub async fn request(handle: &Handle<Client>, table: &Table, opts: &Options, log: &Log) -> Result<(), HopError> {
    let mut refused: Vec<&RemoteForward> = Vec::new();
    // One that `~C -KR` stopped stays stopped on a new connection (T-291).
    for forward in opts.remote_forwards.iter().filter(|f| !crate::tally::is_closed(&name(f))) {
        if !ask(handle, table, forward, log).await {
            if opts.exit_on_forward_failure && opts.forwards_again.is_none() {
                mark(forward, State::Refused);
                return Err(HopError::Forward(failed("Error", table, forward)));
            }
            refused.push(forward);
        }
    }
    // One that is asked again waits for its answer; else the server's
    // answer is final (T-840).
    let pending = if opts.forwards_again.is_some() { State::Waiting } else { State::Refused };
    for forward in &refused {
        mark(forward, pending);
    }
    if let Some(again) = opts.forwards_again.filter(|_| !refused.is_empty()) {
        let started = Instant::now();
        let mut round = 0;
        while !refused.is_empty() && started.elapsed() < again.within && !handle.is_closed() {
            round += 1;
            let wait = (again.wait)(round).min(again.within.saturating_sub(started.elapsed()));
            let names: Vec<String> = refused.iter().map(|f| name(f)).collect();
            log.info(&format!(
                "the server refused {}, which it may still hold for the lost connection; asking again in {:.1} s",
                names.join(", "),
                wait.as_secs_f64()
            ));
            tokio::time::sleep(wait).await;
            let mut still = Vec::new();
            for forward in refused {
                if !ask(handle, table, forward, log).await {
                    still.push(forward);
                }
            }
            refused = still;
        }
    }
    if !refused.is_empty() && handle.is_closed() {
        return Err(HopError::Unreachable(lost_while_asked()));
    }
    for forward in refused {
        mark(forward, State::Refused);
        if opts.exit_on_forward_failure {
            return Err(HopError::Forward(failed("Error", table, forward)));
        }
        log.warning(&failed("Warning", table, forward));
    }
    Ok(())
}

/// A connection that ended while the forwards were asked for, with its
/// cause as a lost session names it: the server's words of a DISCONNECT,
/// else russh's error, which the handler kept (GitHub #85 read none).
fn lost_while_asked() -> String {
    let lost = "the connection was lost while the forwards were asked for";
    let said = crate::handler::take_last_disconnect().map(|s| format!("the server said: {s}"));
    match said.or_else(crate::handler::take_last_error) {
        Some(cause) => format!("{lost}: {cause}"),
        None => lost.to_string(),
    }
}

/// Where the server will listen for `forward` before it answers: a port or
/// a path named in advance; `None` for a port of 0, which the server names.
fn named(forward: &RemoteForward) -> Option<Listening> {
    match &forward.listen {
        RemoteListen::Port { port: 0, .. } => None,
        RemoteListen::Port { port, .. } => Some(Listening::Port(u32::from(*port))),
        RemoteListen::Path(path) => Some(Listening::Path(path.clone())),
    }
}

/// Ask the server to listen for `forward`: `tcpip-forward` for a port,
/// `streamlocal-forward@openssh.com` for a path; where it listens, or `None`
/// when it refused.
pub(crate) async fn open_on_server(handle: &Handle<Client>, forward: &RemoteForward) -> Option<Listening> {
    match &forward.listen {
        RemoteListen::Port { port, .. } => {
            let chosen = handle.tcpip_forward(forward.sent_address(), u32::from(*port)).await.ok()?;
            Some(Listening::Port(if *port == 0 { chosen } else { u32::from(*port) }))
        }
        RemoteListen::Path(path) => {
            handle.streamlocal_forward(path.clone()).await.ok()?;
            Some(Listening::Path(path.clone()))
        }
    }
}

/// Ask the server to stop listening at `at` for `forward`.
pub(crate) async fn close_on_server(
    handle: &Handle<Client>,
    forward: &RemoteForward,
    at: &Listening,
) -> Result<(), String> {
    let done = match at {
        Listening::Port(port) => handle.cancel_tcpip_forward(forward.sent_address(), *port).await,
        Listening::Path(path) => handle.cancel_streamlocal_forward(path.clone()).await,
    };
    done.map_err(|e| format!("the server kept the forward: {}", crate::run::describe(&e)))
}

/// Ask the server for one forward: whether it took it, which is then in
/// `table`.
pub(crate) async fn ask(handle: &Handle<Client>, table: &Table, forward: &RemoteForward, log: &Log) -> bool {
    // A reason that an earlier request left is not this one's.
    let _ = take_debugged(table);
    let Some(at) = take(handle, table, forward).await else {
        // The reply has no text; a server that has one sends it just before.
        if let Some(why) = take_debugged(table) {
            reasons().insert((key(table), name(forward)), why);
        }
        return false;
    };
    // The server names a port only when it chose one; it may choose another
    // on each connection of a run.
    if let (None, Listening::Port(chosen)) = (named(forward), &at) {
        log.info(&format!("Allocated port {chosen} for remote forward to {}", target_words(forward)));
    }
    // In the list of ~# from now on (T-041), open again if ~C had stopped
    // it, and up (T-840).
    let name = name(forward);
    crate::tally::opened(&name).set_state(&name, State::Up, None, None);
    true
}

/// Ask the server to listen for `forward`, and keep it in `table`: where it
/// listens, or `None` when it refused.
pub(crate) async fn take(handle: &Handle<Client>, table: &Table, forward: &RemoteForward) -> Option<Listening> {
    // A port or a path named in advance is in the table before the request,
    // as OpenSSH's client records it: the server may open a channel for it
    // as soon as it answers, before this task reads the answer.
    let early = named(forward);
    let entry = |at: &Listening| Bound { at: at.clone(), forward: forward.clone() };
    if let Some(at) = &early {
        table.lock().unwrap_or_else(|e| e.into_inner()).push(entry(at));
    }
    let given = open_on_server(handle, forward).await;
    let mut bound = table.lock().unwrap_or_else(|e| e.into_inner());
    match (&early, &given) {
        (Some(at), None) => {
            // This request's own entry, not an equal one that stands.
            if let Some(last) = bound.iter().rposition(|b| b.at == *at && b.forward == *forward) {
                bound.remove(last);
            }
        }
        (None, Some(at)) => bound.push(entry(at)),
        _ => {}
    }
    given
}

/// `forward` stands at `state` (T-840). The server's answer to a request of
/// a forward says no reason (RFC 4254, 4: REQUEST_FAILURE has no data).
pub(crate) fn mark(forward: &RemoteForward, state: State) {
    let name = name(forward);
    crate::tally::of(&name).set_state(&name, state, None, None);
}

/// The target of `forward` in OpenSSH's line of an allocated port.
fn target_words(forward: &RemoteForward) -> String {
    match &forward.target {
        crate::options::RemoteTarget::Tcp { host, port } => format!("{host}:{port}"),
        crate::options::RemoteTarget::Socket(path) => path.clone(),
        crate::options::RemoteTarget::Socks => "the SOCKS proxy of this client".into(),
    }
}

/// OpenSSH's line for a forward that the server refused, with the server's
/// reason where it sent one (T-1234).
pub(crate) fn failed(level: &str, table: &Table, forward: &RemoteForward) -> String {
    let line = format!("{level}: {}", refused(forward));
    match reasons().remove(&(key(table), name(forward))) {
        Some(why) => format!("{line}: {why}"),
        None => line,
    }
}

/// The server's reason for each forward that it refused, by its connection
/// and its name, until the line of the refusal is made.
#[allow(clippy::type_complexity)]
fn reasons() -> std::sync::MutexGuard<'static, std::collections::HashMap<(usize, String), String>> {
    static MAP: std::sync::OnceLock<Mutex<std::collections::HashMap<(usize, String), String>>> =
        std::sync::OnceLock::new();
    MAP.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The connection of `table`: the table is the connection's own, shared by
/// its handler and its requests, so its place names the connection while it
/// lives. Another session in the process, as `each` runs them, keeps its own
/// reasons (T-1234, T-1248).
fn key(table: &Table) -> usize {
    Arc::as_ptr(table) as usize
}

/// The last debug message that the server of `table`'s connection asked to
/// show, until a request takes it.
fn debugs() -> std::sync::MutexGuard<'static, std::collections::HashMap<usize, String>> {
    static MAP: std::sync::OnceLock<Mutex<std::collections::HashMap<usize, String>>> = std::sync::OnceLock::new();
    MAP.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The server's words of a debug message to show, for the connection of
/// `table`: where it refuses a request, this is its reason.
pub(crate) fn debugged(table: &Table, words: String) {
    debugs().insert(key(table), words);
}

fn take_debugged(table: &Table) -> Option<String> {
    debugs().remove(&key(table))
}

/// OpenSSH's words for a forward that the server refused, with no level, as
/// a control master answers them.
pub(crate) fn refused(forward: &RemoteForward) -> String {
    match &forward.listen {
        RemoteListen::Port { port, .. } => format!("remote port forwarding failed for listen port {port}"),
        RemoteListen::Path(path) => format!("remote port forwarding failed for listen path {path}"),
    }
}

/// Stop the forward that the server listens for at `[bind:]port` (`~C -KR`,
/// T-291), as OpenSSH finds it: by the port that the server listens on, and
/// by the address sent, when one is given. Its name once the server let it
/// go; `None` when no forward listens there.
pub(crate) async fn cancel(
    handle: &Handle<Client>,
    table: &Table,
    bind: Option<&str>,
    port: u32,
) -> Result<Option<String>, String> {
    let address = crate::remote_spec::sent(bind);
    let at = Listening::Port(port);
    cancel_where(handle, table, &at, |forward| bind.is_none() || forward.sent_address() == address).await
}

/// Stop the forward that the server listens for at `path` (`~C -KR PATH`).
pub(crate) async fn cancel_path(handle: &Handle<Client>, table: &Table, path: &str) -> Result<Option<String>, String> {
    cancel_where(handle, table, &Listening::Path(path.to_string()), |_| true).await
}

/// Stop the first forward at `at` that `matches`: its name once the server
/// let it go, and a channel for it is refused from then on.
async fn cancel_where(
    handle: &Handle<Client>,
    table: &Table,
    at: &Listening,
    matches: impl Fn(&RemoteForward) -> bool,
) -> Result<Option<String>, String> {
    let found = {
        let bound = table.lock().unwrap_or_else(|e| e.into_inner());
        bound.iter().find(|b| b.at == *at && matches(&b.forward)).map(|b| b.forward.clone())
    };
    let Some(forward) = found else { return Ok(None) };
    close_on_server(handle, &forward, at).await?;
    table.lock().unwrap_or_else(|e| e.into_inner()).retain(|b| !(b.at == *at && b.forward == forward));
    let name = name(&forward);
    crate::tally::closed(&name);
    Ok(Some(name))
}

/// The forward that a channel for `address:port` belongs to, if podssh asked
/// for one. The server names the port it listens on, and the address that
/// podssh sent; the port decides, and the address between two forwards on
/// one port.
pub fn find(table: &Table, address: &str, port: u32) -> Option<RemoteForward> {
    let bound = table.lock().unwrap_or_else(|e| e.into_inner());
    let on_port: Vec<&Bound> = bound.iter().filter(|b| b.at == Listening::Port(port)).collect();
    match on_port.as_slice() {
        [one] => Some(one.forward.clone()),
        many => many.iter().find(|b| b.forward.sent_address() == address).map(|b| b.forward.clone()),
    }
}

/// The forward that a channel for the socket `path` belongs to, if podssh
/// asked for one: the server names the path that it listens on.
pub fn find_path(table: &Table, path: &str) -> Option<RemoteForward> {
    let bound = table.lock().unwrap_or_else(|e| e.into_inner());
    bound.iter().find(|b| b.at == Listening::Path(path.to_string())).map(|b| b.forward.clone())
}

/// Join an accepted channel to its forward's target (`remote_join`).
pub async fn join(channel: Channel<Msg>, forward: RemoteForward, log: Arc<Log>) {
    crate::remote_join::join(channel, forward, log).await;
}

/// A remote forward as `-R` writes it, for the lines of its counts (T-041).
pub fn name(forward: &RemoteForward) -> String {
    forward.to_string()
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;
