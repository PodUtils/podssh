//! `mux apply FILE`: the machines and the tunnels of a home from one JSON
//! document, in one step. The whole document is read and compared first, so a
//! fault in it changes nothing; what is the same is not touched.

use std::io::Read;

use serde::Deserialize;
use serde_json::{json, Value};

use super::answer::{Done, Fail, Said};
use super::place::{self, Home, Who};
use super::registry::{same, Installed, Machine, Processes, Registry, Tunnel};
use super::{client, cmd, tunnel, HomeFlags};

/// The most bytes of a document.
const MOST: u64 = 8 << 20;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    #[serde(default)]
    schema: Option<u64>,
    machines: Vec<Entry>,
    #[serde(default)]
    tunnels: Vec<Forward>,
}

/// A machine: each field is the flag of `mux add` by that name.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    /// The words after `podssh ssh`.
    args: Vec<String>,
    host_key: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    fallbacks: Vec<Way>,
    silent_limit: Option<Time>,
    dial_limit: Option<Time>,
    answer_limit: Option<Time>,
    idle_limit: Option<Time>,
    valid_until: Option<Time>,
    lock_file: Option<String>,
    ahead: Option<u32>,
}

/// The words of a way, or one text of them as `--fallback` takes it.
#[derive(Deserialize)]
#[serde(untagged)]
enum Way {
    Words(Vec<String>),
    Text(String),
}

