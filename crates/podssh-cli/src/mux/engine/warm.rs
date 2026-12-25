//! The engine of one machine of a home (`mux/home/life.rs`): its link, which
//! connects again by itself, and a pool of sessions for each connection that
//! the link gives. The life of the process owns the name and the local
//! stream; what comes here is the clients whose request it does not know.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use podssh_ssh::{Log, LogLevel};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use super::conn::Conn;
use super::link::ssh::{follow_routes, SshConn, SshDialer};
use super::link::{self, BoxFuture, DialFailed, Dialer, Link, Phase, Refused, Say, Settings, Ticket};
use super::pool::Pool;
use crate::exitmap::sysexits::EX_USAGE;
use crate::mux::frame::{self, Kind, Op, Why};
use crate::mux::home::engine::{Engine, Later, Plan};
use crate::mux::home::registry::{Machine, Tunnel};
use crate::mux::home::slots::Slots;
use crate::mux::home::status::{MachineStatus, TunnelStatus};
use crate::mux::home::wire::Talk;
use crate::ssh::resolve::{self, Env, Resolved};

/// The ways of a machine, or why its words cannot be used.
enum Ways {
    Ssh(SshDialer),
    Bad(String),
}

impl Ways {
    fn of(machine: &Machine) -> Ways {
        let words = std::iter::once(&machine.args).chain(&machine.fallbacks);
        match words.map(|words| way(words, machine)).collect::<Result<Vec<_>, String>>() {
            Ok(ways) => Ways::Ssh(SshDialer::new(ways)),
            Err(why) => Ways::Bad(why),
        }
    }
}

/// One way as `podssh ssh` would go it, with the machine's key as the only
/// one that is taken, whatever known_hosts or the words say.
fn way(words: &[String], machine: &Machine) -> Result<Resolved, String> {
    let parsed = crate::tree::parse(std::iter::once("ssh".to_string()).chain(words.iter().cloned()));
    let crate::parsed::Parsed::Command { ssh: Some(mut ssh), .. } = parsed else {
        return Err("podssh ssh does not take the words of the machine".into());
    };
    ssh.no_command = true;
    let mut resolved = resolve::resolve_or_refuse(&ssh, &Env::from_process()).map_err(|refusal| refusal.message)?;
    let pin = machine.fingerprint().ok_or("the machine's host key cannot be read")?;
    resolved.options.host_key_fingerprints = vec![pin];
    // Its lines may hold a name or an address: the status has the reason.
    resolved.options.log_level = LogLevel::Quiet;
    Ok(resolved)
}

impl Dialer for Ways {
    type Conn = SshConn;

    fn dial(&self, way: usize) -> BoxFuture<'_, Result<SshConn, DialFailed>> {
        match self {
            Ways::Ssh(dialer) => dialer.dial(way),
            Ways::Bad(why) => {
                let text = why.clone();
                let failed = DialFailed { code: "config_bad", kind: link::Kind::Refused, text, exit_code: None };
                Box::pin(std::future::ready(Err(failed)))
            }
        }
    }

    fn ways(&self) -> usize {
        match self {
            Ways::Ssh(dialer) => dialer.ways(),
            Ways::Bad(_) => 1,
        }
    }
}

impl link::Slots for Slots {
    fn take(&self) -> BoxFuture<'_, Ticket> {
        // The link says `dial_queued` by itself while this waits.
        Box::pin(async { Box::new(Slots::take(self, || {}).await) as Ticket })
    }
}

fn settings(machine: &Machine) -> Settings {
    let mut settings = Settings::new(&machine.name);
    settings.dial_limit = std::time::Duration::from_secs(machine.settings.dial_limit_s);
    settings.silent_limit = std::time::Duration::from_secs(machine.settings.silent_limit_s);
    settings
}

struct Shared {
    link: Link<Ways>,
    /// The machine as it is asked for, and its tunnels.
    wanted: Mutex<(Machine, Vec<Tunnel>)>,
    /// The pool of each connection that still lives.
    pools: Mutex<Vec<(Arc<SshConn>, Arc<Pool>)>>,
    /// Clients that are served, those that wait too.
    clients: AtomicUsize,
    waiting: AtomicUsize,
    log: Arc<Log>,
}

/// The engine of one machine.
pub(crate) struct Warm(Arc<Shared>);

/// Counts while it lives.
struct Counted<'a>(&'a AtomicUsize);

