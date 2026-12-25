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

/// A stream to the process of the machine `name`, waiting while that process
/// starts or changes, at most `bound`. A home where nobody watches gets its
/// guard back; one that was stopped stays so.
pub async fn reach(home: &Home, name: &str, bound: Duration) -> Done<Talk> {
    let registry = Registry::load(home)?;
    let name = registry.find(name).ok_or_else(|| Fail::no_machine(name))?.name.clone();
    let who = Who::Machine(&name);
    let (address, until) = (home.address(who), Instant::now() + bound);
    let mut looked = false;
    loop {
        if let Ok(Ok(talk)) = tokio::time::timeout_at(until, Talk::connect(&address)).await {
            // The machine may live on with no guard: it is started beside.
            return Ok(talk);
        }
        if home.stopped().exists() || home.off(&name).exists() {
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

/// The address of the machine `name` of the home at `dir`, once its process
/// takes a client; none where the home has no such machine.
pub fn address(dir: &std::path::Path, name: &str, bound: Duration) -> Option<Done<String>> {
    let home = Home::open(dir, false).ok()?;
    let machine = Registry::load(&home).ok()?.find(name)?.name.clone();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    let runtime = match runtime {
        Ok(runtime) => runtime,
        Err(e) => return Some(Err(Fail::internal(place::said(&e)))),
    };
    let reached = runtime.block_on(reach(&home, &machine, bound));
    Some(reached.map(|_| home.address(Who::Machine(&machine)).to_string_lossy().into_owned()))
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

/// Tell the guard that the registry changed; whether it runs. Where it died
/// and the machines live on, it is started again.
pub async fn tell_guard(home: &Home, names: &[String]) -> Done<bool> {
    if !home.runs(names.iter().map(String::as_str)) {
        return Ok(false);
    }
    if !home.stopped().exists() {
        ensure_guard(home).await?;
    }
    let asked = wire::ask(home, Who::Guard, &wire::request("reload", Value::Null), Duration::from_secs(5)).await;
    Ok(asked.is_ok_and(|a| wire::yes(&a)))
}

/// Stop the guard and each machine; whether anything ran.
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
    let mut left = stop_all(home, names, || 0).await;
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

/// How the take-over of one machine went.
pub struct Took {
    pub name: String,
    pub ok: bool,
    pub text: String,
}

/// Replace the guard and each machine's process by this program. The
/// machines take over beside each other; the dial places of the home keep
/// it to four connections at a time.
pub async fn restart(home: &Home, registry: &Registry) -> Done<Vec<Took>> {
    let asked_ms = place::now_ms();
    renew_guard(home).await?;
    let longest = registry.machines.iter().map(|m| m.settings.dial_limit_s).max().unwrap_or(0).max(240);
    let bound = Duration::from_secs(longest.saturating_mul(4));
    let all = registry.machines.iter().map(|m| take_over(home, &m.name, asked_ms, bound));
    Ok(futures_util::future::join_all(all).await)
}

async fn take_over(home: &Home, name: &str, asked_ms: u64, bound: Duration) -> Took {
    let request = wire::request("take_over", json!({"name": name, "asked_ms": asked_ms}));
    let until = Instant::now() + bound;
    let took = |ok: bool, text: &str| Took { name: name.to_string(), ok, text: text.to_string() };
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
