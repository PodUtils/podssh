//! The standing tunnels of a machine (GitHub #460): `-R` above all, `-L` and
//! `-D`. They are added, moved, removed and listed while it runs, and each is
//! back by itself after a break: a tunnel lives until it is removed, and only
//! its listener belongs to a connection. Each is a task of its own, so all of
//! them ask a new connection at once, in one flight.
//!
//! A tunnel is named by where it listens. The same place with another target
//! moves it: the streams that are open stay, and each new one goes to the new
//! target.
//!
//! `remote.rs` keeps a `-R`, `local.rs` a `-L` or `-D`, `carry.rs` one
//! stream, `held.rs` gets a port back that a dead session of ours still has.

pub(super) mod answer;
mod carry;
pub(super) mod held;
mod local;
mod remote;
pub(super) mod side;
mod tunnel;

use std::future::Future;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use podssh_ssh::local::{LocalForward, Target};
use podssh_ssh::warm::listeners::At;
use podssh_ssh::warm::upstream::{Kind, Listening, Refused, Sink};
use podssh_ssh::{Log, RemoteForward, RemoteListen, RemoteTarget};
use serde_json::Value;
use tokio::sync::watch;

use self::tunnel::{Live, Trouble, Tunnel, Word};
use super::pool::Pool;
use crate::mux::Spec;
use crate::ssh::forward::parse_remote;
use crate::ssh::local_spec::{self, Listen, LocalSpec};

/// How long `remove` waits for the machine to say that a port is free.
const FREE_LIMIT: Duration = Duration::from_secs(15);
/// How long `add` waits for the first result: a port can still be held for a
/// moment after a break.
const RESULT_LIMIT: Duration = Duration::from_secs(8);

/// How the listeners of `-L` and `-D` are bound: as the run's own.
#[derive(Clone, Copy, Default)]
pub(in crate::mux) struct Bind {
    pub gateway_ports: bool,
    pub unlink: bool,
}

/// Where a tunnel listens, which names it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    Far(At),
    Near(Listen),
}

/// Where its connections go.
#[derive(Clone)]
enum Aim {
    /// From this host.
    Here(RemoteTarget),
    /// From the machine.
    There(Target),
    /// To a client of the mux, whose own `-R` it is.
    Give(Sink),
}

impl PartialEq for Aim {
    fn eq(&self, other: &Aim) -> bool {
        match (self, other) {
            (Aim::Here(a), Aim::Here(b)) => a == b,
            (Aim::There(a), Aim::There(b)) => a == b,
            _ => false,
        }
    }
}

/// What each tunnel of a machine shares.
struct Hub {
    pool: Arc<Pool>,
    log: Arc<Log>,
    bind: Bind,
    marks: held::Marks,
    list: Mutex<List>,
}

/// The tunnels of a machine.
#[derive(Default)]
struct List {
    tunnels: Vec<Arc<Tunnel>>,
    /// The mux ends: one that comes now ends at once.
    closed: bool,
}

impl List {
    /// Which tunnel or client of this mux has `at`, up or not.
    fn holder(&self, at: &At) -> Option<String> {
        let held = self.tunnels.iter().find(|t| t.at().is_some_and(|place| place.meets(at)))?;
        Some(held.owner())
    }
}

impl Hub {
    fn list(&self) -> MutexGuard<'_, List> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The client of this mux that has `at`. A standing tunnel waits behind
    /// it, also in a break, when nobody listens there.
    fn lent(&self, at: &At) -> Option<String> {
        let list = self.list();
        let held = list.tunnels.iter().find(|t| t.is_lent() && t.at().is_some_and(|place| place.meets(at)))?;
        Some(held.owner())
    }
}

/// A tunnel as it is asked for.
struct Asked {
    kind: char,
    spec: String,
    place: Place,
    aim: Aim,
}

impl Asked {
    fn read(spec: &Spec) -> Result<Asked, String> {
        Ok(match spec {
            Spec::Remote(text) => Asked::remote(text.clone(), parse_remote(text)?),
            Spec::Local(text) => Asked::local('L', text.clone(), &local_spec::local(text)?),
            Spec::Dynamic(text) => Asked::local('D', text.clone(), &local_spec::dynamic(text)?),
        })
    }

    fn remote(spec: String, forward: RemoteForward) -> Asked {
        let at = match forward.listen {
            // `localhost` is two addresses for an sshd, which says yes where
            // it got one of them: another program can then have the other.
            RemoteListen::Port { bind: None, port } => At::Port("127.0.0.1".into(), u32::from(port)),
            RemoteListen::Port { bind, port } => {
                At::Port(podssh_ssh::remote_spec::sent(bind.as_deref()).to_string(), u32::from(port))
            }
            RemoteListen::Path(path) => At::Path(path),
        };
        Asked { kind: 'R', spec, place: Place::Far(at), aim: Aim::Here(forward.target) }
    }

    fn local(kind: char, text: String, spec: &LocalSpec) -> Asked {
        Asked { kind, spec: text, place: Place::Near(spec.listen.clone()), aim: Aim::There(spec.target.clone()) }
    }
}

