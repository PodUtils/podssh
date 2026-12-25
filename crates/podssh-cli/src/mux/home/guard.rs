//! The guard of a home, `podssh mux guard --home DIR`: it starts each
//! machine's process, and starts it again when it ended. It holds no
//! connection, so nothing is lost when it dies: the machines go on, and
//! whoever finds no guard starts one. A new guard finds what runs by the
//! locks of the names, never by a number that a record names. The guard's
//! own lock makes it the only one.

use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime};

use pod_core::lock::FileLock;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use super::answer::{Done, Fail};
use super::kids::Kids;
use super::listen::{self, Door};
use super::log::Log;
use super::place::{self, Home, Who, PATIENCE};
use super::registry::Registry;
use super::wire::{self, number, Talk};
use crate::mux::frame::Kind;

/// How often each name is looked at; the end of a child wakes at once.
const LOOK: Duration = Duration::from_secs(1);
/// A run that lasted this long was a good one: the next pause is short again.
const GOOD: Duration = Duration::from_secs(10);
/// The longest pause before a process is started again.
const PAUSE_MOST: Duration = Duration::from_secs(30);
/// How long a new process may take until it has its name, and a take-over
/// whose old process is gone.
const STARTS: Duration = Duration::from_secs(10);
/// How long the processes have for their own end at a stop.
const STOPS: Duration = Duration::from_secs(8);

/// One machine as the guard sees it.
#[derive(Default)]
struct Machine {
    /// The process that the guard started last, and when.
    own: Option<(u32, Instant)>,
    failures: u32,
    not_before: Option<Instant>,
    /// Since when nobody has the name.
    free_since: Option<Instant>,
    round: Option<Round>,
}

/// A take-over that this guard started.
struct Round {
    pid: u32,
    at: Instant,
    ended: Option<(u64, String)>,
}

struct Guard {
    home: Home,
    log: Log,
    lock: Option<FileLock>,
    registry: Registry,
    /// The registry's file as it was read last.
    seen: Option<(SystemTime, u64)>,
    machines: BTreeMap<String, Machine>,
    kids: Kids,
    since: String,
    identity: String,
}

/// The pause before the next start after `failures` short runs.
fn pause(failures: u32) -> Duration {
    (Duration::from_millis(200) * failures.saturating_mul(failures)).min(PAUSE_MOST)
}

type Asked = (Value, oneshot::Sender<Value>);

/// Run the guard of `home`; the exit code.
pub async fn run(home: Home) -> i32 {
    let log = Log::of(&home, "guard");
    match start(home, &log).await {
        Ok(code) => code,
        Err(fail) => {
            log.say(&fail.text);
            fail.exit
        }
    }
}

async fn start(home: Home, log: &Log) -> Done<i32> {
    let lock = place::take(&home.lock(Who::Guard), PATIENCE).await?;
    let mut guard = Guard {
        log: log.clone(),
        lock,
        registry: Registry::default(),
        seen: None,
        machines: BTreeMap::new(),
        kids: Kids::default(),
        since: pod_core::clock::rfc3339(SystemTime::now()),
        identity: super::spawn::identity(),
        home,
    };
    if guard.lock.is_none() {
        // A guard that became a newer program may have lost its place; its
        // children are still its own to reap.
        guard.reap_until_none().await;
        return Err(Fail::busy("a guard of this home runs already"));
    }
    listen::sweep(&guard.home.file("m"));
    let address = guard.home.address(Who::Guard);
    let made = Door::make(&address).and_then(|mut door| door.publish(&address).map(|()| door));
    let door = made.map_err(|e| Fail::config(format!("no local stream: {}", place::said(&e))))?;
    let _ = guard.home.write_record(Who::Guard, place::now_ms());
    log.say(&format!("starts, podssh {}", super::version()));
    Ok(guard.serve(door, &address).await)
}

/// One client of the guard: each of its requests, until it leaves.
async fn client(mut talk: Talk, asks: mpsc::Sender<Asked>) {
    while let Ok(Some(request)) = talk.next(Kind::Request).await {
        let (reply, answer) = oneshot::channel();
        if asks.send((request, reply)).await.is_err() {
            return;
        }
        let Ok(answer) = answer.await else { return };
        talk.reply(&answer).await;
    }
}

