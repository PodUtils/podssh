//! A machine that is kept warm: its connection, which connects again by
//! itself, the sessions that wait open on it, and its tunnels. It has
//! no listener of its own, no name and no end: a mux (`mod.rs`) or the
//! process of a home puts these around it, and gives it the streams of the
//! clients.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use podssh_ssh::russh::keys::PrivateKey;
use podssh_ssh::warm::endpoint;
use podssh_ssh::Log;
use serde_json::{Map, Value};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;
use tokio::task::AbortHandle;

use super::link::ssh::SshDialer;
use super::link::{BoxFuture, Link, Phase, Settings, Slots, State, Ticket};
use super::pool::{Pool, Warmer};
use super::replayed::Replayed;
use super::tunnels::{answer, Bind, Tunnels};
use super::{exec, status, up};
use crate::exitmap::sysexits::EX_USAGE;
use crate::mux::frame::{self, Frames, Kind, Op};
use crate::ssh::resolve::{Resolved, Transport};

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
    /// What says each event.
    told: AbortHandle,
    /// The key of the SSH server on the local stream, once it has one.
    ssh_key: OnceLock<PrivateKey>,
}

impl Drop for Warm {
    fn drop(&mut self) {
        self.told.abort();
    }
}

/// The states that a log tells apart: a try that fails and the next one are
/// no two events.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    Start,
    Up(u64),
    Silent,
    Away,
    Refused,
}

/// One line for each change of the connection after the first, never the
/// same again.
async fn tell(mut state: watch::Receiver<State>, log: Arc<Log>) {
    let mut last = Seen::Start;
    loop {
        let (now, reason) = {
            let state = state.borrow_and_update();
            let now = match state.phase {
                Phase::Up => Seen::Up(state.generation),
                Phase::Silent => Seen::Silent,
                Phase::Refused => Seen::Refused,
                Phase::Connecting | Phase::Down if last == Seen::Start => Seen::Start,
                // It is asked again each minute.
                Phase::Connecting if last == Seen::Refused => Seen::Refused,
                Phase::Connecting | Phase::Down => Seen::Away,
            };
            (now, state.waiting_reason.clone().unwrap_or_default())
        };
        if now != last {
            match (last, now) {
                (Seen::Start, Seen::Up(_)) | (_, Seen::Start) => {}
                (_, Seen::Up(generation)) => log.info(&format!("mux: connected again (connection {generation})")),
                (_, Seen::Silent) => log.info("mux: the machine does not answer; its commands stay"),
                (_, Seen::Away) => log.info(&format!("mux: the connection was lost: {reason}")),
                (_, Seen::Refused) => log.info(&format!("mux: the machine refuses: {reason}")),
            }
            last = now;
        }
        if state.changed().await.is_err() {
            return;
        }
    }
}

fn pin(ways: &[Resolved]) -> Option<String> {
    ways.first().and_then(|way| way.options.host_key_fingerprints.first().cloned())
}

/// The program of a way ends a little before the limit of the whole dial, so
/// that its last line is in the reason.
fn within(mut ways: Vec<Resolved>, settings: &Settings) -> Vec<Resolved> {
    for way in &mut ways {
        if let (Transport::Exec(program), false) = (&mut way.transport, settings.dial_limit.is_zero()) {
            program.limit = program.limit.min(settings.dial_limit.mul_f64(0.98));
        }
    }
    ways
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
        let ssh = SshDialer::new(within(ways, &settings)).with_session(ahead > 0);
        let link = Link::start(Warmer { ssh, ahead, far: Arc::default() }, settings, slots);
        let pool = Arc::new(Pool::new(link, &name, &log));
        let told = tokio::spawn(tell(pool.link.watch(), log.clone())).abort_handle();
        let tunnels = Tunnels::new(&pool, bind, &log);
        pool.listens_with(&tunnels);
        Arc::new(Warm { name, pool, tunnels, ahead, log, set, told, ssh_key: OnceLock::new() })
    }

    /// The standing `-R`, `-L` and `-D`, and the far listeners of the
    /// clients.
    pub(in crate::mux) fn tunnels(&self) -> &Arc<Tunnels> {
        &self.tunnels
    }

    /// One client: `frames` holds what was read of `stream` so far. `body` is
    /// its request, where the caller read one that it leaves to the machine
    /// (`exec`, `forward`, the tunnels, `up`); with none its first byte is `S`, and it speaks
    /// SSH.
    pub(in crate::mux) async fn client<S>(self: Arc<Self>, stream: S, frames: Frames, body: Option<Vec<u8>>)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let Some(body) = body else { return self.speaks_ssh(Replayed::new(frames.into_rest(), stream)).await };
        let (rd, mut wr) = tokio::io::split(stream);
        let answer = match frame::parse_request(&body) {
            Ok(Op::Exec(ask)) => return exec::run(&self.pool, &self.name, ask, rd, frames, &mut wr).await,
            Ok(Op::Up { within }) => return up::run(&self.pool, within, rd, frames, &mut wr).await,
            Ok(Op::Forward { add, spec }) => answer::forward(&self.tunnels, add, &spec).await,
            Ok(Op::Tunnel { add, spec }) => answer::tunnel(&self.tunnels, add, &spec).await,
            Ok(Op::Tunnels) => answer::rows(&self.tunnels),
            Ok(_) => frame::failed(EX_USAGE, "a request that this end does not take"),
            Err(why) => frame::failed(EX_USAGE, &why),
        };
        let _ = frame::write(&mut wr, Kind::Reply, &answer).await;
    }

    /// Serve the clients that speak SSH too, with `key` as the host key.
    pub(in crate::mux) fn serve_ssh(&self, key: PrivateKey) {
        let _ = self.ssh_key.set(key);
    }

    /// A client whose first byte is `S`: it speaks SSH, as stock `ssh`, `scp`
    /// and `git` do (#459).
    async fn speaks_ssh<S>(&self, stream: Replayed<S>)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let Some(key) = self.ssh_key.get() else {
            self.log.info("mux: closed a client that speaks SSH: this mux has no key for it");
            return;
        };
        let settings = endpoint::Settings::new(&self.name);
        if let Err(e) = endpoint::serve(stream, self.pool.clone(), key, settings).await {
            self.log.verbose(&format!("mux: a client that speaks SSH ended: {}", podssh_ws::text::said(&e)));
        }
    }

    pub(in crate::mux) fn name(&self) -> &str {
        &self.name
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
        let mut state = self.state();
        state.connections += self.pool.inner_connections();
        status::row(&state, &status::Facts { name: &self.name, settings, host_key, counts: self.pool.counts() })
    }

    /// Other settings from now on ([`Link::change`]).
    #[allow(dead_code)] // The process of a home does it.
    pub(in crate::mux) fn change(&self, ways: Vec<Resolved>, settings: Settings, drop_now: bool) {
        *self.set.lock().unwrap_or_else(PoisonError::into_inner) = (settings.clone(), pin(&ways));
        let ways = within(ways, &settings);
        self.pool.link.set(settings);
        let ssh = SshDialer::new(ways).with_session(self.ahead > 0);
        let warmer = Warmer { ssh, ahead: self.ahead, far: Arc::default() };
        self.pool.link.change(warmer, drop_now);
    }

    /// This host's network changed, or it slept ([`Link::woke`]): one
    /// [`super::host_watch`] of the process tells it to each machine.
    pub(in crate::mux) fn woke(&self) {
        self.pool.link.woke();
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
