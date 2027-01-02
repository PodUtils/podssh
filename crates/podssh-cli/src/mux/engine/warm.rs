//! A machine that is kept warm: its connection, which connects again by
//! itself, the sessions that wait open on it, and its tunnels. It has
//! no listener of its own, no name and no end: a mux (`mod.rs`) or the
//! process of a home puts these around it, and gives it the streams of the
//! clients.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use podssh_ssh::russh::keys::PrivateKey;
use podssh_ssh::warm::endpoint;
use podssh_ssh::Log;
use serde_json::{Map, Value};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;
use tokio::task::AbortHandle;

use super::link::ssh::SshDialer;
use super::link::{BoxFuture, Hurry, Link, Settings, Slots, State, Ticket, Toward};
use super::pool::{Pool, Warmer};
use super::replayed::Replayed;
use super::sent::Sent;
use super::told::Teller;
use super::tunnels::{answer, Bind, Tunnels};
use super::{exec, gate, status, up};
use crate::exitmap::sysexits::EX_USAGE;
use crate::mux::frame::{self, Frames, Kind, Op};
use crate::ssh::dial_program;
use crate::ssh::resolve::{Resolved, Transport};

/// No other machine to share the dials with: a mux with no home.
pub(in crate::mux) struct Alone;

impl Slots for Alone {
    fn take(&self, _: Toward, _: Hurry) -> BoxFuture<'_, Ticket> {
        Box::pin(async { Box::new(()) as Ticket })
    }
}