impl Guard {
    async fn serve(mut self, mut door: Door, address: &std::path::Path) -> i32 {
        let (asks, mut asked) = mpsc::channel::<Asked>(8);
        let mut look = tokio::time::interval(LOOK);
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut signals = crate::agent::serve::Stop::new();
        let mut child_ends = ChildEnds::new();
        loop {
            tokio::select! {
                got = door.accept() => if let Ok(stream) = got {
                    tokio::spawn(client(Talk::new(stream), asks.clone()));
                } else {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                },
                _ = look.tick() => {
                    self.look();
                    if !door.intact() {
                        if let Ok(mut new) = Door::make(address) {
                            if new.publish(address).is_ok() {
                                door = new;
                            }
                        }
                    }
                }
                () = child_ends.next() => self.look(),
                Some((request, reply)) = asked.recv() => {
                    let op = request["op"].as_str().unwrap_or_default().to_string();
                    let answer = match op.as_str() {
                        "stop" => self.stop().await,
                        _ => self.answer(&op, &request),
                    };
                    let ends = matches!(op.as_str(), "stop" | "renew") && answer["ends"] == true;
                    let _ = reply.send(answer);
                    if ends {
                        // The answer is written by the client's task.
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        drop(door);
                        return self.end(&op, &request);
                    }
                }
                _ = signals.next() => {
                    self.log.say("ends by a signal; the machines go on");
                    return 0;
                }
            }
        }
    }

    /// The end after `stop`, or as the older program: on Unix this process
    /// becomes the new one; elsewhere the asker starts it.
    fn end(mut self, op: &str, request: &Value) -> i32 {
        self.lock = None;
        #[cfg(unix)]
        if op == "renew" {
            let program = request["program"].as_str().unwrap_or_default();
            let e = super::spawn::become_guard(&self.home, program);
            self.log.say(&format!("could not become {program}: {}; it is started anew", place::said(&e)));
        }
        let _ = (op, request);
        0
    }

    fn answer(&mut self, op: &str, request: &Value) -> Value {
        match op {
            "status" => json!({"ok": true, "pid": std::process::id(), "version": super::version(),
                "since": self.since, "identity": self.identity}),
            "reload" => {
                self.look();
                json!({"ok": true})
            }
            "renew" if number(request, "takeover") != wire::TAKEOVER => {
                wire::no("unknown_version", "this guard has another version of the messages")
            }
            "renew" if request["identity"] == self.identity.as_str() => json!({"ok": true, "ends": false}),
            "renew" => {
                self.log.say("gives its place to the new program; the machines go on");
                json!({"ok": true, "ends": true})
            }
            "take_over" => self.take_over(request),
            _ => wire::no("unknown_op", &format!("no op {op:?}")),
        }
    }

    /// Ask for a new process of a machine, or how that goes. `asked_ms`: a
    /// process that got the name after it is what was asked for, also when
    /// another caller asked first.
    fn take_over(&mut self, request: &Value) -> Value {
        let name = request["name"].as_str().unwrap_or_default().to_string();
        let asked = number(request, "asked_ms");
        let state = |state: &str, text: &str| json!({"ok": true, "state": state, "text": text});
        self.look();
        let Some(machine) = self.registry.find(&name).map(|m| m.name.clone()) else {
            return wire::no("no_such_machine", "no such machine");
        };
        let who = Who::Machine(&machine);
        let held = self.home.held(who);
        let record = self.home.read_record(who).unwrap_or(Value::Null);
        if held && number(&record, "taken_ms") > asked {
            let why = place::read(&self.home.why(&machine)).ok().flatten().unwrap_or_default();
            return state("done", &why);
        }
        if self.home.off(&machine).exists() {
            return state("done", "it is stopped by itself");
        }
        let kids = &self.kids;
        let entry = self.machines.entry(machine.clone()).or_default();
        if let Some(Round { pid, ended, .. }) = &entry.round {
            match ended {
                Some((at, text)) if *at > asked => return state("failed", text),
                None if kids.has(*pid) => return state("running", ""),
                _ => {}
            }
        }
        // Another take-over, or the first start of the machine.
        if !held || place::is_held(&self.home.take_lock(&machine)) {
            return state("running", "");
        }
        match super::spawn::machine(&self.home, &machine, true) {
            Ok(child) => {
                let pid = self.kids.add(child);
                entry.round = Some(Round { pid, at: Instant::now(), ended: None });
                state("running", "")
            }
            Err(e) => state("failed", &format!("the new process did not start: {}", place::said(&e))),
        }
    }