pub(in crate::mux) struct Tunnels {
    hub: Arc<Hub>,
}

impl Drop for Tunnels {
    fn drop(&mut self) {
        self.close();
    }
}

impl Tunnels {
    pub(super) fn new(pool: &Arc<Pool>, bind: Bind, log: &Arc<Log>) -> Arc<Tunnels> {
        let hub =
            Hub { pool: pool.clone(), log: log.clone(), bind, marks: held::Marks::default(), list: Mutex::default() };
        Arc::new(Tunnels { hub: Arc::new(hub) })
    }

    pub(super) fn marks(&self) -> &held::Marks {
        &self.hub.marks
    }

    /// Start the standing tunnel `asked`, or move the one that listens there.
    /// One that is lent to a client stays the client's. `bound` are its
    /// listeners, where the caller made them.
    fn keep(&self, asked: Asked, bound: Option<LocalForward>) -> Arc<Tunnel> {
        let mut list = self.hub.list();
        let same = |t: &&Arc<Tunnel>| t.kind == asked.kind && t.place == asked.place && !t.is_lent();
        if let Some(old) = list.tunnels.iter().find(same) {
            let Asked { spec, aim, .. } = asked;
            old.live.send_if_modified(|live| {
                let moved = live.aim != aim || live.spec != spec;
                (live.aim, live.spec) = (aim, spec);
                moved
            });
            return old.clone();
        }
        self.begin(&mut list, asked, bound)
    }

    /// Start `asked` as a new entry of `list`.
    fn begin(&self, list: &mut List, asked: Asked, bound: Option<LocalForward>) -> Arc<Tunnel> {
        let Asked { kind, spec, place, aim } = asked;
        let port = if let Place::Far(At::Port(_, port)) = &place { *port } else { 0 };
        let live = Live { spec, aim, word: Word::Waiting, since: SystemTime::now(), trouble: None, port };
        let tunnel = Arc::new(Tunnel {
            kind,
            place,
            live: watch::channel(live).0,
            open: AtomicU64::new(0),
            total: AtomicU64::new(0),
            stop: watch::channel(list.closed).0,
            task: Mutex::default(),
        });
        let (hub, own) = (self.hub.clone(), tunnel.clone());
        let task = tokio::spawn(async move {
            let free = match own.place.clone() {
                Place::Far(at) => remote::keep(hub, own.clone(), at).await,
                Place::Near(_) => local::keep(hub, own.clone(), bound).await,
            };
            // Who waits for its first answer gets none any more.
            own.stop.send_replace(true);
            free
        });
        *tunnel.task.lock().unwrap_or_else(PoisonError::into_inner) = Some(task);
        list.tunnels.push(tunnel.clone());
        tunnel
    }

    /// Serve the forwards of a start: those of `-L` and `-D` are bound.
    pub(super) fn serve(&self, bound: Vec<(LocalSpec, LocalForward)>, remote: Vec<RemoteForward>) {
        for (spec, forward) in bound {
            let kind = if spec.target == Target::Socks { 'D' } else { 'L' };
            let text = spec.shown.trim_start_matches(['-', 'L', 'D', ' ']).to_string();
            self.keep(Asked::local(kind, text, &spec), Some(forward));
        }
        for forward in remote {
            let text = forward.to_string();
            self.keep(Asked::remote(text.trim_start_matches("-R ").to_string(), forward), None);
        }
    }

    /// Add `spec`: its row once it is up or refused, or as it is after some
    /// seconds. It is kept and asked for again in each case. The same one
    /// again is no error.
    pub(in crate::mux) async fn add(&self, spec: &Spec) -> Result<Value, String> {
        let tunnel = self.keep(Asked::read(spec)?, None);
        let mut live = tunnel.live.subscribe();
        // A port that is held can be free in a moment, a policy cannot.
        let first = live.wait_for(|live| {
            live.word == Word::Up
                || live.trouble.as_ref().is_some_and(|t| t.held_by == Some("foreign") || t.kind == Kind::Refused)
        });
        let _ = tokio::time::timeout(RESULT_LIMIT, first).await;
        Ok(tunnel.row(self.hub.pool.host()))
    }

    /// Bind the listener of the `-L` or `-D` `spec` now, then keep it; the
    /// line of the failure, where nothing is kept.
    pub(super) async fn open(&self, spec: &Spec) -> Result<(), String> {
        let asked = Asked::read(spec)?;
        let same = |t: &Arc<Tunnel>| t.kind == asked.kind && t.place == asked.place;
        let known = self.hub.list().tunnels.iter().any(same);
        let bound = match known {
            true => None,
            false => Some(local::bind(&asked.place, &asked.aim, self.hub.bind, &self.hub.log).await?),
        };
        self.keep(asked, bound);
        Ok(())
    }

