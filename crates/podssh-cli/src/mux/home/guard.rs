//! The guard of a home, `podssh mux guard --home DIR`: it starts the process
//! that holds the machines, or one for each machine where the home says so,
//! and starts it again when it ended. It holds no connection, so nothing is
//! lost when it dies: the machines go on, and whoever finds no guard starts
//! one. A new guard finds what runs by the locks of the names, never by a
//! number that a record names, and hears of its end by the end of a stream.
//! The guard's own lock makes it the only one. At rest it does nothing.

use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime};

use pod_core::lock::FileLock;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use super::answer::{Done, Fail};
use super::deleted::Kept;
use super::kids::Kids;
use super::listen::{self, Door};
use super::log::Log;
use super::place::{self, Home, Who, PATIENCE};
use super::registry::Registry;
use super::slots::pause;
use super::wire::{self, number, Talk};
use crate::mux::frame::Kind;

/// The next look while a process starts or is waited for ...
const SOON: Duration = Duration::from_millis(500);
/// ... and at rest, for what no event told.
const REST: Duration = Duration::from_secs(60);
/// A run that lasted this long was a good one: the next pause is short again.
const GOOD: Duration = Duration::from_secs(10);
/// How long a new process may take until it has its name, and a take-over
/// whose old process is gone.
const STARTS: Duration = Duration::from_secs(10);
/// How long the processes have for their own end at a stop.
const STOPS: Duration = Duration::from_secs(8);

/// The process of one machine by its name, or that of all.
type Unit = Option<String>;

/// One process as the guard sees it.
#[derive(Default)]
struct Watched {
    /// The process that the guard started last, and when.
    own: Option<(u32, Instant)>,
    failures: u32,
    not_before: Option<Instant>,
    /// Since when nobody has the name.
    free_since: Option<Instant>,
    /// A stream to it is held, whose end tells of its end.
    stream: bool,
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
    units: BTreeMap<Unit, Watched>,
    kids: Kids,
    /// The unit whose stream ended.
    ends: mpsc::Sender<Unit>,
    since: String,
    identity: String,
}