    /// Read the registry again where its file is another one. A damaged one
    /// is said once, and what was read last stays in force.
    fn read_registry(&mut self) {
        let meta = std::fs::metadata(self.home.registry()).ok();
        let now = meta.and_then(|m| Some((m.modified().ok()?, m.len())));
        if now == self.seen && now.is_some() {
            return;
        }
        let first = self.seen.is_none();
        self.seen = now;
        match Registry::load(&self.home) {
            Ok(registry) => {
                let gone = |name: &str| !registry.machines.iter().any(|m| m.name == name);
                let mut old: Vec<String> = self.machines.keys().filter(|name| gone(name)).cloned().collect();
                if first {
                    old.extend(self.recorded().into_iter().filter(|name| gone(name)));
                }
                for name in old {
                    self.machines.remove(&name);
                    self.stop_removed(name);
                }
                self.registry = registry;
            }
            Err(fail) => self.log.say(&fail.text),
        }
    }

    /// The names of the records of machines that run: a machine may have
    /// been removed while no guard ran.
    fn recorded(&self) -> Vec<String> {
        let entries = std::fs::read_dir(self.home.file("m")).into_iter().flatten().flatten();
        let records = entries.filter(|e| e.path().extension().is_some_and(|x| x == "json"));
        let names = records.filter_map(|e| {
            let record: Value = serde_json::from_str(&place::read(&e.path()).ok()??).ok()?;
            record["name"].as_str().map(String::from)
        });
        names.filter(|name| self.home.held(Who::Machine(name))).collect()
    }

    fn stop_removed(&self, name: String) {
        let home = self.home.clone();
        if home.held(Who::Machine(&name)) {
            self.log.say(&format!("{name} was removed; its process is stopped"));
            tokio::spawn(async move {
                let _ = wire::ask(&home, Who::Machine(&name), &wire::request("stop", Value::Null), STOPS).await;
            });
        }
    }

    /// One look at each machine: what ended, what must be started.
    fn look(&mut self) {
        self.read_registry();
        for (pid, how) in self.kids.reap() {
            self.ended(pid, &how);
        }
        let names: Vec<String> = self.registry.machines.iter().map(|m| m.name.clone()).collect();
        for name in names {
            if !self.home.off(&name).exists() && !self.home.stopped().exists() {
                self.look_at(&name);
            }
        }
    }

    fn ended(&mut self, pid: u32, how: &str) {
        let (home, log) = (&self.home, &self.log);
        for (name, machine) in &mut self.machines {
            let taken = home.read_record(Who::Machine(name)).is_some_and(|r| number(&r, "pid") == u64::from(pid));
            // A new process that got the name is from then on the machine's.
            if let Some(round) = machine.round.as_ref().filter(|r| r.pid == pid && r.ended.is_none() && taken) {
                machine.own = Some((pid, round.at));
            }
            if let Some(round) = machine.round.as_mut().filter(|r| r.pid == pid && r.ended.is_none()) {
                let why = place::read(&home.why(name)).ok().flatten();
                let text = why.unwrap_or_else(|| format!("the new process ended with {how}"));
                if !taken {
                    log.say(&format!("{name}: the take-over failed: {text}"));
                }
                round.ended = Some((place::now_ms(), text));
            }
            if let Some((_, at)) = machine.own.take_if(|(own, _)| *own == pid) {
                if !home.held(Who::Machine(name)) {
                    log.say(&format!("{name}: its process {pid} ended with {how}"));
                    machine.failures = if at.elapsed() > GOOD { 1 } else { machine.failures + 1 };
                    machine.not_before = Some(Instant::now() + pause(machine.failures));
                }
            }
        }
    }

