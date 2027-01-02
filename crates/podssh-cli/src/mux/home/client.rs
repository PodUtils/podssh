//! The calls of a program from outside: is there a guard, start one; reach
//! a machine's process, also while one takes over from another; stop all.

use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::Instant;

use super::answer::{Done, Fail};
use super::guard::stop_all;
use super::lifetime::Life;
use super::log::Log;
use super::place::{self, Home, Who};
use super::registry::Registry;
use super::wire::{self, Talk};
use crate::mux::frame::Kind;

/// How long a process has to read the registry again.
const ASK: Duration = Duration::from_secs(10);
/// How long a guard has for its start.
const GUARD_STARTS: Duration = Duration::from_secs(30);
const STEP: Duration = Duration::from_millis(25);
/// How often a client that waits for a process sees whether a guard runs.
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// See that a guard runs; whether this call started it. Two calls at once
/// start one. No client starts a mux in another way, so `--no-start` holds
/// here.
pub async fn ensure_guard(home: &Home) -> Done<bool> {
    if home.guard_serves() {
        return Ok(false);
    }
    if !home.may_start() {
        let text = "no mux runs in this home, and --no-start starts none; podssh mux start starts it";
        return Err(Fail::not_running(text));
    }
    crate::pipe::listen::allowed().map_err(|refusal| Fail::config(refusal.message))?;
    let until = Instant::now() + GUARD_STARTS;
    loop {
        // The last guard can publish the stop after reach checked it,
        // while this client waits for the guard lock.
        if home.stopped().exists() {
            return Err(Fail::not_running("the home was stopped"));
        }
        // One that has the lock is starting; its start is not over yet.
        if home.held(Who::Guard) && Instant::now() < until {
            if home.guard_serves() {
                return Ok(false);
            }
            tokio::time::sleep(STEP).await;
            continue;
        }
        let own = home.clone();
        let started = tokio::task::spawn_blocking(move || super::spawn::guard_once(&own)).await;
        let started = started.map_err(|e| Fail::internal(format!("the start of the guard: {e}")))?;
        let started = started.map_err(|e| Fail::internal(format!("the guard did not start: {}", place::said(&e))))?;
        if home.guard_serves() {
            return Ok(started.is_some());
        }
        if home.stopped().exists() {
            return Err(Fail::not_running("the home was stopped"));
        }
        // Another one can be starting: the loop waits for it.
        if (started.is_some() && !home.held(Who::Guard)) || Instant::now() > until {
            if let Some(fail) = home.failure(Who::Guard) {
                return Err(Fail { text: format!("the guard did not start: {}", fail.text), ..fail });
            }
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
    let entry = registry.find(name).ok_or_else(|| Fail::no_machine(name))?;
    if home.revision.is_some_and(|revision| revision != entry.revision || name != entry.name) {
        return Err(Fail::not_running("the machine was replaced"));
    }
    let name = entry.name.clone();
    let (address, until) = (home.address(registry.who(&name)), Instant::now() + bound);
    let mut look = Instant::now();
    loop {
        let off = home.off(&name).exists();
        if !off {
            match tokio::time::timeout_at(until, Talk::connect(&address)).await {
                Ok(Ok(mut talk)) => {
                    if talk.send(Kind::Request, &machine(&name, entry.revision)).await.is_ok() {
                        return Ok(talk);
                    }
                }
                // Another user has the name: no wait helps.
                Ok(Err(e)) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                    return Err(Fail::foreign(place::said(&e)));
                }
                _ => {}
            }
        }
        if off || home.stopped().exists() {
            return Err(Fail::not_running(format!("{name} was stopped; podssh mux start starts it")));
        }
        // Again and again: a guard that was killed just now can still look
        // alive at the first look.
        if Instant::now() >= look {
            // A machine whose time is over, or that is locked, is no reason to
            // start its home and dial it.
            Fail::in_time(entry.settings.valid_until)?;
            if let Some(why) = entry.locked().filter(|_| !home.held(Who::Guard)) {
                return Err(Fail::locked(&why));
            }
            // Without a guard, a process that lives serves in a moment.
            if home.may_start() || !(home.held(Who::Guard) || home.held(registry.who(&name))) {
                ensure_guard(home).await?;
            }
            look = Instant::now() + LOOK_AGAIN;
        }
        if Instant::now() >= until {
            return Err(Fail::busy(format!("the process of {name} does not take a client")));
        }
        tokio::time::sleep(STEP).await;
    }
}

/// The first message of a stream: which machine the next ones are for.
fn machine(name: &str, revision: u64) -> Value {
    wire::request("machine", json!({"name": name, "revision": revision}))
}

/// The last words before a client gives its stream to a program that speaks
/// SSH: this process takes it, or why not. An older process ends the stream.
pub async fn taken(
    stream: Box<dyn wire::Duplex>,
    name: &str,
    within: Option<Duration>,
    bound: Duration,
) -> Done<Option<Talk>> {
    let mut talk = Talk::new(stream);
    match tokio::time::timeout(bound, talk.ask(&machine_acked(name, within))).await {
        Ok(Ok(answer)) if wire::yes(&answer) => Ok(Some(talk)),
        Ok(Ok(answer)) => Err(refused(&answer)),
        Ok(Err(_)) => Ok(None),
        Err(_) => Err(Fail::busy(format!("the process of {name} gives no answer"))),
    }
}

/// [`machine`], with an answer to it, for a client whose commands wait
/// `within` for a session.
fn machine_acked(name: &str, within: Option<Duration>) -> Value {
    wire::request("machine", json!({"name": name, "ack": true, "within": within.map(|within| within.as_secs())}))
}

/// A refusal of a process of the home, as it is said here.
fn refused(answer: &Value) -> Fail {
    let body = answer.to_string();
    let code = i32::try_from(answer["code"].as_i64().unwrap_or(70)).unwrap_or(70);
    match crate::mux::frame::refusal(body.as_bytes()) {
        Some(why) => Fail::said(&why, code),
        None => Fail::busy(answer["error"].as_str().unwrap_or("the process of the machine refused").to_string()),
    }
}

/// A stream to the machine `name` for a client that speaks SSH and starts no
/// runtime: `None` where the process is not there or ended just now, so that
/// the caller waits for one with [`reach`]. `bound`: how long a process that
/// is there may take for its word.
#[cfg(unix)]
pub fn stream_now(
    home: &Home,
    name: &str,
    within: Option<Duration>,
    bound: Duration,
) -> Done<Option<std::os::unix::net::UnixStream>> {
    use std::io::{Read, Write};
    let registry = Registry::load(home)?;
    if home.off(name).exists() {
        return Ok(None);
    }
    let address = home.address(registry.who(name));
    let Some(Ok(mut stream)) = address.to_str().map(crate::mux::unix_sock::connect_now) else { return Ok(None) };
    let mut request = machine_acked(name, within);
    request["revision"] = json!(home.revision);
    let request = crate::mux::frame::encode(Kind::Request, request.to_string().as_bytes());
    let _ = stream.set_read_timeout(Some(bound));
    let mut read = || -> std::io::Result<Option<(Kind, Vec<u8>)>> {
        stream.write_all(&request)?;
        let (mut got, mut piece) = (Vec::new(), [0; 512]);
        loop {
            if let Some(frame) = crate::mux::frame::take(&mut got)? {
                return Ok(Some(frame));
            }
            match stream.read(&mut piece)? {
                0 => return Ok(None),
                n => got.extend_from_slice(&piece[..n]),
            }
        }
    };
    match read() {
        Ok(Some((Kind::Reply, body))) => {
            let answer: Value = serde_json::from_slice(&body).unwrap_or_default();
            if !wire::yes(&answer) {
                return Err(refused(&answer));
            }
            let _ = stream.set_read_timeout(None);
            Ok(Some(stream))
        }
        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
            Err(Fail::busy(format!("the process of {name} is there and gave no answer within {} s", bound.as_secs())))
        }
        _ => Ok(None),
    }
}