/// Seconds, or the text that the flag takes.
#[derive(Deserialize)]
#[serde(untagged)]
enum Time {
    Seconds(u64),
    Text(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forward {
    machine: String,
    kind: String,
    spec: String,
}

impl Time {
    fn text(self) -> String {
        match self {
            Time::Seconds(seconds) => seconds.to_string(),
            Time::Text(text) => text,
        }
    }
}

impl Entry {
    fn machine(self) -> Done<Machine> {
        let flags = HomeFlags {
            host_key: Some(self.host_key),
            aliases: self.aliases,
            silent_limit: self.silent_limit.map(Time::text),
            dial_limit: self.dial_limit.map(Time::text),
            answer_limit: self.answer_limit.map(Time::text),
            idle_limit: self.idle_limit.map(Time::text),
            valid_until: self.valid_until.map(Time::text),
            ..HomeFlags::default()
        };
        let most = podssh_ssh::warm::sessions::AHEAD_MOST;
        if self.ahead.is_some_and(|ahead| ahead as usize > most) {
            return Err(Fail::usage(format!("ahead: a number of sessions from 0 to {most}")));
        }
        let more = cmd::More { ahead: self.ahead, lock_file: self.lock_file };
        let mut machine = cmd::machine(&flags, &more, &self.name, self.args)?;
        for way in self.fallbacks {
            let words = match way {
                Way::Words(words) => words,
                Way::Text(text) => crate::ssh::options::words(&text),
            };
            machine.fallbacks.push(cmd::check_way(words)?);
        }
        Ok(machine)
    }
}

fn read(path: &str) -> Done<Vec<u8>> {
    let mut bytes = Vec::new();
    let got = match path {
        "-" => std::io::stdin().lock().take(MOST + 1).read_to_end(&mut bytes),
        path => std::fs::File::open(path).and_then(|file| file.take(MOST + 1).read_to_end(&mut bytes)),
    };
    got.map_err(|e| Fail::config(format!("{path}: {}", place::said(&e))))?;
    match bytes.len() as u64 > MOST {
        true => Err(Fail::usage(format!("{path}: more than 8 MiB is no document of a home"))),
        false => Ok(bytes),
    }
}

pub async fn run(home: &Home, path: &str, prune: bool, said: &mut Said<'_>) -> Done<i32> {
    let document: Document =
        serde_json::from_slice(&read(path)?).map_err(|e| Fail::usage(format!("{path}: {e}; nothing was changed")))?;
    if let Some(other) = document.schema.filter(|schema| *schema != super::answer::SCHEMA) {
        return Err(Fail::usage(format!("{path} has the schema {other}; this podssh reads {}", super::answer::SCHEMA)));
    }
    let machine = |entry: Entry| {
        let name = entry.name.clone();
        entry.machine().map_err(|fail| Fail { text: format!("the machine {name:?}: {}", fail.text), ..fail })
    };
    let machines = document.machines.into_iter().map(machine).collect::<Done<Vec<Machine>>>()?;
    let wanted = Wanted { machines, tunnels: document.tunnels, prune };
    // Once with nothing written: a wrong document makes no home either.
    wanted.put(&mut Registry::load(home)?)?;
    let home = &Home::open(&home.dir, true)?;
    let (registry, rows) = Registry::change(home, |registry| {
        let rows = wanted.put(registry)?;
        Ok((registry.clone(), rows))
    })?;
    for (name, done, _) in &rows.machines {
        // As `add`: a machine that somebody stopped runs again.
        if done.is_some_and(|done| done != Installed::Unchanged) {
            place::remove(&home.off(name));
        }
    }
    let unchanged = rows.unchanged();
    let applied = match client::reload(home, &registry, !unchanged).await {
        // An automatic end can close the door while the repeated apply waits.
        Err(_) if unchanged && super::lifetime::has_ended(home) => false,
        other => other?,
    };
    gone(home, &registry, &rows).await?;
    Ok(said.done(rows.value(applied), &rows.lines()))
}

/// The ends of the machines that went: nothing that waited for one is sent
/// after this. In one process for all the change did that.
async fn gone(home: &Home, registry: &Registry, rows: &Rows) -> Done<()> {
    let names: Vec<&String> = rows.machines.iter().filter(|row| row.1.is_none()).map(|row| &row.0).collect();
    if registry.processes == Processes::Each {
        let units: Vec<_> = names.iter().map(|name| Some(name.to_string())).collect();
        let left = super::guard::stop_all(home, &units, || 0).await;
        if !left.is_empty() {
            return Err(Fail::busy(format!("the change is kept, and still runs: {}", left.join(", "))));
        }
    }
    for name in names {
        let who = Who::Machine(name);
        [home.record(who), home.off(name), home.why(who)].iter().for_each(|file| place::remove(file));
        home.forget_failure(who);
    }
    Ok(())
}

/// What the document asks for.
struct Wanted {
    machines: Vec<Machine>,
    tunnels: Vec<Forward>,
    prune: bool,
}

/// What was done: with none it was removed.
#[derive(Default)]
struct Rows {
    /// The name, and the hash of its settings.
    machines: Vec<(String, Option<Installed>, Option<String>)>,
    tunnels: Vec<(Tunnel, Option<Installed>)>,
}

fn word(done: Option<Installed>) -> &'static str {
    done.map_or("removed", Installed::word)
}

impl Rows {
    fn unchanged(&self) -> bool {
        self.machines.iter().all(|row| row.1 == Some(Installed::Unchanged))
            && self.tunnels.iter().all(|row| row.1 == Some(Installed::Unchanged))
    }

    fn value(&self, applied: bool) -> Value {
        let machine = |(name, done, hash): &(String, Option<Installed>, Option<String>)| json!({"name": name, "action": word(*done), "settings_hash": hash});
        let tunnel = |(t, done): &(Tunnel, Option<Installed>)| json!({"machine": t.machine, "kind": t.kind, "spec": t.spec, "action": word(*done)});
        json!({
            "applied": applied,
            "machines": self.machines.iter().map(machine).collect::<Vec<_>>(),
            "tunnels": self.tunnels.iter().map(tunnel).collect::<Vec<_>>(),
        })
    }

    fn lines(&self) -> String {
        let machines = self.machines.iter().map(|(name, done, _)| format!("{name}\t{}", word(*done)));
        let tunnel =
            |(t, done): &(Tunnel, Option<Installed>)| format!("{}\t-{} {}\t{}", t.machine, t.kind, t.spec, word(*done));
        machines.chain(self.tunnels.iter().map(tunnel)).collect::<Vec<_>>().join("\n")
    }
}

impl Wanted {
    /// Bring `registry` to what is asked for; what that did, in the order of
    /// the document, then what was removed.
    fn put(&self, registry: &mut Registry) -> Done<Rows> {
        let mut rows = Rows::default();
        self.put_machines(registry, &mut rows)?;
        self.put_tunnels(registry, &mut rows)?;
        Ok(rows)
    }