    fn look_at(&mut self, name: &str) {
        let machine = self.machines.entry(name.to_string()).or_default();
        if self.home.held(Who::Machine(name)) {
            machine.free_since = None;
            // A take-over that is done: the new process is the machine's, and
            // the next one asked for is another.
            if machine.round.as_ref().is_some_and(|r| r.ended.is_none()) {
                let has = self.home.read_record(Who::Machine(name)).map_or(0, |r| number(&r, "pid"));
                if let Some(round) = machine.round.take_if(|r| u64::from(r.pid) == has) {
                    machine.own = Some((round.pid, round.at));
                }
            }
            return;
        }
        let free = machine.free_since.get_or_insert_with(Instant::now).elapsed();
        // One that was just started, or that takes over from a dead one,
        // has the name soon.
        let starting = machine.own.is_some_and(|(pid, at)| self.kids.has(pid) && at.elapsed() < STARTS);
        let taking = place::is_held(&self.home.take_lock(name)) && free < STARTS;
        if starting || taking || machine.not_before.is_some_and(|at| Instant::now() < at) {
            return;
        }
        match super::spawn::machine(&self.home, name, false) {
            Ok(child) => machine.own = Some((self.kids.add(child), Instant::now())),
            Err(e) => {
                machine.failures += 1;
                machine.not_before = Some(Instant::now() + pause(machine.failures));
                self.log.say(&format!("{name}: no process could be started: {}", place::said(&e)));
            }
        }
    }

    /// Stop each machine, then this guard. A process that does not end by
    /// itself is ended, where it is surely the one that has the name.
    async fn stop(&mut self) -> Value {
        self.log.say("stops, with each machine");
        self.read_registry();
        let mut names = self.recorded();
        names.extend(self.registry.machines.iter().map(|m| m.name.clone()));
        names.sort();
        names.dedup();
        let left = stop_all(&self.home, &names, || self.kids.reap().len()).await;
        for (pid, _) in self.machines.values_mut().filter_map(|m| m.own.take()) {
            self.kids.kill(pid);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        self.kids.reap();
        if !left.is_empty() {
            self.log.say(&format!("did not end: {}", left.join(", ")));
        }
        json!({"ok": left.is_empty(), "ends": true, "left": left})
    }

    async fn reap_until_none(&mut self) {
        #[cfg(unix)]
        loop {
            self.kids.reap();
            // SAFETY: a wait that does not block; ECHILD says that none is left.
            if unsafe { libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) } < 0 {
                return;
            }
            tokio::time::sleep(LOOK).await;
        }
    }
}

/// Ask each of `names` to stop, all at once, and wait until each process has
/// ended, not only let go of its name; the names that are left. `reap` is called while it waits.
pub async fn stop_all(home: &Home, names: &[String], mut reap: impl FnMut() -> usize) -> Vec<String> {
    let request = wire::request("stop", Value::Null);
    let held = names.iter().filter(|name| home.held(Who::Machine(name)));
    let mut left: Vec<(String, Value)> =
        held.map(|name| (name.clone(), home.read_record(Who::Machine(name)).unwrap_or(Value::Null))).collect();
    let asks = left.iter().map(|(name, _)| wire::ask(home, Who::Machine(name), &request, Duration::from_secs(2)));
    let _ = futures_util::future::join_all(asks).await;
    let (until, mut forced) = (Instant::now() + STOPS, false);
    loop {
        reap();
        left.retain(|(name, record)| home.held(Who::Machine(name)) || super::process::lives(record));
        if left.is_empty() || (forced && Instant::now() > until + Duration::from_secs(2)) {
            return left.into_iter().map(|(name, _)| name).collect();
        }
        if !forced && Instant::now() > until {
            forced = true;
            for (_, record) in &left {
                super::process::end_recorded(record);
            }
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

/// Wakes at the end of a child, where the system says it.
struct ChildEnds {
    #[cfg(unix)]
    signal: Option<tokio::signal::unix::Signal>,
}

impl ChildEnds {
    fn new() -> ChildEnds {
        ChildEnds {
            #[cfg(unix)]
            signal: tokio::signal::unix::signal(tokio::signal::unix::SignalKind::child()).ok(),
        }
    }

    async fn next(&mut self) {
        #[cfg(unix)]
        if let Some(signal) = &mut self.signal {
            if signal.recv().await.is_some() {
                return;
            }
        }
        std::future::pending::<()>().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pause_grows_and_has_an_end() {
        let ms: Vec<u128> = [0, 1, 2, 3, 5, 12, 13, 5000].into_iter().map(|n| pause(n).as_millis()).collect();
        assert_eq!(ms, [0, 200, 800, 1800, 5000, 28_800, 30_000, 30_000]);
    }
}