/// An error where nothing of the home runs, for who starts nothing.
pub fn must_run(home: &Home) -> Done<()> {
    let registry = Registry::load(home)?;
    match home.runs(registry.names().iter().map(String::as_str)) {
        true => Ok(()),
        false => Err(Fail::not_running("nothing runs in this home; podssh mux start --all starts it")),
    }
}

/// The machine that `name` names in the home at `dir`, where there is one.
pub fn machine_of(dir: &std::path::Path, name: &str) -> Option<(Home, String)> {
    let mut home = Home::open(dir, false).ok()?;
    let registry = Registry::load(&home).ok()?;
    let machine = registry.find(name)?;
    home.revision = Some(machine.revision);
    Some((home, machine.name.clone()))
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
    reload(home, registry, true).await
}

/// Even an unchanged document must reach processes which missed its first reload.
pub(super) async fn reload(home: &Home, registry: &Registry, used: bool) -> Done<bool> {
    if !home.runs(registry.names().iter().map(String::as_str)) {
        return Ok(false);
    }
    if !home.stopped().exists() {
        ensure_guard(home).await?;
    }
    let reload = wire::request("reload", json!({"used": used}));
    let answer = wire::ask(home, Who::Guard, &reload, ASK).await;
    let guard = answer.as_ref().is_ok_and(wire::yes);
    if Life::has_end(registry) && !answer.is_ok_and(|a| a["lifetime"] == true) {
        let text = "the end of the home is kept, and the guard that runs did not say that it knows it: podssh mux \
                    restart puts this podssh in its place";
        return Err(Fail::busy(text));
    }
    let units = registry.units(home);
    let running = units.iter().map(|unit| Who::of(unit.as_deref())).filter(|who| home.held(*who));
    let asks = futures_util::future::join_all(running.map(|who| wire::ask(home, who, &reload, ASK))).await;
    let has_end = registry
        .machines
        .iter()
        .any(|m| m.settings.valid_until.is_some() || m.settings.idle_limit_s > 0 || m.revision != 0);
    if has_end && asks.iter().any(|a| !a.as_ref().is_ok_and(|a| a["machine_policy"] == true)) {
        let text = "the change is kept, and a process that runs did not say that it knows the end of a machine: \
                    podssh mux restart puts this podssh in its place";
        return Err(Fail::busy(text));
    }
    let told = asks.iter().all(|a| a.as_ref().is_ok_and(wire::yes));
    if !told {
        return Err(Fail::busy("the change is kept, and a process of the home did not take it yet"));
    }
    Ok(guard || !asks.is_empty())
}