pub(in crate::mux) struct Warm {
    name: String,
    pool: Arc<Pool>,
    tunnels: Arc<Tunnels>,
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

async fn tell(mut state: watch::Receiver<State>, log: Arc<Log>) {
    let mut teller = Teller::new(false);
    loop {
        let lines = teller.lines(&state.borrow_and_update());
        for line in lines {
            log.info(&format!("mux: {line}"));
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
/// that its last line is in the reason. One with no limit in its words gets
/// that of an answer at each dial, where there is one.
fn within(mut ways: Vec<Resolved>, settings: &Settings) -> Vec<Resolved> {
    for way in &mut ways {
        if let (Transport::Exec(program), false) = (&mut way.transport, settings.dial_limit.is_zero()) {
            if program.limit != dial_program::LIMIT || settings.answer_limit.is_zero() {
                program.limit = program.limit.min(settings.dial_limit.mul_f64(0.98));
            }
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
        wait_for_node: bool,
        slots: Arc<dyn Slots>,
        sent: Arc<Sent>,
        log: Arc<Log>,
    ) -> Arc<Warm> {
        let bind = ways.first().map_or_else(Bind::default, bind_of);
        let set = Mutex::new((settings.clone(), pin(&ways)));
        let name = settings.name.clone();
        let mut ssh = SshDialer::new(within(ways, &settings)).with_session(ahead > 0);
        ssh.wait_for_node = wait_for_node;
        let link = Link::start(Warmer { ssh, ahead, far: Arc::default() }, settings, slots);
        let pool = Arc::new(Pool::new(link, &name, sent, &log));
        let told = tokio::spawn(tell(pool.link.watch(), log.clone())).abort_handle();
        let tunnels = Tunnels::new(&pool, bind, &log);
        pool.listens_with(&tunnels);
        Arc::new(Warm { name, pool, tunnels, log, set, told, ssh_key: OnceLock::new() })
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
        let Some(body) = body else { return self.ssh_client(stream, frames, None).await };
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

    /// A client that speaks SSH, whose commands wait `within` for a session.
    pub(in crate::mux) async fn ssh_client<S>(&self, stream: S, frames: Frames, within: Option<Duration>)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        // It can ask for a session at any time, or have a forward of its own.
        let _uses = self.pool.link.using();
        self.speaks_ssh(Replayed::new(frames.into_rest(), stream), within).await
    }

    /// Serve the clients that speak SSH too, with `key` as the host key.
    pub(in crate::mux) fn serve_ssh(&self, key: PrivateKey) {
        let _ = self.ssh_key.set(key);
    }

    /// A client whose first byte is `S`: it speaks SSH, as stock `ssh`, `scp`
    /// and `git` do (#459).
    async fn speaks_ssh<S>(&self, stream: Replayed<S>, within: Option<Duration>)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let Some(key) = self.ssh_key.get() else {
            self.log.info("mux: closed a client that speaks SSH: this mux has no key for it");
            return;
        };
        let settings = endpoint::Settings { session_limit: within, ..endpoint::Settings::new(&self.name) };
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

    /// The commands, the streams and the clients that wait, on each
    /// connection: at 0 nobody loses anything when it ends.
    pub(in crate::mux) fn busy(&self) -> usize {
        self.pool.busy()
    }

    /// The machine's row of the status.
    pub(in crate::mux) fn row(&self) -> Map<String, Value> {
        self.row_with(self.look())
    }

    /// Begin the look at the lock file for [`row_with`](Self::row_with): many
    /// machines are looked at side by side.
    pub(in crate::mux) fn look(&self) -> Option<(PathBuf, gate::Look)> {
        self.pool.gate.look()
    }

    pub(in crate::mux) fn row_with(&self, look: Option<(PathBuf, gate::Look)>) -> Map<String, Value> {
        let look = look.map(|(file, look)| (file.to_string_lossy().into_owned(), look.end()));
        let lock = look.map_or((None, None), |(file, reason)| (Some(file), reason));
        let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let (settings, host_key) = (&set.0, set.1.as_deref());
        let mut state = self.state();
        state.connections += self.pool.inner_connections();
        let counts = self.pool.counts();
        status::row(&state, &status::Facts { name: &self.name, settings, host_key, counts, lock })
    }

    pub(in crate::mux) async fn status(self: &Arc<Self>) -> Map<String, Value> {
        let warm = self.clone();
        tokio::task::spawn_blocking(move || warm.row()).await.unwrap_or_else(|_| {
            Map::from_iter([("locked".into(), true.into()), ("lock_reason".into(), "status reader ended".into())])
        })
    }

    /// Other settings from now on ([`Link::change`]).
    pub(in crate::mux) fn change(&self, ways: Vec<Resolved>, settings: Settings, ahead: usize, drop_now: bool) {
        *self.set.lock().unwrap_or_else(PoisonError::into_inner) = (settings.clone(), pin(&ways));
        let ways = within(ways, &settings);
        self.pool.link.set(settings);
        let ssh = SshDialer::new(ways).with_session(ahead > 0);
        let warmer = Warmer { ssh, ahead, far: Arc::default() };
        self.pool.link.change(warmer, drop_now);
    }

    /// The lock file from now on ([`gate`]), and the second since 1970 from
    /// which nothing new goes out: the connection stays as it is.
    pub(in crate::mux) fn keep_to(&self, file: Option<PathBuf>, end: Option<i64>) {
        self.pool.gate.set(file, end);
    }

    /// This host's network changed, or it slept ([`Link::woke`]): one
    /// [`super::host_watch`] of the process tells it to each machine.
    pub(in crate::mux) fn woke(&self) {
        self.pool.link.woke();
    }

    /// Other limits, and the same connection.
    pub(in crate::mux) fn set(&self, settings: Settings) {
        self.set.lock().unwrap_or_else(PoisonError::into_inner).0 = settings.clone();
        self.pool.link.set(settings);
    }

    /// Somebody wants the machine: one that refused or that waits for its
    /// time is dialed soon ([`Link::want`]).
    pub(in crate::mux) fn want(&self) {
        self.pool.link.want();
    }

    /// Make no new connection ([`Link::retire`]).
    pub(in crate::mux) fn retire(&self) {
        self.pool.link.retire();
    }

    /// From here on nothing that waits is sent, and each client that waited
    /// has heard it; what runs goes on.
    pub(in crate::mux) async fn shut(&self) {
        self.pool.shut().await;
        self.retire();
    }

    pub(super) fn remaining(&self) -> serde_json::Value {
        self.pool.sent.left().value()
    }

    /// The home was deleted. No time limit cuts a running command.
    pub(in crate::mux) async fn finish(&self) {
        self.shut().await;
        self.pool.sent.finished().await;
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
