//! The state of a home for programs: the types of version 1 of the
//! contract, and the question to each machine's process. All are asked at
//! once, each with a limit, so the answer comes within a second also when
//! many of them hang. A question starts nothing.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::answer::Fail;
use super::place::{Home, Who};
use super::registry::{Machine, Registry, Tunnel};
use super::wire;
use crate::mux::engine::gate::EXPIRED;

/// How long a process has for its answer; the rest of the second is for
/// the start of this one and for what it writes.
pub const LIMIT: Duration = Duration::from_millis(600);

/// One machine, as `mux status --json` gives it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MachineStatus {
    pub name: String,
    /// `connecting`, `up`, `silent`, `down`, `refused`, `idle`, `expired` or
    /// `no_answer`.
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
    /// Since when a dial runs that has had no answer for some seconds.
    pub dial_hangs_since: Option<String>,
    pub retry_at: Option<String>,
    /// `first` or `fallback`.
    pub way: Option<String>,
    pub way_name: Option<String>,
    pub sessions_open: u64,
    pub sessions_waiting: u64,
    pub connections: u64,
    /// The connections whose road is away, and which come back by themselves.
    pub waits_for_road: Vec<RoadWait>,
    pub silent_limit_s: u64,
    pub dial_limit_s: u64,
    pub answer_limit_s: u64,
    pub host_key: Option<String>,
    pub version: Option<String>,
    pub pid: Option<u32>,
    /// How long the dial and the login of the present connection took.
    pub dial_ms: Option<u64>,
    pub login_ms: Option<u64>,
    /// How often a fault of the program ended its tasks since its process
    /// began; it started again each time.
    pub restarts: u64,
    /// An older process of this machine still ends its running commands.
    pub retiring: bool,
    /// A new process takes over just now.
    pub taking_over: bool,
    /// Its lock file, whether that is there, and its first line then: no new
    /// command goes out.
    pub lock_file: Option<String>,
    pub locked: bool,
    pub lock_reason: Option<String>,
    /// When nothing new goes to it any more.
    pub valid_until: Option<String>,
    pub idle_limit_s: u64,
    /// [`Machine::settings_hash`].
    pub settings_hash: String,
    /// The birth of the process `pid`, as [`ProcessStatus`] has it.
    pub start_time: Option<String>,
}

/// One process of the home.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessStatus {
    /// `guard`, `run`, or `retiring`: it gave its name away, and ends its
    /// commands.
    pub role: String,
    /// The one machine of it, where each has a process of its own.
    pub machine: Option<String>,
    pub pid: Option<u32>,
    /// When it began, in the words of the system: no time to read, but with
    /// the number it names one process for ever.
    pub start_time: Option<String>,
    pub version: Option<String>,
}

impl ProcessStatus {
    fn named(role: &str, machine: Option<String>, pid: Option<u32>, version: Option<String>) -> ProcessStatus {
        let start_time = pid.map(super::process::born).filter(|born| !born.is_empty());
        ProcessStatus { role: role.into(), machine, pid, start_time, version }
    }

    /// This process.
    pub fn own(role: &str, machine: Option<String>) -> ProcessStatus {
        Self::named(role, machine, Some(std::process::id()), Some(super::version()))
    }

    /// The process that a record of the home names.
    fn recorded(role: &str, machine: Option<String>, record: &Value) -> ProcessStatus {
        let text = |field: &str| record[field].as_str().filter(|text| !text.is_empty()).map(String::from);
        ProcessStatus { start_time: text("born"), ..Self::named(role, machine, pid_of(record), text("version")) }
    }

    /// What a process said as it gave its name away; an older podssh says its
    /// number alone.
    pub fn of_retired(answer: &Value, machine: Option<String>) -> Vec<ProcessStatus> {
        let all: Vec<ProcessStatus> = rows(answer, "processes");
        if all.is_empty() {
            vec![Self::named("retiring", machine, pid_of(answer), None)]
        } else {
            all
        }
    }

    pub fn lives(&self) -> bool {
        self.pid.is_some_and(|pid| Some(super::process::born(pid)) == self.start_time)
    }
}

fn pid_of(value: &Value) -> Option<u32> {
    u32::try_from(wire::number(value, "pid")).ok().filter(|pid| *pid > 0)
}