/// Dial soon to each machine that is not connected, or to `name` alone. One
/// that does not hear it dials by its own time.
pub async fn want(home: &Home, registry: &Registry, name: Option<&str>) {
    let units = registry.units(home);
    let units = units.iter().filter(|unit| name.is_none() || unit.is_none() || unit.as_deref() == name);
    let running = units.map(|unit| Who::of(unit.as_deref())).filter(|who| home.held(*who));
    let want = wire::request("want", json!({"name": name}));
    futures_util::future::join_all(running.map(|who| wire::ask(home, who, &want, ASK))).await;
}

/// Each process that this home can have: that of all, and those of `names`.
fn each(names: &[String]) -> Vec<Option<String>> {
    std::iter::once(None).chain(names.iter().cloned().map(Some)).collect()
}

/// Stop the guard and each process; whether anything ran.
pub async fn stop(home: &Home, names: &[String]) -> Done<bool> {
    // The mark first, so that nobody starts a guard in the middle. Where it
    // cannot be made, the home is stopped all the same.
    let marked = place::mark(&home.stopped());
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
    if !left.is_empty() {
        return Err(Fail::busy(format!("still runs: {}", left.join(", "))));
    }
    marked.map(|()| ran).map_err(|e| {
        let (path, why) = (home.stopped().display().to_string(), place::said(&e));
        Fail::config(format!("the home is stopped, and the next command starts it again: no mark at {path}: {why}"))
    })
}

/// How the take-over from one process went.
pub struct Took {
    /// The machine, where it has a process of its own.
    pub name: Option<String>,
    pub ok: bool,
    pub text: String,
}

/// Replace the guard and each process of the machines by this program; the
/// dial places of the home ([`super::slots`]) bound the new connections.
pub async fn restart(home: &Home, registry: &Registry) -> Done<Vec<Took>> {
    let asked_ms = place::now_ms();
    if registry.processes == super::registry::Processes::Solo {
        return Err(Fail::usage("--processes solo has no supervisor for takeover. Use stop --all then start --all"));
    }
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
            // An older one that knows no change of its program: the machines
            // live without it.
            Ok(answer) if wire::unknown(&answer) => {
                if let Some(record) = home.read_record(Who::Guard) {
                    super::process::end_recorded(&record);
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
