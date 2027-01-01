//! `remove` and `stop`: the end of a machine, or of the whole home. When the
//! end of a machine returned, no command that waited for it is sent any more,
//! by the process that serves it or by one that gives its name away; and it
//! names each command that was sent and whose end nobody saw. With `--drain`
//! it waits for those first.

use std::io;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::Instant;

use super::answer::{Done, Fail, Kind, Said};
use super::client;
use super::drain;
use super::place::{self, Home, Who};
use super::registry::{same, Registry};
use super::wire;
use crate::exit_codes::EXIT_DRAIN;
use crate::mux::engine::sent::{Left, Row};

/// How long a process that does not answer is waited for, with no `--wait`.
const ASK: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(20);
/// How many commands the line for a person names.
const NAMED: usize = 10;

pub async fn remove(home: &Home, name: &str, drain: Option<u64>, said: &mut Said<'_>) -> Done<i32> {
    let (own, name) = able(home, name, drain, ASK).await?;
    let journal = Journal::begin(home, &name, ASK).await?;
    let (name, registry) = Registry::change(home, |registry| {
        let at = registry.at(&name)?;
        let machine = registry.machines.remove(at);
        registry.revisions += 1;
        registry.tunnels.retain(|t| !same(&t.machine, &machine.name));
        Ok((machine.name, registry.clone()))
    })?;
    let ended = end(home, &registry, own.then_some(&name), &name, drain, ASK).await?;
    let ended = journal.finish(ended)?;
    for file in [home.record(Who::Machine(&name)), home.off(&name), home.why(Who::Machine(&name))] {
        place::remove(&file);
    }
    let _ = std::fs::remove_dir(home.pending(&name));
    // A predecessor may still hold a shared lock on this inode.
    home.forget_failure(Who::Machine(&name));
    Ok(tell(said, &format!("{name} is removed"), json!({"applied": ended.ran}), &ended, drain))
}

/// `stop --all`, or `stop NAME`.
pub async fn stop(
    home: &Home,
    name: Option<&str>,
    drain: Option<u64>,
    wait: Option<u64>,
    said: &mut Said<'_>,
) -> Done<i32> {
    // A damaged registry must not keep a home running.
    let registry = Registry::load(home);
    let Some(name) = name else {
        if drain.is_some() || wait.is_some() {
            return Err(Fail::usage("--drain and --wait are for one machine: podssh mux stop NAME"));
        }
        let ran = client::stop(home, &registry.map(|r| r.names()).unwrap_or_default()).await?;
        let line = if ran { "stopped" } else { "nothing ran" };
        return Ok(said.done(json!({"was_running": ran}), line));
    };
    let bound = wait.map_or(ASK, Duration::from_secs);
    let (own, name) = able(home, name, drain, bound).await?;
    let registry = registry?;
    let ran = !home.off(&name).exists() && home.held(registry.who(&name));
    let journal = Journal::begin(home, &name, bound).await?;
    let ended = end(home, &registry, own.then_some(&name), &name, drain, bound).await?;
    let ended = journal.finish(ended)?;
    let line = if ran { format!("{name} is stopped") } else { format!("{name} did not run") };
    Ok(tell(said, &line, json!({"was_running": ran}), &ended, drain))
}

/// Whether the machine `name` has a process of its own, and its whole name.
/// Before anything changes: a process that cannot drain says so here.
async fn able(home: &Home, name: &str, drain: Option<u64>, bound: Duration) -> Done<(bool, String)> {
    let registry = Registry::load(home)?;
    let name = registry.find(name).ok_or_else(|| Fail::no_machine(name))?.name.clone();
    let who = registry.who(&name);
    if drain.is_some() && home.held(who) {
        match wire::ask(home, who, &drain::known(), bound).await {
            Ok(answer) if wire::yes(&answer) => {}
            Ok(answer) if wire::unknown(&answer) => {
                let text = "the process that runs is of an older podssh and cannot drain; podssh mux restart \
                            replaces it. Nothing was changed";
                return Err(Fail { kind: Kind::Refused, ..Fail::busy(text) });
            }
            // It ended just now, or starts.
            Err(e) if e.kind() != io::ErrorKind::TimedOut => {}
            _ => return Err(Fail::busy(format!("the process of {name} gives no answer; nothing was changed"))),
        }
    }
    let own = matches!(who, Who::Machine(_));
    Ok((own, name))
}

/// The off mark is also a write-ahead record. A fresh start removes it.
struct Journal {
    _turn: pod_core::lock::FileLock,
    path: std::path::PathBuf,
    pending: std::path::PathBuf,
    before: Left,
}