impl<'a> Counted<'a> {
    fn of(count: &'a AtomicUsize) -> Counted<'a> {
        count.fetch_add(1, Ordering::SeqCst);
        Counted(count)
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// The pool of `conn`, made with its first use.
    fn pool(self: &Arc<Self>, conn: &Arc<SshConn>) -> Arc<Pool> {
        let mut pools = lock(&self.pools);
        if let Some((_, pool)) = pools.iter().find(|(c, _)| Arc::ptr_eq(c, conn)) {
            return pool.clone();
        }
        let (name, ahead) = {
            let wanted = lock(&self.wanted);
            (wanted.0.name.clone(), wanted.0.settings.spares as usize)
        };
        let pool = Pool::start(Conn::of(conn.hops()), &name, ahead, &self.log);
        pools.push((conn.clone(), pool.clone()));
        let (own, conn, ended) = (Arc::downgrade(self), conn.clone(), pool.clone());
        tokio::spawn(async move {
            podssh_ssh::local::closed(conn.handle()).await;
            ended.end("the connection ended");
            if let Some(own) = own.upgrade() {
                lock(&own.pools).retain(|(c, _)| !Arc::ptr_eq(c, &conn));
            }
        });
        pool
    }

    /// The connection for a new command, with each line of the wait on `wr`.
    async fn connection<W: AsyncWrite + Unpin>(&self, told: bool, wr: &mut W) -> Result<Arc<SshConn>, Refused> {
        let _waiting = Counted::of(&self.waiting);
        let (tell, mut lines) = mpsc::unbounded_channel::<String>();
        let say: Say = Arc::new(move |line: &str| {
            let _ = tell.send(line.to_string());
        });
        let current = self.link.current(None, say);
        tokio::pin!(current);
        loop {
            tokio::select! {
                biased;
                got = &mut current => return got,
                Some(line) = lines.recv() => {
                    if told && frame::write(wr, Kind::Message, line.as_bytes()).await.is_err() {
                        let text = "the client went".to_string();
                        return Err(Refused { code: "internal", kind: link::Kind::Retry, text });
                    }
                }
            }
        }
    }
}

fn word(kind: link::Kind) -> &'static str {
    match kind {
        link::Kind::Retry => "retry",
        link::Kind::Refused => "refused",
    }
}

/// `exec`, on the connection that new work gets now.
async fn exec<R, W>(shared: Arc<Shared>, ask: frame::Exec, rd: R, frames: frame::Frames, wr: &mut W)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let conn = match shared.connection(ask.told, wr).await {
        Ok(conn) => conn,
        Err(why) => {
            let why = Why::new(why.text, why.code, word(why.kind));
            let _ = frame::write(wr, Kind::Reply, &frame::refused(podssh_ssh::EXIT_FAILURE, &why)).await;
            return;
        }
    };
    let _work = conn.work();
    let pool = shared.pool(&conn);
    let name = lock(&shared.wanted).0.name.clone();
    conn.scope().run(super::exec::run(&pool, &name, ask, rd, frames, wr)).await;
}

impl Engine for Warm {
    fn start(plan: Plan) -> Warm {
        let Plan { machine, tunnels, slots, log, .. } = plan;
        let link = Link::start(Ways::of(&machine), settings(&machine), Arc::new(slots));
        let mut state = link.watch();
        let shared = Arc::new(Shared {
            link,
            wanted: Mutex::new((machine, tunnels)),
            pools: Mutex::default(),
            clients: AtomicUsize::new(0),
            waiting: AtomicUsize::new(0),
            log: Arc::new(Log::new(LogLevel::Quiet)),
        });
        let own = shared.clone();
        tokio::spawn(async move { follow_routes(&own.link).await });
        let own = shared.clone();
        tokio::spawn(async move {
            let mut last = (Phase::default(), 0);
            loop {
                let (phase, generation, line) = {
                    let now = state.borrow_and_update();
                    (now.phase, now.generation, now.waiting_reason.clone().unwrap_or_default())
                };
                if (phase, generation) != last {
                    log.say(&format!("{} {line}", phase.word()));
                }
                // The sessions ahead are opened with the connection, not with
                // the first command.
                if phase == Phase::Up && generation != last.1 {
                    let soon = tokio::time::Instant::now() + std::time::Duration::from_secs(1);
                    if let Ok(conn) = own.link.current(Some(soon), Arc::new(|_| {})).await {
                        own.pool(&conn);
                    }
                }
                last = (phase, generation);
                if state.changed().await.is_err() {
                    return;
                }
            }
        });
        Warm(shared)
    }

