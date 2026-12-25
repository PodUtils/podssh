//! The calls of a program from outside: is there a guard, start one; reach
//! a machine's process, also while one takes over from another; stop all.

use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::Instant;

use super::answer::{Done, Fail};
use super::guard::stop_all;
use super::log::Log;
use super::place::{self, Home, Who};
use super::registry::Registry;
use super::wire::{self, Talk};
use crate::mux::frame::{self, Kind};

/// How long a process has to read the registry again.
const ASK: Duration = Duration::from_secs(10);
/// How long a guard has for its start.
const GUARD_STARTS: Duration = Duration::from_secs(30);
const STEP: Duration = Duration::from_millis(25);

/// See that a guard runs; whether this call started it. Two calls at once
/// start one.
pub async fn ensure_guard(home: &Home) -> Done<bool> {
    if home.held(Who::Guard) {
        return Ok(false);
    }
    crate::pipe::listen::allowed().map_err(|refusal| Fail::config(refusal.message))?;
    let until = Instant::now() + GUARD_STARTS;
    loop {
        let own = home.clone();
        let started = tokio::task::spawn_blocking(move || super::spawn::guard_once(&own)).await;
        let started = started.map_err(|e| Fail::internal(format!("the start of the guard: {e}")))?;
        let started = started.map_err(|e| Fail::internal(format!("the guard did not start: {}", place::said(&e))))?;
        if home.held(Who::Guard) {
            return Ok(started.is_some());
        }
        if started.is_some() || Instant::now() > until {
            let log = Log::of(home, "");
            return Err(Fail::internal(format!("the guard did not start; {} says why", log.path().display())));
        }
        tokio::time::sleep(STEP).await;
    }
}

/// A stream for the machine `name`, on which each request is now for it,
/// waiting while its process starts or changes, at most `bound`. A process
/// that is only slow is waited for: whoever holds the lock is the one, and
/// nobody starts a second. A home where nobody watches gets its guard back;
/// one that was stopped stays so.
pub async fn reach(home: &Home, name: &str, bound: Duration) -> Done<Talk> {
    let registry = Registry::load(home)?;
    let name = registry.find(name).ok_or_else(|| Fail::no_machine(name))?.name.clone();
    let (address, until) = (home.address(registry.who(&name)), Instant::now() + bound);
    let mut looked = false;
    loop {
        let off = home.off(&name).exists();
        if !off {
            if let Ok(Ok(mut talk)) = tokio::time::timeout_at(until, Talk::connect(&address)).await {
                if talk.send(Kind::Request, &machine(&name)).await.is_ok() {
                    return Ok(talk);
                }
            }
        }
        if off || home.stopped().exists() {
            return Err(Fail::not_running(format!("{name} was stopped; podssh mux start starts it")));
        }
        if !looked {
            ensure_guard(home).await?;
            looked = true;
        }
        if Instant::now() >= until {
            return Err(Fail::busy(format!("the process of {name} does not take a client")));
        }
        tokio::time::sleep(STEP).await;
    }
}

/// The first message of a stream: which machine the next ones are for.
fn machine(name: &str) -> Value {
    wire::request("machine", json!({"name": name}))
}

/// Where the machine `name` of the home at `dir` is served, once its process
/// takes a client, and the bytes that a client sends first; none where the
/// home has no such machine.
pub fn address(dir: &std::path::Path, name: &str, bound: Duration) -> Option<Done<(String, Vec<u8>)>> {
    let home = Home::open(dir, false).ok()?;
    let registry = Registry::load(&home).ok()?;
    let name = registry.find(name)?.name.clone();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    let runtime = match runtime {
        Ok(runtime) => runtime,
        Err(e) => return Some(Err(Fail::internal(place::said(&e)))),
    };
    let reached = runtime.block_on(reach(&home, &name, bound));
    let first = frame::encode(Kind::Request, machine(&name).to_string().as_bytes());
    Some(reached.map(|_| (home.address(registry.who(&name)).to_string_lossy().into_owned(), first)))
}

/// One request that may be asked twice, such as a question: asked again
/// where the process ended before its answer.
pub async fn request(home: &Home, name: &str, request: &Value, bound: Duration) -> Done<Value> {
    let until = Instant::now() + bound;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        let mut talk = reach(home, name, left).await?;
        match tokio::time::timeout_at(until, talk.ask(request)).await {
            Ok(Ok(answer)) => return Ok(answer),
            Ok(Err(_)) if Instant::now() < until => tokio::time::sleep(STEP).await,
            _ => return Err(Fail::busy(format!("the process of {name} gave no answer"))),
        }
    }
}