impl Journal {
    async fn begin(home: &Home, name: &str, bound: Duration) -> Done<Self> {
        let path = home.off(name);
        let turn = place::take(&path.with_extension("ending"), bound)
            .await?
            .ok_or_else(|| Fail::busy("another drain is still running"))?;
        let before = prior(&path)?;
        let mut pending = before.clone();
        pending.unnamed = pending.unnamed.saturating_add(1);
        save(&path, &pending)?;
        Ok(Self { _turn: turn, path, pending: home.pending(name), before })
    }

    fn finish(self, mut ended: Ended) -> Done<Ended> {
        let mut left = self.before;
        if let Some(report) = ended.left.as_mut() {
            report.add(left);
            let files = super::pending::collect(&self.pending, report).map_err(|e| Fail::config(place::said(&e)))?;
            save(&self.path, report)?;
            for file in files {
                place::remove(&file);
            }
        } else {
            left.unnamed = left.unnamed.saturating_add(1);
            save(&self.path, &left)?;
        }
        Ok(ended)
    }
}

fn prior(path: &std::path::Path) -> Done<Left> {
    match place::read(path).map_err(|e| Fail::config(place::said(&e)))? {
        None => Ok(Left::default()),
        Some(text) => {
            let mut value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let elapsed = value["observed_ms"].as_u64().map_or(0, |then| place::now_ms().saturating_sub(then));
            if let Some(rows) = value.get_mut("remaining").and_then(Value::as_array_mut) {
                for row in rows.iter_mut().filter(|r| r.is_object()) {
                    row["state"] = "unknown".into();
                    if let Some(age) = row["age_ms"].as_u64() {
                        row["age_ms"] = age.saturating_add(elapsed).into();
                    }
                }
            }
            Ok(Left::of(&value))
        }
    }
}

fn save(path: &std::path::Path, left: &Left) -> Done<()> {
    let mut record = left.value();
    record["observed_ms"] = place::now_ms().into();
    place::replace(path, record.to_string().as_bytes()).map_err(|e| Fail::config(place::said(&e)))
}

/// How the end of a machine went.
struct Ended {
    /// Something of the home runs, and took the change.
    ran: bool,
    /// None: an older podssh runs, which cannot say it.
    left: Option<Left>,
}

/// End the machine `name` in the processes of the home, which the registry or
/// its mark names as ended already. `own`: the name of its own process.
async fn end(
    home: &Home,
    registry: &Registry,
    own: Option<&String>,
    name: &str,
    drain: Option<u64>,
    bound: Duration,
) -> Done<Ended> {
    let who = Who::of(own.map(String::as_str));
    let left = end_in(home, who, name, Duration::from_secs(drain.unwrap_or(0)), bound, drain.is_some()).await?;
    // Only the guard and the affected unit need the change. A hung sibling
    // in --processes each must not add its own timeout to stop --wait.
    let mut affected = registry.clone();
    if own.is_some() {
        affected.machines.retain(|m| m.name == name);
    }
    let finish = async {
        let ran = client::tell(home, &affected).await?;
        let still = super::guard::stop_all(home, &[Some(name.to_string())], || 0).await;
        Ok::<_, Fail>((ran, still))
    };
    let (ran, still) = tokio::time::timeout(bound, finish)
        .await
        .map_err(|_| Fail::busy(format!("the change is kept but the home did not confirm the end of {name}")))??;
    match still.is_empty() {
        true => Ok(Ended { ran, left }),
        false => Err(Fail::busy(format!("the process of {name} did not end"))),
    }
}

/// Ask the process `who` for the end of `name`, and wait `within` for the
/// commands; what is left of them.
async fn end_in(
    home: &Home,
    who: Who<'_>,
    name: &str,
    within: Duration,
    bound: Duration,
    drain_required: bool,
) -> Done<Option<Left>> {
    use io::ErrorKind::{ConnectionRefused, NotFound, TimedOut};
    let there = home.held(who);
    let drained = Instant::now() + within;
    let until = drained + bound;
    // A process that ended with no answer had commands that nobody can name.
    let mut lost = false;
    loop {
        let now = Instant::now();
        let mut request = drain::request(name, drained.saturating_duration_since(now));
        request["journaled"] = true.into();
        let unnamed = |lost: bool| Left::unnamed(u64::from(lost));
        match wire::ask(home, who, &request, until.saturating_duration_since(now)).await {
            Ok(answer) if wire::yes(&answer) => {
                let mut left = Left::of(&answer);
                left.add(unnamed(lost));
                return Ok(Some(left));
            }
            Ok(answer) if wire::unknown(&answer) && drain_required => {
                return Err(Fail::busy("the change is kept but the process cannot drain"));
            }
            Ok(answer) if wire::unknown(&answer) => return Ok(None),
            Ok(answer) => {
                let why = answer["error"].as_str().unwrap_or("no confirmation of the stop");
                return Err(Fail::busy(format!("the change is kept, but {name}: {why}")));
            }
            Err(e) if matches!(e.kind(), NotFound | ConnectionRefused) => {
                // During hand-over there can be a moment with no owner.
                if !home.held(who) && !place::is_held(&home.take_lock(who)) {
                    return Ok(Some(unnamed(lost || there || predecessor(&home.leaving(who)))));
                }
            }
            Err(e) if e.kind() != TimedOut => lost = true,
            _ => {}
        }
        if Instant::now() >= until {
            let text = format!("the change is kept, and the process of {name} did not take it: it gives no answer");
            return Err(Fail::busy(text));
        }
        tokio::time::sleep(STEP).await;
    }
}

