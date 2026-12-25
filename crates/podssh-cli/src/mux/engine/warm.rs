//! A machine that is kept warm: its connection, which connects again by
//! itself, the sessions that wait open on it, and its tunnels. It has
//! no listener of its own, no name and no end: a mux (`mod.rs`) or the
//! process of a home puts these around it, and gives it the streams of the
//! clients.

use std::sync::{Arc, Mutex, PoisonError};

use podssh_ssh::Log;
use serde_json::{Map, Value};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;
use tokio::task::AbortHandle;

use super::link::ssh::{follow_routes, SshDialer};
use super::link::{BoxFuture, Link, Settings, Slots, State, Ticket};
use super::pool::{Pool, Warmer};
use super::replayed::Replayed;
use super::tunnels::{answer, Bind, Tunnels};
use super::{exec, status};
use crate::exitmap::sysexits::EX_USAGE;
use crate::mux::frame::{self, Frames, Kind, Op};
use crate::ssh::resolve::Resolved;

/// No other machine to share the dials with: a mux with no home.
pub(in crate::mux) struct Alone;

impl Slots for Alone {
    fn take(&self) -> BoxFuture<'_, Ticket> {
        Box::pin(async { Box::new(()) as Ticket })
    }
}

pub(in crate::mux) struct Warm {
    name: String,
    pool: Arc<Pool>,
    tunnels: Arc<Tunnels>,
    ahead: usize,
    log: Arc<Log>,
    /// The limits in force, and the pinned host key, for the status.
    set: Mutex<(Settings, Option<String>)>,
    routes: AbortHandle,
}

impl Drop for Warm {
    fn drop(&mut self) {
        self.routes.abort();
    }
}

fn pin(ways: &[Resolved]) -> Option<String> {
    ways.first().and_then(|way| way.options.host_key_fingerprints.first().cloned())
}

impl Warm {
    /// Start to connect to the machine `name` over `ways`, the first one
    /// first, on the runtime of the caller; it returns at once.
    pub(in crate::mux) fn start(
        ways: Vec<Resolved>,
        settings: Settings,
        ahead: usize,
        slots: Arc<dyn Slots>,
        log: Arc<Log>,
    ) -> Arc<Warm> {
        let bind = ways.first().map_or_else(Bind::default, bind_of);
        let set = Mutex::new((settings.clone(), pin(&ways)));
        let name = settings.name.clone();
        let link = Link::start(Warmer { ssh: SshDialer::new(ways), ahead }, settings, slots);
        let pool = Arc::new(Pool::new(link, &name, &log));
        let watched = pool.clone();
        let routes = tokio::spawn(async move { follow_routes(&watched.link).await }).abort_handle();
        let tunnels = Tunnels::new(&pool, bind, &log);
        pool.listens_with(&tunnels);
        Arc::new(Warm { name, pool, tunnels, ahead, log, set, routes })
    }

    /// The standing `-R`, `-L` and `-D`, and the far listeners of the
    /// clients.
    pub(in crate::mux) fn tunnels(&self) -> &Arc<Tunnels> {
        &self.tunnels
    }

    /// One client: `frames` holds what was read of `stream` so far. `body` is
    /// its request, where the caller read one that it leaves to the machine
    /// (`exec`, `forward`, the tunnels); with none its first byte is `S`, and it speaks
    /// SSH.
    pub(in crate::mux) async fn client<S>(self: Arc<Self>, stream: S, frames: Frames, body: Option<Vec<u8>>)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let Some(body) = body else { return self.speaks_ssh(Replayed::new(frames.into_rest(), stream)).await };
        let (rd, mut wr) = tokio::io::split(stream);
        let answer = match frame::parse_request(&body) {
            Ok(Op::Exec(ask)) => return exec::run(&self.pool, &self.name, ask, rd, frames, &mut wr).await,
            Ok(Op::Forward { add, spec }) => answer::forward(&self.tunnels, add, &spec).await,
            Ok(Op::Tunnel { add, spec }) => answer::tunnel(&self.tunnels, add, &spec).await,
            Ok(Op::Tunnels) => answer::rows(&self.tunnels),
            Ok(_) => frame::failed(EX_USAGE, "a request that this end does not take"),
            Err(why) => frame::failed(EX_USAGE, &why),
        };
        let _ = frame::write(&mut wr, Kind::Reply, &answer).await;
    }

    /// A client whose first byte is `S`: it speaks SSH, as stock `ssh`, `scp`
    /// and `git` do. The SSH server of this stream takes it from here, with
    /// the pool as its [`podssh_ssh::warm::upstream::Upstream`]:
    /// `self.pool.clone()`.
    async fn speaks_ssh<S>(&self, stream: Replayed<S>)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        self.log.info("mux: closed a client that speaks SSH: this mux does not serve it yet");
        drop(stream);
    }

    pub(in crate::mux) fn watch(&self) -> watch::Receiver<State> {
        self.pool.link.watch()
    }

    pub(in crate::mux) fn state(&self) -> State {
        self.watch().borrow().clone()
    }

    /// Sessions in use, and clients that wait for one.
    #[allow(dead_code)] // The process of a home asks it.
    pub(in crate::mux) fn counts(&self) -> (usize, usize) {
        self.pool.counts()
    }

    /// The commands, the streams and the clients that wait, on each
    /// connection: at 0 nobody loses anything when it ends.
    #[allow(dead_code)] // The process of a home asks it.
    pub(in crate::mux) fn busy(&self) -> usize {
        self.pool.busy()
    }

    /// The machine's row of the status.
    pub(in crate::mux) fn row(&self) -> Map<String, Value> {
        let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let (settings, host_key) = (&set.0, set.1.as_deref());
        status::row(&self.state(), &status::Facts { name: &self.name, settings, host_key, counts: self.pool.counts() })
    }

    /// Other settings from now on ([`Link::change`]).
    #[allow(dead_code)] // The process of a home does it.
    pub(in crate::mux) fn change(&self, ways: Vec<Resolved>, settings: Settings, drop_now: bool) {
        *self.set.lock().unwrap_or_else(PoisonError::into_inner) = (settings.clone(), pin(&ways));
        self.pool.link.set(settings);
        self.pool.link.change(Warmer { ssh: SshDialer::new(ways), ahead: self.ahead }, drop_now);
    }

    /// Make no new connection ([`Link::retire`]).
    #[allow(dead_code)] // The process of a home does it.
    pub(in crate::mux) fn retire(&self) {
        self.pool.link.retire();
    }

    /// End each connection, and the listeners.
    pub(in crate::mux) async fn end(&self) {
        self.tunnels.close();
        self.pool.link.end().await;
    }
}

/// How the forwards of `resolved` are bound.
pub(super) fn bind_of(resolved: &Resolved) -> Bind {
    Bind { gateway_ports: resolved.gateway_ports, unlink: resolved.stream_local_unlink }
}