/// A connection that waits for its road.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoadWait {
    pub connection: u64,
    pub since: Option<String>,
    /// When it ends at the latest; none where its road does not know it.
    pub until: Option<String>,
    /// The commands and streams on it.
    pub commands: u64,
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
        let lock_reason = machine.locked();
        MachineStatus {
            name: machine.name.clone(),
            state: "down".into(),
            silent_limit_s: machine.settings.silent_limit_s,
            dial_limit_s: machine.settings.dial_limit_s,
            answer_limit_s: machine.settings.answer_limit_s,
            host_key: machine.fingerprint(),
            idle_limit_s: machine.settings.idle_limit_s,
            settings_hash: machine.settings_hash(),
            valid_until: machine.settings.valid_until.map(crate::mux::given::utc),
            lock_file: machine.settings.lock_file.clone(),
            locked: lock_reason.is_some(),
            lock_reason,
            ..MachineStatus::default()
        }
    }

    pub fn without(machine: &Machine, state: &str, code: &str, why: &str) -> MachineStatus {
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
    pub start_time: Option<String>,
    /// Each process, the guard too.
    pub processes: Vec<ProcessStatus>,
    /// After how long without use the home ends; 0: it does not.
    pub until_idle_s: u64,
    /// The process that the home ends with.
    pub while_pid: Option<u32>,
    pub home: String,
    /// The commands that wait, on all machines, and the dials that hang.
    pub commands_waiting: u64,
    pub dials_hanging: u64,
    pub machines: Vec<MachineStatus>,
}

/// The answer to `op` of each process of the home, all asked at once: none
/// where it does not run, and an empty one where it does not answer.
async fn answers(home: &Home, registry: &Registry, op: &str) -> Vec<(Option<String>, Option<Value>)> {
    let asks = registry.units(home).into_iter().map(|unit| async move {
        let who = Who::of(unit.as_deref());
        let answer = match home.held(who) {
            false => None,
            true => {
                let answer = wire::ask(home, who, &wire::request(op, Value::Null), LIMIT).await;
                Some(answer.ok().filter(wire::yes).unwrap_or(Value::Null))
            }
        };
        (unit, answer)
    });
    futures_util::future::join_all(asks).await
}

/// What the processes say of `name`: that of its own, or that of all.
fn about<'a>(all: &'a [(Option<String>, Option<Value>)], name: &str) -> Option<&'a Value> {
    all.iter().find(|(unit, _)| unit.as_deref().is_none_or(|unit| unit == name)).and_then(|(_, a)| a.as_ref())
}

/// The rows of `field` in an answer.
fn rows<T: serde::de::DeserializeOwned>(answer: &Value, field: &str) -> Vec<T> {
    let rows = answer.get(field).and_then(Value::as_array).into_iter().flatten();
    rows.filter_map(|row| serde_json::from_value(row.clone()).ok()).collect()
}

fn machine(home: &Home, registry: &Registry, machine: &Machine, answer: Option<&Value>) -> MachineStatus {
    let who = registry.who(&machine.name);
    let off = home.off(&machine.name).exists();
    let Some(answer) = answer.filter(|_| !off) else {
        // The guard tries, and the process cannot start.
        let failure = (!off && !home.stopped().exists()).then(|| home.failure(who)).flatten();
        return match failure {
            Some(fail) => MachineStatus::without(machine, "refused", fail.code, &fail.text),
            None => MachineStatus::without(machine, "down", "not_running", "it was not started"),
        };
    };
    let known = rows::<MachineStatus>(answer, "rows").into_iter().find(|row| row.name == machine.name);
    if let Some(mut status) = known {
        status.taking_over = super::place::is_held(&home.take_lock(who));
        return status;
    }
    // The record names the process; the lock says that it lives.
    let record = home.read_record(who);
    let process = record.map(|record| ProcessStatus::recorded("run", None, &record)).unwrap_or_default();
    let why = match answer.is_null() {
        true => "its process runs and does not answer",
        false => "its process does not know it yet",
    };
    MachineStatus {
        pid: process.pid,
        start_time: process.start_time,
        version: process.version,
        ..MachineStatus::without(machine, "no_answer", "internal", why)
    }
}

/// A process finishing commands has given up its name, so a new start can
/// overwrite its normal record. Leave a separate record until it exits.
pub(super) struct Retiring(std::path::PathBuf);

impl Retiring {
    pub(super) fn keep(home: &Home, machine: Option<String>) -> Option<Self> {
        let dir = home.file("retiring");
        podssh_relay::cache::own_dir(&dir).ok()?;
        let path = dir.join(format!("{:032x}", rand::random::<u128>()));
        let row = ProcessStatus::own("retiring", machine);
        super::place::replace(&path, &serde_json::to_vec(&row).ok()?).ok()?;
        Some(Self(path))
    }