    fn put_machines(&self, registry: &mut Registry, rows: &mut Rows) -> Done<()> {
        let before = std::mem::take(&mut registry.machines);
        let named = |old: &Machine| self.machines.iter().any(|new| same(&new.name, &old.name));
        registry.revisions += u64::from(self.prune && !before.iter().all(named));
        // Those of the document go in with none of them there: two can
        // exchange an alias.
        registry.machines = before.iter().filter(|old| !self.prune && !named(old)).cloned().collect();
        for machine in &self.machines {
            let old = before.iter().find(|old| same(&old.name, &machine.name));
            let (machine, done) = match old {
                Some(old) => machine.clone().in_place_of(old, &mut registry.revisions),
                None => (Machine { revision: registry.revisions, ..machine.clone() }, Installed::Added),
            };
            registry.check_free(&machine.names(), None)?;
            rows.machines.push((machine.name.clone(), Some(done), Some(machine.settings_hash())));
            registry.machines.push(machine);
        }
        let place = |m: &Machine| before.iter().position(|old| same(&old.name, &m.name)).unwrap_or(usize::MAX);
        registry.machines.sort_by_key(place);
        let gone = before.iter().filter(|old| self.prune && !named(old));
        rows.machines.extend(gone.map(|old| (old.name.clone(), None, None)));
        Ok(())
    }

