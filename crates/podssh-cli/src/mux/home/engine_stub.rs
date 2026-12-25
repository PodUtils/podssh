//! A stand-in for the engine, in a test build alone and with
//! `PODSSH_MUX_TEST_STUB`: no connection, but each answer of the life, so
//! that the whole life of the processes is tested with no server. It
//! "connects" after `PODSSH_MUX_STUB_DIAL_MS`, holding a dial place; its
//! tunnels hold a lock file each, as the far port is held; `work` answers
//! after some time, and `stream` writes a line each 20 ms until its end.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use pod_core::lock::{FileLock, Mode};
use serde_json::{json, Value};
use tokio::sync::watch;

use super::engine::{Engine, Later, Plan};
use super::place::Home;
use super::registry::{Machine, Tunnel};
use super::status::{MachineStatus, TunnelStatus};
use super::wire::{number, Talk};
use crate::mux::frame::Kind;

struct Inner {
    status: MachineStatus,
    wanted: Vec<Tunnel>,
    /// The tunnels that are up, with the lock that stands for the port.
    up: Vec<(TunnelStatus, FileLock)>,
    serving: bool,
}

struct Shared {
    home: Home,
    inner: Mutex<Inner>,
    busy: AtomicUsize,
    connected: watch::Sender<Option<Result<(), String>>>,
}

pub struct Stub(Arc<Shared>);

/// One command or stream, counted while it lives.
struct Busy(Arc<Shared>);

impl Busy {
    fn of(shared: &Arc<Shared>) -> Busy {
        shared.busy.fetch_add(1, Ordering::SeqCst);
        Busy(shared.clone())
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.busy.fetch_sub(1, Ordering::SeqCst);
    }
}

fn now() -> Option<String> {
    Some(pod_core::clock::rfc3339(SystemTime::now()))
}

impl Shared {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Take each port that is wanted and free; one that is held is tried
    /// again by the next call.
    fn ports(&self) {
        let mut inner = self.inner();
        let wanted = if inner.serving && inner.status.connected { inner.wanted.clone() } else { Vec::new() };
        inner.up.retain(|(up, _)| wanted.iter().any(|t| t.kind == up.kind && t.spec == up.spec));
        for tunnel in &wanted {
            if inner.up.iter().any(|(up, _)| up.kind == tunnel.kind && up.spec == tunnel.spec) {
                continue;
            }
            let name = super::place::key(&format!("{} {} {}", tunnel.machine, tunnel.kind, tunnel.spec));
            let port = self.home.file(&format!("stub-port-{name}.lock"));
            if let Ok(Some(lock)) = FileLock::try_lock(&port, Mode::Exclusive) {
                let status = TunnelStatus { state: "up".into(), up: true, since: now(), ..TunnelStatus::of(tunnel) };
                inner.up.push((status, lock));
            }
        }
    }
}

impl Engine for Stub {
    fn start(plan: Plan) -> Stub {
        let status = MachineStatus {
            state: "connecting".into(),
            way: Some("first".into()),
            way_name: Some("stub".into()),
            ..MachineStatus::of(&plan.machine)
        };
        let inner = Inner { status, wanted: plan.tunnels, up: Vec::new(), serving: false };
        let shared = Arc::new(Shared {
            home: plan.home,
            inner: Mutex::new(inner),
            busy: AtomicUsize::new(0),
            connected: watch::Sender::new(None),
        });
        let dial = std::env::var("PODSSH_MUX_STUB_DIAL_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
        let (own, slots, log) = (shared.clone(), plan.slots, plan.log);
        tokio::spawn(async move {
            let ticket = slots
                .take(|| {
                    let mut inner = own.inner();
                    inner.status.reason_code = Some("dial_queued".into());
                    inner.status.waiting_reason = Some("four others of this home dial now".into());
                })
                .await;
            tokio::time::sleep(Duration::from_millis(dial)).await;
            drop(ticket);
            {
                let mut inner = own.inner();
                let status = &mut inner.status;
                (status.reason_code, status.waiting_reason) = (None, None);
                (status.state, status.connected, status.since) = ("up".into(), true, now());
                (status.round_trip_ms, status.connections) = (Some(0.1), 1);
            }
            log.say("up (stand-in engine, no connection)");
            own.connected.send_replace(Some(Ok(())));
            loop {
                own.ports();
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
        Stub(shared)
    }

    fn status(&self) -> MachineStatus {
        let mut status = self.0.inner().status.clone();
        status.sessions_open = self.busy() as u64;
        status
    }

    fn tunnels(&self) -> Vec<TunnelStatus> {
        let inner = self.0.inner();
        let up =
            |t: &Tunnel| inner.up.iter().find(|(u, _)| u.kind == t.kind && u.spec == t.spec).map(|(u, _)| u.clone());
        inner.wanted.iter().map(|t| up(t).unwrap_or_else(|| TunnelStatus::of(t))).collect()
    }

    fn connected(&self) -> Later<'_, Result<(), String>> {
        let mut state = self.0.connected.subscribe();
        Box::pin(async move {
            let got = state.wait_for(Option::is_some).await.ok().and_then(|s| s.clone());
            got.unwrap_or_else(|| Err("the engine ended".into()))
        })
    }

    fn serve_tunnels(&self) {
        self.0.inner().serving = true;
        self.0.ports();
    }

    fn hold_tunnels(&self) -> Later<'_, ()> {
        self.0.inner().serving = false;
        self.0.ports();
        Box::pin(std::future::ready(()))
    }

    fn change(&self, machine: Machine, tunnels: Vec<Tunnel>) {
        {
            let mut inner = self.0.inner();
            inner.wanted = tunnels;
            let new = MachineStatus::of(&machine);
            if inner.status.host_key != new.host_key {
                inner.status.drops += 1;
                inner.status.since = now();
            }
            inner.status.host_key = new.host_key;
            inner.status.silent_limit_s = new.silent_limit_s;
            inner.status.dial_limit_s = new.dial_limit_s;
        }
        self.0.ports();
    }

    fn busy(&self) -> usize {
        self.0.busy.load(Ordering::SeqCst)
    }

    fn client(&self, mut talk: Talk, first: Value) -> Later<'_, ()> {
        let busy = Busy::of(&self.0);
        Box::pin(async move {
            let _busy = busy;
            let pid = std::process::id();
            let time = Duration::from_millis(number(&first, "ms"));
            match first.get("op").and_then(Value::as_str) {
                Some("work") => {
                    tokio::time::sleep(time).await;
                    talk.reply(&json!({"ok": true, "pid": pid})).await;
                }
                Some("stream") => {
                    let until = Instant::now() + time;
                    let mut count = 0u64;
                    while Instant::now() < until {
                        if talk.send(Kind::Stdout, &json!(count)).await.is_err() {
                            return;
                        }
                        count += 1;
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                    talk.reply(&json!({"ok": true, "pid": pid, "count": count})).await;
                }
                op => talk.reply(&super::wire::no("unknown_op", &format!("no op {op:?}"))).await,
            }
        })
    }

    fn end(&self) -> Later<'_, ()> {
        Box::pin(std::future::ready(()))
    }
}