    /// Remove `spec`, and answer once its port is free: true where it is
    /// sure of that. Its open streams go on.
    pub(in crate::mux) async fn remove(&self, spec: &Spec) -> Result<bool, String> {
        let asked = Asked::read(spec)?;
        let found = {
            let list = &mut self.hub.list().tunnels;
            let at = list
                .iter()
                .position(|t| t.kind == asked.kind && t.place == asked.place && t.live.borrow().aim == asked.aim);
            at.map(|at| list.swap_remove(at))
        };
        let tunnel = found.ok_or_else(|| "no such forward".to_string())?;
        Ok(ended(&tunnel).await)
    }

    /// Keep exactly `wanted`: what is new starts, what has another target
    /// moves, and what is not in it goes: at once, and the future ends once
    /// each port of those is free.
    pub(in crate::mux) fn set(&self, wanted: &[Spec]) -> impl Future<Output = ()> + Send + use<> {
        self.hub.pool.link.stands(!wanted.is_empty());
        let wanted: Vec<Asked> = wanted.iter().filter_map(|spec| Asked::read(spec).ok()).collect();
        let gone: Vec<Arc<Tunnel>> = {
            let stays = |t: &Arc<Tunnel>| wanted.iter().any(|w| w.kind == t.kind && w.place == t.place);
            let list = &mut self.hub.list().tunnels;
            let (stay, gone) = std::mem::take(list).into_iter().partition(|t| stays(t) || t.is_lent());
            *list = stay;
            gone
        };
        for tunnel in &gone {
            tunnel.stop.send_replace(true);
        }
        for one in wanted {
            self.keep(one, None);
        }
        async move {
            futures_util::future::join_all(gone.iter().map(ended)).await;
        }
    }

    /// The `-R` of a client of this mux: it comes back after a break as each
    /// other tunnel does, for as long as the client holds it. The first
    /// answer of the machine is the client's.
    pub(super) async fn lend(self: Arc<Self>, at: At, sink: Sink) -> Result<Listening, Refused> {
        let tunnel = {
            // One lock for the look and the new entry, or two clients could
            // both find the place free.
            let mut list = self.hub.list();
            if let Some(name) = list.holder(&at) {
                return Err(Refused::new("port_held", Kind::Retry, format!("{at} is held by {name}")));
            }
            let asked = Asked { kind: 'R', spec: at.to_string(), place: Place::Far(at), aim: Aim::Give(sink) };
            self.begin(&mut list, asked, None)
        };
        let guard = Lent { tunnels: self, tunnel: tunnel.clone() };
        let (mut live, mut stop) = (tunnel.live.subscribe(), tunnel.stop.subscribe());
        let first = live.wait_for(|live| {
            live.word == Word::Up || live.trouble.as_ref().is_some_and(|t| t.code != "connection_lost")
        });
        let first = tokio::select! {
            biased;
            first = first => first.ok().map(|live| (live.word, live.port, live.trouble.clone())),
            () = remote::stopped(&mut stop) => None,
        };
        let Some((word, port, trouble)) = first else {
            return Err(Refused::new("not_running", Kind::Refused, "the mux is ending"));
        };
        match trouble {
            Some(t) if word != Word::Up => Err(Refused::new(t.code, t.kind, t.text)),
            _ => Ok(Listening { port, guard: Box::new(guard) }),
        }
    }

    pub(in crate::mux) fn rows(&self) -> Vec<Value> {
        self.hub.list().tunnels.iter().filter(|t| !t.is_lent()).map(|t| t.row(self.hub.pool.host())).collect()
    }

    /// End each listener; the streams end with their connection.
    pub(super) fn close(&self) {
        let all = {
            let mut list = self.hub.list();
            list.closed = true;
            std::mem::take(&mut list.tunnels)
        };
        for tunnel in all {
            tunnel.stop.send_replace(true);
        }
    }

    /// Give each port up, for another process that takes this machine over;
    /// done once they are free. The open streams go on, and so does the `-R`
    /// of a client, which only this process can serve. [`Self::set`] starts
    /// the tunnels again.
    pub(in crate::mux) async fn hold(&self) {
        let all: Vec<Arc<Tunnel>> = {
            let list = &mut self.hub.list().tunnels;
            let (lent, all) = std::mem::take(list).into_iter().partition(|t| t.is_lent());
            *list = lent;
            all
        };
        futures_util::future::join_all(all.iter().map(ended)).await;
    }
}

/// End `tunnel`; whether its port is free for sure. A task that takes too long
/// or that broke says nothing of the port.
async fn ended(tunnel: &Arc<Tunnel>) -> bool {
    tunnel.stop.send_replace(true);
    let task = tunnel.task.lock().unwrap_or_else(PoisonError::into_inner).take();
    match task {
        Some(task) => matches!(tokio::time::timeout(FREE_LIMIT, task).await, Ok(Ok(true))),
        None => false,
    }
}

/// The `-R` of a client, until it drops.
struct Lent {
    tunnels: Arc<Tunnels>,
    tunnel: Arc<Tunnel>,
}

impl Drop for Lent {
    fn drop(&mut self) {
        self.tunnels.hub.list().tunnels.retain(|t| !Arc::ptr_eq(t, &self.tunnel));
        self.tunnel.stop.send_replace(true);
    }
}

#[cfg(all(test, unix))]
#[path = "tunnels/tests.rs"]
mod tests;