fn predecessor(path: &std::path::Path) -> bool {
    use pod_core::lock::{FileLock, Mode};
    match FileLock::try_lock_existing(path, Mode::Exclusive) {
        Ok(lock) => lock.is_none(),
        Err(e) => e.class != pod_core::Class::NotFound,
    }
}

/// `remaining` and `unnamed`, and the code: 79 where a drain leaves any.
fn tell(said: &mut Said<'_>, line: &str, mut fields: Value, ended: &Ended, _drain: Option<u64>) -> i32 {
    let left = ended.left.clone().unwrap_or_else(|| Left::unnamed(1));
    let told = ended.left.as_ref().map(Left::value);
    for field in ["remaining", "unnamed"] {
        fields[field] = told.as_ref().map_or(Value::Null, |told| told[field].clone());
    }
    if left.is_empty() {
        return said.done(fields, line);
    }
    let text = format!("{line}; {}", names(&left));
    let fail = Fail { kind: Kind::Unknown, code: "drain_incomplete", text, exit: EXIT_DRAIN };
    said.failed(&fail, fields)
}

/// What is left, for a person.
pub(in crate::mux) fn names(left: &Left) -> String {
    let one = |row: &Row| {
        let value = row.value();
        let word = if row.started { "" } else { ", may still start" };
        let seconds = value["age_ms"].as_u64().unwrap_or(0) / 1000;
        format!("{} ({seconds} s, {}{word})", row.id, value["state"].as_str().unwrap_or("unknown"))
    };
    let mut names: Vec<String> = left.rows.iter().take(NAMED).map(one).collect();
    let more = left.unnamed.saturating_add((left.rows.len() - names.len()) as u64);
    if more > 0 {
        names.push(format!("{more} more"));
    }
    format!("sent, and not seen to end: {}", names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn interrupted_stop_keeps_unknown() {
        let dir = super::super::tests::scratch("interrupted");
        let home = Home::open(&dir, true).unwrap();
        drop(Journal::begin(&home, "box", Duration::ZERO).await.unwrap());
        let next = Journal::begin(&home, "box", Duration::ZERO).await.unwrap();
        let ended = next.finish(Ended { ran: false, left: Some(Left::default()) }).unwrap();
        assert_eq!(ended.left.unwrap().unnamed, 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn orphan_shared_lock_is_uncertain() {
        use pod_core::lock::{FileLock, Mode};
        let dir = super::super::tests::scratch("old");
        let path = dir.join("old");
        let lock = FileLock::try_lock(&path, Mode::Shared).unwrap().unwrap();
        assert!(predecessor(&path));
        drop(lock);
        assert!(!predecessor(&path));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// What a program and a person hear of a drain, by what it left.
    #[test]
    fn a_drain_says_what_it_left() {
        let row = json!({"id": "c1", "age_ms": 2100, "state": "unknown", "started": false});
        let one = Left::of(&json!({"remaining": [row], "unnamed": 1}));
        let cases = [
            (Some(Left::default()), Some(5), 0, "\"remaining\":[]"),
            (Some(one.clone()), Some(5), EXIT_DRAIN, "\"kind\":\"unknown\""),
            (Some(one.clone()), Some(5), EXIT_DRAIN, "\"reason_code\":\"drain_incomplete\""),
            // An immediate stop reports the same uncertainty.
            (Some(one.clone()), None, EXIT_DRAIN, "\"unnamed\":1"),
            (None, None, EXIT_DRAIN, "\"remaining\":null"),
        ];
        for (left, drain, code, has) in cases {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let mut said = Said { json: true, out: &mut out, err: &mut err };
            let ended = Ended { ran: true, left };
            assert_eq!(tell(&mut said, "m1 is removed", json!({"applied": true}), &ended, drain), code);
            let text = String::from_utf8(out).unwrap();
            assert!(text.contains(has) && text.contains("\"applied\":true"), "{text}");
        }
        assert_eq!(names(&one), "sent, and not seen to end: c1 (2 s, unknown, may still start), 1 more");
    }
}