    fn collect(home: &Home, processes: &mut Vec<ProcessStatus>) {
        let Ok(entries) = std::fs::read_dir(home.file("retiring")) else { return };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let Ok(Some(text)) = super::place::read(&entry.path()) else { continue };
            let Ok(row) = serde_json::from_str::<ProcessStatus>(&text) else { continue };
            // A killed process could not remove its record. Check the birth.
            if row.lives() && !processes.iter().any(|p| p.pid == row.pid && p.start_time == row.start_time) {
                processes.push(row);
            }
        }
    }
}

impl Drop for Retiring {
    fn drop(&mut self) {
        super::place::remove(&self.0);
    }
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
    let ((held, guard), answers) = tokio::join!(guard, answers(home, registry, "status"));
    let row = |m: &Machine| {
        let mut row = machine(home, registry, m, about(&answers, &m.name));
        // Also where nothing runs, or the clock was just set.
        if let Err(why) = Fail::in_time(m.settings.valid_until) {
            (row.state, row.connected, row.retry_at) = (EXPIRED.into(), false, None);
            (row.reason_code, row.waiting_reason) = (Some(EXPIRED.into()), Some(why.text));
        }
        row
    };
    let machines: Vec<MachineStatus> = registry.machines.iter().map(row).collect();
    let text = |field: &str| guard.as_ref().and_then(|g| g.get(field)?.as_str().map(String::from));
    // With no answer its record names it: the lock says that it lives.
    let record = || home.read_record(Who::Guard);
    let mut processes: Vec<ProcessStatus> = match &guard {
        Some(answer) if answer["start_time"].is_string() => {
            let start_time = text("start_time");
            vec![ProcessStatus { start_time, ..ProcessStatus::named("guard", None, pid_of(answer), text("version")) }]
        }
        Some(_) => record().iter().map(|record| ProcessStatus::recorded("guard", None, record)).collect(),
        None => Vec::new(),
    };
    for (unit, answer) in answers.iter().filter_map(|(unit, answer)| Some((unit, answer.as_ref()?))) {
        let said: Vec<ProcessStatus> = rows(answer, "processes");
        if said.is_empty() {
            let record = home.read_record(Who::of(unit.as_deref()));
            processes.extend(record.iter().map(|record| ProcessStatus::recorded("run", unit.clone(), record)));
        }
        processes.extend(said);
    }
    Retiring::collect(home, &mut processes);
    HomeStatus {
        running: held || answers.iter().any(|(_, answer)| answer.is_some()),
        version: text("version"),
        pid: guard.as_ref().and_then(pid_of),
        since: text("since"),
        start_time: processes.first().filter(|first| first.role == "guard").and_then(|guard| guard.start_time.clone()),
        processes,
        until_idle_s: registry.until_idle_s,
        while_pid: registry.while_pid.as_ref().map(|(pid, _)| *pid),
        home: home.dir.display().to_string(),
        commands_waiting: machines.iter().map(|machine| machine.sessions_waiting).sum(),
        dials_hanging: machines.iter().filter(|machine| machine.dial_hangs_since.is_some()).count() as u64,
        machines,
    }
}

/// Each tunnel; one whose process gives no answer waits.
pub async fn tunnels(home: &Home, registry: &Registry, only: Option<&str>) -> (bool, Vec<TunnelStatus>) {
    let answers = answers(home, registry, "tunnels").await;
    let row = |tunnel: &Tunnel| {
        let answer = about(&answers, &tunnel.machine);
        let known = answer.map(|a| rows::<TunnelStatus>(a, "tunnels")).unwrap_or_default();
        let same = |k: &TunnelStatus| k.machine == tunnel.machine && k.kind == tunnel.kind && k.spec == tunnel.spec;
        let (code, why) = match answer {
            None => ("not_running", "the machine was not started"),
            Some(_) => ("internal", "the process of the machine does not answer"),
        };
        known.into_iter().find(same).unwrap_or_else(|| TunnelStatus {
            reason_code: Some(code.into()),
            last_error: Some(why.into()),
            ..TunnelStatus::of(tunnel)
        })
    };
    let wanted = registry.tunnels.iter().filter(|t| only.is_none_or(|name| t.machine == name));
    let running = home.held(Who::Guard) || answers.iter().any(|(_, answer)| answer.is_some());
    (running, wanted.map(row).collect())
}