fn shown(unit: &Unit) -> String {
    unit.as_ref().map_or_else(|| "the process of the machines".to_string(), |name| format!("the process of {name}"))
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
    let (ends, ended) = mpsc::channel(8);
    let mut guard = Guard {
        log: log.clone(),
        lock,
        registry: Registry::default(),
        units: BTreeMap::new(),
        kids: Kids::default(),
        ends,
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
    if guard.home.stopped().try_exists().map_err(|e| Fail::config(place::said(&e)))? {
        return Err(Fail::not_running("this home was stopped before the guard started"));
    }
    // The record says that this guard serves: that of the one before goes.
    place::remove(&guard.home.record(Who::Guard));
    listen::sweep(&guard.home.file("m"));
    let address = guard.home.address(Who::Guard);
    let made = Door::make(&address).and_then(|mut door| door.publish(&address).map(|()| door));
    let door = made.map_err(|e| {
        let fail = Fail::no_stream(&e);
        // Who started it says why; kept while the lock is held.
        guard.home.keep_failure(Who::Guard, &fail);
        fail
    })?;
    let _ = guard.home.write_record(Who::Guard, place::now_ms());
    log.say(&format!("starts, podssh {}", super::version()));
    guard.read_registry();
    Ok(guard.serve(door, &address, ended).await)
}

/// One client of the guard: each of its requests, until it leaves. The
/// process of the machines only holds its stream (`watch`).
async fn client(mut talk: Talk, asks: mpsc::Sender<Asked>) {
    while let Ok(Some(request)) = talk.next(Kind::Request).await {
        if request["op"] == "watch" {
            continue;
        }
        let (reply, answer) = oneshot::channel();
        if asks.send((request, reply)).await.is_err() {
            return;
        }
        let Ok(answer) = answer.await else { return };
        talk.reply(&answer).await;
    }
}

impl Guard {
    async fn serve(mut self, mut door: Door, address: &std::path::Path, mut ended: mpsc::Receiver<Unit>) -> i32 {
        let (asks, mut asked) = mpsc::channel::<Asked>(8);
        let mut signals = crate::agent::serve::Stop::new();
        let mut child_ends = ChildEnds::new();
        let mut next = self.look();
        let kept = Kept::of(&self.home.dir);
        let deleted = kept.deleted();
        tokio::pin!(deleted);
        loop {
            tokio::select! {
                // Each process of the home sees it by itself.
                () = &mut deleted => return 0,
                got = door.accept() => {
                    if let Ok(stream) = got {
                        tokio::spawn(client(Talk::new(stream), asks.clone()));
                    } else {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                    continue;
                }
                () = tokio::time::sleep(next) => if !door.intact() && self.home.dir.is_dir() {
                    if let Ok(mut new) = Door::make(address) {
                        if new.publish(address).is_ok() {
                            door = new;
                        }
                    }
                },
                () = child_ends.next() => {}
                Some(unit) = ended.recv() => if let Some(watched) = self.units.get_mut(&unit) {
                    watched.stream = false;
                },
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
            next = self.look();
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
                self.read_registry();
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

    /// Ask for a new process in the place of one, or how that goes.
    /// `asked_ms`: a process that got the name after it is what was asked
    /// for, also when another caller asked first.
    fn take_over(&mut self, request: &Value) -> Value {
        let unit: Unit = request["name"].as_str().map(String::from);
        let asked = number(request, "asked_ms");
        let state = |state: &str, text: &str| json!({"ok": true, "state": state, "text": text});
        self.look();
        let who = Who::of(unit.as_deref());
        let held = self.home.held(who);
        let record = self.home.read_record(who).unwrap_or(Value::Null);
        if held && number(&record, "taken_ms") > asked {
            let why = place::read(&self.home.why(who)).ok().flatten().unwrap_or_default();
            return state("done", &why);
        }
        let kids = &self.kids;
        let Some(entry) = self.units.get_mut(&unit) else { return state("done", "it is not wanted any more") };
        if let Some(Round { pid, ended, .. }) = &entry.round {
            match ended {
                Some((at, text)) if *at > asked => return state("failed", text),
                None if kids.has(*pid) => return state("running", ""),
                _ => {}
            }
        }
        // Another take-over, or a first start.
        if !held || place::is_held(&self.home.take_lock(who)) {
            return state("running", "");
        }
        match super::spawn::machines(&self.home, unit.as_deref(), true) {
            Ok(child) => {
                let pid = self.kids.add(child);
                entry.round = Some(Round { pid, at: Instant::now(), ended: None });
                state("running", "")
            }
            Err(e) => state("failed", &format!("the new process did not start: {}", place::said(&e))),
        }
    }

    /// Read the registry: which processes this home should have. One that
    /// runs and is not wanted, as the home changed its shape or lost a
    /// machine, is stopped. With a damaged file nothing changes.
    fn read_registry(&mut self) {
        match Registry::load(&self.home) {
            Ok(registry) => {
                let wanted = registry.units(&self.home);
                for unit in self.running().into_iter().filter(|unit| !wanted.contains(unit)) {
                    self.log.say(&format!("{} is not wanted any more; it is stopped", shown(&unit)));
                    let home = self.home.clone();
                    tokio::spawn(async move {
                        let stop = wire::request("stop", json!({"unwanted": true}));
                        let _ = wire::ask(&home, Who::of(unit.as_deref()), &stop, STOPS).await;
                    });
                }
                self.units.retain(|unit, _| wanted.contains(unit));
                for unit in wanted {
                    self.units.entry(unit).or_default();
                }
                self.registry = registry;
            }
            Err(fail) => self.log.say(&fail.text),
        }
    }

    /// Each process of this home that runs, by the locks beside the records.
    fn running(&self) -> Vec<Unit> {
        let entries = std::fs::read_dir(self.home.file("m")).into_iter().flatten().flatten();
        let records = entries.filter(|e| e.path().extension().is_some_and(|x| x == "json"));
        let units = records.filter_map(|e| {
            let record: Value = serde_json::from_str(&place::read(&e.path()).ok()??).ok()?;
            Some(record["name"].as_str().map(String::from))
        });
        units.filter(|unit| self.home.held(Who::of(unit.as_deref()))).collect()
    }

    /// One look at each process: what ended, what must be started; and when
    /// to look again.
    fn look(&mut self) -> Duration {
        for (pid, how) in self.kids.reap() {
            self.ended(pid, &how);
        }
        if self.home.stopped().exists() {
            return REST;
        }
        let units: Vec<Unit> = self.units.keys().cloned().collect();
        units.iter().map(|unit| self.look_at(unit)).min().unwrap_or(REST)
    }

    fn ended(&mut self, pid: u32, how: &str) {
        let (home, log) = (&self.home, &self.log);
        for (unit, watched) in &mut self.units {
            let who = Who::of(unit.as_deref());
            let taken = home.read_record(who).is_some_and(|r| number(&r, "pid") == u64::from(pid));
            // A new process that got the name is from then on the one.
            if let Some(round) = watched.round.as_ref().filter(|r| r.pid == pid && r.ended.is_none() && taken) {
                watched.own = Some((pid, round.at));
            }
            if let Some(round) = watched.round.as_mut().filter(|r| r.pid == pid && r.ended.is_none()) {
                let why = place::read(&home.why(who)).ok().flatten();
                let text = why.unwrap_or_else(|| format!("the new process ended with {how}"));
                if !taken {
                    log.say(&format!("{}: the take-over failed: {text}", shown(unit)));
                }
                round.ended = Some((place::now_ms(), text));
            }
            if let Some((_, at)) = watched.own.take_if(|(own, _)| *own == pid) {
                if !home.held(who) {
                    log.say(&format!("{} ({pid}) ended with {how}", shown(unit)));
                    watched.failures = if at.elapsed() > GOOD { 1 } else { watched.failures + 1 };
                    watched.not_before = Some(Instant::now() + pause(watched.failures));
                }
            }
        }
    }

    fn look_at(&mut self, unit: &Unit) -> Duration {
        let who = Who::of(unit.as_deref());
        let Some(watched) = self.units.get_mut(unit) else { return REST };
        if self.home.held(who) {
            watched.free_since = None;
            if !std::mem::replace(&mut watched.stream, true) {
                tokio::spawn(until_end(self.home.clone(), unit.clone(), self.ends.clone()));
            }
            if watched.round.as_ref().is_some_and(|r| r.ended.is_none()) {
                // A take-over that is done: the new process is the one, and
                // the next one asked for is another.
                let has = self.home.read_record(who).map_or(0, |r| number(&r, "pid"));
                if let Some(round) = watched.round.take_if(|r| u64::from(r.pid) == has) {
                    watched.own = Some((round.pid, round.at));
                }
            }
            return REST;
        }
        let free = watched.free_since.get_or_insert_with(Instant::now).elapsed();
        // One that was just started, or that takes over from a dead one,
        // has the name soon.
        let starting = watched.own.is_some_and(|(pid, at)| self.kids.has(pid) && at.elapsed() < STARTS);
        let taking = place::is_held(&self.home.take_lock(who)) && free < STARTS;
        if starting || taking {
            return SOON;
        }
        if let Some(left) = watched.not_before.and_then(|at| at.checked_duration_since(Instant::now())) {
            return left + Duration::from_millis(1);
        }
        match super::spawn::machines(&self.home, unit.as_deref(), false) {
            Ok(child) => watched.own = Some((self.kids.add(child), Instant::now())),
            Err(e) => {
                watched.failures += 1;
                watched.not_before = Some(Instant::now() + pause(watched.failures));
                self.log.say(&format!("{} could not be started: {}", shown(unit), place::said(&e)));
            }
        }
        SOON
    }

    /// Stop each process, then this guard. One that does not end by itself is
    /// ended, where it is surely the one that has the name.
    async fn stop(&mut self) -> Value {
        self.log.say("stops, with the machines");
        let left = stop_all(&self.home, &self.running(), || self.kids.reap().len()).await;
        for (pid, _) in self.units.values_mut().filter_map(|w| w.own.take()) {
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
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}

/// Hold a stream to the process of `unit` until it ends, then tell `ends`.
async fn until_end(home: Home, unit: Unit, ends: mpsc::Sender<Unit>) {
    let who = Who::of(unit.as_deref());
    if let Ok(mut talk) = Talk::connect(&home.address(who)).await {
        if talk.send(Kind::Request, &wire::request("watch", Value::Null)).await.is_ok() {
            let _ = talk.next(Kind::Reply).await;
        }
    }
    // One that has its lock and no address yet is asked again a little later;
    // one that ended has let go of its lock by then.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let _ = ends.send(unit).await;
}

/// Ask each of `units` to stop, all at once, and wait until each process has
/// ended, not only let go of its name; the ones that are left. `reap` is
/// called while it waits.
pub async fn stop_all(home: &Home, units: &[Option<String>], mut reap: impl FnMut() -> usize) -> Vec<String> {
    let request = wire::request("stop", Value::Null);
    let who = |unit: &'_ Unit| -> bool { home.held(Who::of(unit.as_deref())) };
    let held = units.iter().filter(|unit| who(unit));
    let mut left: Vec<(Unit, Value)> =
        held.map(|unit| (unit.clone(), home.read_record(Who::of(unit.as_deref())).unwrap_or(Value::Null))).collect();
    let asks = left.iter().map(|(unit, _)| wire::ask(home, Who::of(unit.as_deref()), &request, Duration::from_secs(2)));
    let _ = futures_util::future::join_all(asks).await;
    let (until, mut forced) = (Instant::now() + STOPS, false);
    loop {
        reap();
        left.retain(|(unit, record)| who(unit) || super::process::lives(record));
        if left.is_empty() || (forced && Instant::now() > until + Duration::from_secs(2)) {
            return left.iter().map(|(unit, _)| shown(unit)).collect();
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