/// Tell the home that the registry changed; whether anything of it runs.
/// Where the guard died and the machines live on, it is started again.
pub async fn tell(home: &Home, registry: &Registry) -> Done<bool> {
    if !home.runs(registry.names().iter().map(String::as_str)) {
        return Ok(false);
    }
    if !home.stopped().exists() {
        ensure_guard(home).await?;
    }
    let reload = wire::request("reload", Value::Null);
    let guard = wire::ask(home, Who::Guard, &reload, ASK).await.is_ok_and(|a| wire::yes(&a));
    let units = registry.units(home);
    let running = units.iter().map(|unit| Who::of(unit.as_deref())).filter(|who| home.held(*who));
    let asks = futures_util::future::join_all(running.map(|who| wire::ask(home, who, &reload, ASK))).await;
    let told = asks.iter().all(|a| a.as_ref().is_ok_and(wire::yes));
    if !told {
        return Err(Fail::busy("the change is kept, and a process of the home did not take it yet"));
    }
    Ok(guard || !asks.is_empty())
}

/// Each process that this home can have: that of all, and those of `names`.
fn each(names: &[String]) -> Vec<Option<String>> {
    std::iter::once(None).chain(names.iter().cloned().map(Some)).collect()
}

/// Stop the guard and each process; whether anything ran.
pub async fn stop(home: &Home, names: &[String]) -> Done<bool> {
    // The mark first, so that nobody starts a guard in the middle.
    place::replace(&home.stopped(), b"podssh mux start removes this\n")
        .map_err(|e| Fail::config(format!("{}: {}", home.stopped().display(), place::said(&e))))?;
    let ran = home.runs(names.iter().map(String::as_str));
    let guard = home.read_record(Who::Guard).filter(|_| home.held(Who::Guard));
    if home.held(Who::Guard) {
        // It reaps what it started, so it is the one that stops it.
        let _ = wire::ask(home, Who::Guard, &wire::request("stop", Value::Null), Duration::from_secs(25)).await;
    }
    let mut left = stop_all(home, &each(names), || 0).await;
    let until = Instant::now() + Duration::from_secs(3);
    let ends = || !home.held(Who::Guard) && !guard.as_ref().is_some_and(super::process::lives);
    while !ends() && Instant::now() < until {
        tokio::time::sleep(STEP).await;
    }
    if home.held(Who::Guard) {
        let ended = home.read_record(Who::Guard).is_some_and(|record| super::process::end_recorded(&record));
        tokio::time::sleep(Duration::from_millis(200)).await;
        if !ended || home.held(Who::Guard) {
            left.push("the guard".into());
        }
    }
    if left.is_empty() {
        Ok(ran)
    } else {
        Err(Fail::busy(format!("still runs: {}", left.join(", "))))
    }
}

/// How the take-over from one process went.
pub struct Took {
    /// The machine, where it has a process of its own.
    pub name: Option<String>,
    pub ok: bool,
    pub text: String,
}

/// Replace the guard and each process of the machines by this program; the
/// dial places of the home keep it to four new connections at a time.
pub async fn restart(home: &Home, registry: &Registry) -> Done<Vec<Took>> {
    let asked_ms = place::now_ms();
    renew_guard(home).await?;
    let all = registry.units(home).into_iter().map(|unit| take_over(home, unit, asked_ms));
    Ok(futures_util::future::join_all(all).await)
}

async fn take_over(home: &Home, unit: Option<String>, asked_ms: u64) -> Took {
    let request = wire::request("take_over", json!({"name": unit, "asked_ms": asked_ms}));
    // The new process has its own limit, which is shorter.
    let until = Instant::now() + Duration::from_secs(2400);
    let took = |ok: bool, text: &str| Took { name: unit.clone(), ok, text: text.to_string() };
    loop {
        // The guard itself may be replaced by a second call just now.
        if let Ok(answer) = wire::ask(home, Who::Guard, &request, Duration::from_secs(5)).await {
            let text = answer["text"].as_str().or_else(|| answer["error"].as_str()).unwrap_or_default();
            match answer["state"].as_str() {
                Some("done") => return took(true, text),
                Some("running") => {}
                _ => return took(false, text),
            }
        } else if let Err(fail) = ensure_guard(home).await {
            return took(false, &fail.text);
        }
        if Instant::now() > until {
            return took(false, "the new process did not take over in time");
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}

/// See that the guard is this program.
async fn renew_guard(home: &Home) -> Done<()> {
    if ensure_guard(home).await? {
        return Ok(());
    }
    let program = std::env::current_exe().map_err(|e| Fail::internal(place::said(&e)))?;
    let identity = super::spawn::identity();
    let request = wire::request("renew", json!({"program": program, "identity": identity}));
    let until = Instant::now() + GUARD_STARTS;
    loop {
        match wire::ask(home, Who::Guard, &request, Duration::from_secs(5)).await {
            Ok(answer) if wire::yes(&answer) && answer["ends"] == false => return Ok(()),
            Ok(answer) if wire::yes(&answer) || wire::unknown(&answer) => {
                if wire::unknown(&answer) {
                    // An older one that knows no change of its program: the
                    // machines live without it.
                    if let Some(record) = home.read_record(Who::Guard) {
                        super::process::end_recorded(&record);
                    }
                }
            }
            _ => {}
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
        ensure_guard(home).await?;
        if Instant::now() > until {
            return Err(Fail::busy("the guard does not answer; podssh mux stop --all, then start --all, replaces it"));
        }
    }
}