    fn put_tunnels(&self, registry: &mut Registry, rows: &mut Rows) -> Done<()> {
        let mut wanted: Vec<Tunnel> = Vec::new();
        for Forward { machine, kind, spec } in &self.tunnels {
            if !matches!(kind.as_str(), "R" | "L" | "D") {
                return Err(Fail::usage(format!("the tunnel {kind:?} {spec:?}: its kind is R, L or D")));
            }
            let machine = registry.machines[registry.at(machine)?].name.clone();
            let new = Tunnel { machine, kind: kind.clone(), spec: spec.clone(), other: Default::default() };
            if wanted.iter().any(|other| tunnel::same_place(other, &new)) {
                return Err(Fail::usage(format!("two tunnels of {} listen where -{kind} {spec} does", new.machine)));
            }
            wanted.push(new);
        }
        let is = |a: &Tunnel, b: &Tunnel| same(&a.machine, &b.machine) && a.kind == b.kind && a.spec == b.spec;
        let before = std::mem::take(&mut registry.tunnels);
        let in_place = |old: &Tunnel| wanted.iter().any(|new| tunnel::same_place(old, new));
        let stays = |old: &&Tunnel| wanted.iter().any(|new| is(old, new)) || !self.prune && !in_place(old);
        registry.tunnels = before.iter().filter(stays).cloned().collect();
        for new in &wanted {
            let done = match before.iter().find(|old| is(old, new) || tunnel::same_place(old, new)) {
                Some(old) if is(old, new) => Installed::Unchanged,
                Some(_) => Installed::Changed,
                None => Installed::Added,
            };
            tunnel::install(registry, &new.machine, &new.kind, &new.spec)?;
            rows.tunnels.push((new.clone(), Some(done)));
        }
        let gone = before.iter().filter(|old| !stays(old) && !in_place(old));
        rows.tunnels.extend(gone.map(|old| (old.clone(), None)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::registry::tests::test_key;

    fn wanted(machines: Value, tunnels: Value, prune: bool) -> Wanted {
        let Document { machines, tunnels, .. } =
            serde_json::from_value(json!({"machines": machines, "tunnels": tunnels})).unwrap();
        let machines = machines.into_iter().map(|entry| entry.machine().unwrap()).collect();
        Wanted { machines, tunnels, prune }
    }

    fn machine(name: &str, more: Value) -> Value {
        let mut entry = json!({"name": name, "args": ["u@h"], "host_key": test_key()});
        entry.as_object_mut().unwrap().extend(super::super::answer::fields(more));
        entry
    }

    fn done(rows: &Rows) -> Vec<String> {
        rows.lines().lines().map(String::from).collect()
    }

    /// Each step from what the one before left: what the rows say, and what
    /// the registry has then.
    #[test]
    fn a_document_makes_the_home_equal_to_itself() {
        let mut registry = Registry::default();
        let (tunnel, other) = (
            json!({"machine": "a", "kind": "R", "spec": "8022:localhost:22"}),
            json!({"machine": "a", "kind": "R", "spec": "8022:localhost:23"}),
        );
        let (a, b) = (machine("a", json!({"aliases": ["x"]})), machine("b", json!({"aliases": ["y"]})));
        let (a2, b2) = (machine("a", json!({"aliases": ["y"]})), machine("b", json!({"aliases": ["x"]})));
        let moved = machine("b", json!({"args": ["u@other"], "fallbacks": [["u@third"], "-p 23 u@third"]}));
        let limits = json!({"idle_limit": "5m", "valid_until": 7, "silent_limit": 9, "dial_limit": "1m", "ahead": 1});
        #[rustfmt::skip]
        let steps = [
            (json!([a, b]), json!([tunnel]), false, vec!["a\tadded", "b\tadded", "a\t-R 8022:localhost:22\tadded"], [0, 0]),
            (json!([a, b]), json!([tunnel]), true, vec!["a\tunchanged", "b\tunchanged", "a\t-R 8022:localhost:22\tunchanged"], [0, 0]),
            (json!([b2, a2]), json!([other]), false, vec!["b\tchanged", "a\tchanged", "a\t-R 8022:localhost:23\tchanged"], [0, 0]),
            (json!([machine("a", limits)]), json!([]), false, vec!["a\tchanged"], [0, 0]),
            (json!([moved]), json!([]), false, vec!["b\tchanged"], [0, 1]),
            (json!([a]), json!([]), true, vec!["a\tchanged", "b\tremoved", "a\t-R 8022:localhost:23\tremoved"], [0, 0]),
        ];
        for (machines, tunnels, prune, says, revisions) in steps {
            let wanted = wanted(machines, tunnels, prune);
            assert_eq!(done(&wanted.put(&mut registry).unwrap()), says);
            let got: Vec<u64> = registry.machines.iter().map(|m| m.revision).collect();
            assert_eq!(got, revisions[..got.len()], "only other words are another machine: {says:?}");
            let again = wanted.put(&mut registry).unwrap();
            assert!(again.unchanged());
            assert!(done(&again).iter().all(|line| line.ends_with("unchanged")), "{:?}", done(&again));
        }
        assert_eq!((registry.machines.len(), registry.tunnels.len()), (1, 0));
    }

    #[test]
    fn a_wrong_document_is_refused() {
        for bad in [
            json!({}),
            json!({"machines": [], "more": 1}),
            json!({"machines": [machine("a", json!({"host-key": test_key()}))]}),
            json!({"machines": [machine("a", json!({"ahead": -1}))]}),
        ] {
            assert!(serde_json::from_value::<Document>(bad.clone()).is_err(), "{bad}");
        }
        for (field, value) in [("valid_until", json!("soon")), ("idle_limit", json!("x")), ("ahead", json!(9))] {
            let entry: Entry = serde_json::from_value(machine("a", json!({field: value}))).unwrap();
            assert_eq!(entry.machine().unwrap_err().exit, 64, "{field}");
        }
        let two = [machine("a", json!({})), machine("a", json!({}))];
        let one = json!([machine("a", json!({}))]);
        let at = |port: u16, kind: &str| json!({"machine": "a", "kind": kind, "spec": port.to_string()});
        for (machines, tunnels) in [
            (json!(two), json!([])),
            (one.clone(), json!([at(1080, "D"), at(1080, "D")])),
            (one.clone(), json!([at(1080, "X")])),
            (one, json!([{"machine": "b", "kind": "D", "spec": "1080"}])),
        ] {
            assert!(wanted(machines, tunnels, false).put(&mut Registry::default()).is_err());
        }
    }
}
