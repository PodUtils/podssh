//! The state of a home for programs: the types of version 1 of the
//! contract, and the question to each machine's process. All are asked at
//! once, each with a limit, so the answer comes within a second also when
//! many of them hang. A question starts nothing.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::place::{Home, Who};
use super::registry::{Machine, Registry, Tunnel};
use super::wire;

/// How long a process has for its answer; the rest of the second is for
/// the start of this one and for what it writes.
pub const LIMIT: Duration = Duration::from_millis(600);

/// One machine, as `mux status --json` gives it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MachineStatus {
    pub name: String,
    /// `connecting`, `up`, `silent`, `down`, `refused` or `no_answer`.
    pub state: String,
    pub connected: bool,
    pub since: Option<String>,
    pub silent_since: Option<String>,
    pub round_trip_ms: Option<f64>,
    pub drops: u64,
    pub failed_tries: u64,
    pub waiting_reason: Option<String>,
    pub reason_code: Option<String>,
    pub dial_exit_code: Option<i32>,
    pub retry_at: Option<String>,
    /// `first` or `fallback`.
    pub way: Option<String>,
    pub way_name: Option<String>,
    pub sessions_open: u64,
    pub sessions_waiting: u64,
    pub connections: u64,
    pub silent_limit_s: u64,
    pub dial_limit_s: u64,
    pub host_key: Option<String>,
    pub version: Option<String>,
    pub pid: Option<u32>,
    /// An older process of this machine still ends its running commands.
    pub retiring: bool,
    /// A new process takes over just now.
    pub taking_over: bool,
}

/// One tunnel, as `mux tunnel list --json` gives it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TunnelStatus {
    pub machine: String,
    pub kind: String,
    pub spec: String,
    pub remote_port: Option<u16>,
    pub local_port: Option<u16>,
    /// `up`, `waiting` or `refused`.
    pub state: String,
    pub up: bool,
    pub since: Option<String>,
    pub last_error: Option<String>,
    pub reason_code: Option<String>,
    /// `own_dead_session` or `foreign`.
    pub held_by: Option<String>,
    pub held_by_name: Option<String>,
    pub connections_open: u64,
    pub connections_total: u64,
}

impl MachineStatus {
    /// What is known of a machine without its process.
    pub fn of(machine: &Machine) -> MachineStatus {
        MachineStatus {
            name: machine.name.clone(),
            state: "down".into(),
            silent_limit_s: machine.settings.silent_limit_s,
            dial_limit_s: machine.settings.dial_limit_s,
            host_key: machine.fingerprint(),
            ..MachineStatus::default()
        }
    }

    fn without(machine: &Machine, state: &str, code: &str, why: &str) -> MachineStatus {
        MachineStatus {
            state: state.into(),
            waiting_reason: Some(why.into()),
            reason_code: Some(code.into()),
            ..MachineStatus::of(machine)
        }
    }
}

impl TunnelStatus {
    /// A tunnel as it is asked for, with its ports, before anybody serves it.
    pub fn of(tunnel: &Tunnel) -> TunnelStatus {
        let (remote_port, local_port) = super::tunnel::ports(&tunnel.kind, &tunnel.spec);
        TunnelStatus {
            machine: tunnel.machine.clone(),
            kind: tunnel.kind.clone(),
            spec: tunnel.spec.clone(),
            remote_port,
            local_port,
            state: "waiting".into(),
            ..TunnelStatus::default()
        }
    }
}

/// The top of `mux status --json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HomeStatus {
    pub running: bool,
    pub version: Option<String>,
    pub pid: Option<u32>,
    pub since: Option<String>,
    pub home: String,
    pub machines: Vec<MachineStatus>,
}

/// Whether the process of `name` holds its lock, and its answer to `op`.
async fn answer(home: &Home, name: &str, op: &str) -> (bool, Option<Value>) {
    let held = home.held(Who::Machine(name));
    if !held {
        return (false, None);
    }
    let answer = wire::ask(home, Who::Machine(name), &wire::request(op, Value::Null), LIMIT).await;
    (true, answer.ok().filter(wire::yes))
}

async fn machine(home: &Home, machine: &Machine) -> MachineStatus {
    let (held, got) = answer(home, &machine.name, "status").await;
    let read = got.and_then(|a| a.get("status").cloned()).and_then(|s| serde_json::from_value(s).ok());
    let mut status: MachineStatus = match (held, read) {
        (false, _) => MachineStatus::without(machine, "down", "not_running", "its process does not run"),
        (true, None) => {
            let mut status =
                MachineStatus::without(machine, "no_answer", "internal", "its process runs and does not answer");
            // The record names it; the lock says that it lives.
            let record = home.read_record(Who::Machine(&machine.name));
            status.pid = record.as_ref().and_then(|r| u32::try_from(wire::number(r, "pid")).ok()).filter(|p| *p > 0);
            status.version = record.and_then(|r| r.get("version")?.as_str().map(String::from));
            status
        }
        (true, Some(status)) => status,
    };
    status.name.clone_from(&machine.name);
    status.taking_over |= super::place::is_held(&home.take_lock(&machine.name));
    status
}

/// The state of the whole home.
pub async fn collect(home: &Home, registry: &Registry) -> HomeStatus {
    let guard = async {
        if !home.held(Who::Guard) {
            return (false, None);
        }
        let asked = wire::ask(home, Who::Guard, &wire::request("status", Value::Null), LIMIT).await;
        (true, asked.ok().filter(wire::yes).or_else(|| home.read_record(Who::Guard)))
    };
    let all = futures_util::future::join_all(registry.machines.iter().map(|m| machine(home, m)));
    let ((held, guard), machines) = tokio::join!(guard, all);
    let text = |field: &str| guard.as_ref().and_then(|g| g.get(field)?.as_str().map(String::from));
    HomeStatus {
        running: held || machines.iter().any(|m| m.reason_code.as_deref() != Some("not_running")),
        version: text("version"),
        pid: guard.as_ref().and_then(|g| u32::try_from(wire::number(g, "pid")).ok()).filter(|p| *p > 0),
        since: text("since"),
        home: home.dir.display().to_string(),
        machines,
    }
}

/// Each tunnel of `machines`; one whose process gives no answer waits.
pub async fn tunnels(home: &Home, registry: &Registry, only: Option<&str>) -> (bool, Vec<TunnelStatus>) {
    let machines = registry.machines.iter().filter(|m| only.is_none_or(|name| m.name == name));
    let asked = machines.map(|m| async move {
        let wanted = registry.tunnels_of(&m.name);
        if wanted.is_empty() {
            return Vec::new();
        }
        let (held, got) = answer(home, &m.name, "tunnels").await;
        let read: Option<Vec<TunnelStatus>> =
            got.and_then(|a| a.get("tunnels").cloned()).and_then(|t| serde_json::from_value(t).ok());
        let (code, why) = match held {
            false => ("not_running", "the process of the machine does not run"),
            true => ("internal", "the process of the machine does not answer"),
        };
        let known = read.unwrap_or_default();
        let find = |t: &Tunnel| {
            let mut status =
                known.iter().find(|k| k.kind == t.kind && k.spec == t.spec).cloned().unwrap_or_else(|| TunnelStatus {
                    reason_code: Some(code.into()),
                    last_error: Some(why.into()),
                    ..TunnelStatus::of(t)
                });
            status.machine.clone_from(&m.name);
            status
        };
        wanted.iter().map(find).collect()
    });
    let rows: Vec<Vec<TunnelStatus>> = futures_util::future::join_all(asked).await;
    let running = home.runs(registry.machines.iter().map(|m| m.name.as_str()));
    (running, rows.concat())
}