    fn status(&self) -> MachineStatus {
        let state = self.0.link.watch().borrow().clone();
        let machine = lock(&self.0.wanted).0.clone();
        let time = |at: Option<std::time::SystemTime>| at.map(pod_core::clock::rfc3339);
        let counts: Vec<_> = lock(&self.0.pools).iter().map(|(_, pool)| pool.counts()).collect();
        MachineStatus {
            state: state.phase.word().into(),
            connected: state.connected(),
            since: time(state.since),
            silent_since: time(state.silent_since),
            round_trip_ms: state.round_trip_ms.map(|ms| ms as f64),
            drops: state.drops,
            failed_tries: u64::from(state.failed_tries),
            waiting_reason: state.waiting_reason.clone(),
            reason_code: state.reason_code.map(String::from),
            dial_exit_code: state.dial_exit_code,
            retry_at: time(state.retry_at),
            way: Some(if state.way == 0 { "first" } else { "fallback" }.into()),
            way_name: Some(if state.way == 0 { "first".into() } else { format!("fallback {}", state.way) }),
            sessions_open: counts.iter().map(|c| c.held as u64).sum(),
            sessions_waiting: counts.iter().map(|c| c.waiting as u64).sum::<u64>()
                + self.0.waiting.load(Ordering::SeqCst) as u64,
            connections: state.connections as u64,
            ..MachineStatus::of(&machine)
        }
    }

    fn tunnels(&self) -> Vec<TunnelStatus> {
        let not_yet = |tunnel: &Tunnel| TunnelStatus {
            reason_code: Some("internal".into()),
            last_error: Some("this build keeps the tunnel and does not serve it yet".into()),
            ..TunnelStatus::of(tunnel)
        };
        lock(&self.0.wanted).1.iter().map(not_yet).collect()
    }

    fn connected(&self) -> Later<'_, Result<(), String>> {
        let mut state = self.0.link.watch();
        Box::pin(async move {
            let done = |s: &link::State| s.connected() || s.phase == Phase::Refused;
            match state.wait_for(done).await {
                Ok(s) if s.connected() => Ok(()),
                Ok(s) => Err(s.waiting_reason.clone().unwrap_or_else(|| "refused".into())),
                Err(_) => Err("the link ended".into()),
            }
        })
    }

    fn serve_tunnels(&self) {}

    fn hold_tunnels(&self) -> Later<'_, ()> {
        Box::pin(std::future::ready(()))
    }

    fn change(&self, machine: Machine, tunnels: Vec<Tunnel>) {
        let before = std::mem::replace(&mut *lock(&self.0.wanted), (machine.clone(), tunnels)).0;
        // Another key or another way is another machine: what runs on the old
        // one ends now. A setting drops nothing.
        let other = |a: &Machine, b: &Machine| (&a.host_key, &a.args, &a.fallbacks) != (&b.host_key, &b.args, &b.fallbacks);
        if other(&before, &machine) {
            self.0.link.change(Ways::of(&machine), before.host_key != machine.host_key || before.args != machine.args);
        }
    }

    fn busy(&self) -> usize {
        self.0.clients.load(Ordering::SeqCst)
    }

    fn client(&self, talk: Talk, first: Value) -> Later<'_, ()> {
        let counted = Counted::of(&self.0.clients);
        Box::pin(async move {
            let _counted = counted;
            let Talk { stream, frames } = talk;
            let (rd, mut wr) = tokio::io::split(stream);
            let answer = match frame::parse_request(first.to_string().as_bytes()) {
                Ok(Op::Exec(ask)) => return exec(self.0.clone(), ask, rd, frames, &mut wr).await,
                Ok(_) => frame::failed(EX_USAGE, "a machine of a home keeps its forwards: podssh mux tunnel add"),
                Err(why) => frame::failed(EX_USAGE, &why),
            };
            let _ = frame::write(&mut wr, Kind::Reply, &answer).await;
        })
    }

    fn end(&self) -> Later<'_, ()> {
        Box::pin(async move {
            let pools = std::mem::take(&mut *lock(&self.0.pools));
            for (conn, pool) in pools {
                pool.end("the process of the machine ends");
                link::Conn::end(&*conn);
            }
            // The goodbye is a task of its own.
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        })
    }
}
