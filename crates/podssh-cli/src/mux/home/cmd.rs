//! The commands that change or show a home: `add`, `change`, `status`,
//! `start` and `restart`; `remove` and `stop` are in `cmd_end.rs`.

use serde_json::{json, Map};

use super::answer::{Done, Fail, Said};
use super::client;
use super::lifetime::{self, Life};
use super::place::{self, Home};
use super::registry::{check_key, Machine, Processes, Registry, Settings};
use super::status::{self, MachineStatus};
use super::HomeFlags;
use crate::exitmap::sysexits::EX_UNAVAILABLE;
use crate::mux::client::Found;
use crate::mux::frame::Op;
use crate::mux::{self, binding};
use crate::ssh::control::Persist;

/// A setting that is a time: `90`, `10m`, `1h30m`; 0 is no limit.
fn time(flag: &str, text: &str) -> Done<u64> {
    let bad = || Fail::usage(format!("{flag} {text}: a time such as 90, 10m or 1h30m; 0 is no limit"));
    if !text.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(bad());
    }
    match Persist::parse(text).ok_or_else(bad)? {
        Persist::Seconds(n) => Ok(n),
        Persist::Forever | Persist::No => Ok(0),
    }
}

/// `--dials`: a number, or `auto` for none.
fn dials(text: &str) -> Done<Option<u32>> {
    let most = super::slots::GIVEN_MOST;
    match text.parse().ok().filter(|n| (1..=most).contains(n)) {
        None if text == "auto" => Ok(None),
        None => Err(Fail::usage(format!("--dials {text}: a number of machines from 1 to {most}, or auto"))),
        some => Ok(some),
    }
}

/// The same, where `none` says it too.
fn time_or_none(flag: &str, text: &str) -> Done<u64> {
    if text == "none" {
        Ok(0)
    } else {
        let seconds = time(flag, text)?;
        if std::time::Instant::now().checked_add(std::time::Duration::from_secs(seconds)).is_none() {
            return Err(Fail::usage(format!("{flag} {text}: the time is too long")));
        }
        Ok(seconds)
    }
}

/// The settings that a mux of one host has too.
pub struct More {
    pub ahead: Option<u32>,
    pub lock_file: Option<String>,
}

/// The settings of the command line over `settings`.
fn settings(flags: &HomeFlags, more: &More, mut settings: Settings) -> Done<Settings> {
    if let Some(text) = &flags.silent_limit {
        settings.silent_given = true;
        settings.silent_limit_s = time("--silent-limit", text)?;
    }
    if let Some(text) = &flags.dial_limit {
        settings.dial_limit_s = time("--dial-limit", text)?;
    }
    if let Some(text) = &flags.answer_limit {
        settings.answer_given = true;
        settings.answer_limit_s = time("--answer-limit", text)?;
    }
    if let Some(text) = &flags.idle_limit {
        settings.idle_limit_s = time_or_none("--idle-limit", text)?;
    }
    if let Some(text) = flags.valid_until.as_deref() {
        settings.valid_until = mux::given::valid_until(text).map_err(Fail::usage)?;
    }
    settings.spares = more.ahead.unwrap_or(settings.spares);
    if let Some(text) = &more.lock_file {
        settings.lock_file = mux::given::lock_file(text).map_err(Fail::usage)?;
    }
    Ok(settings)
}

/// The words of a way, read as `podssh ssh` reads them: a host, no command.
/// `--allow-proxy-command` is done here and does not stay: a process with
/// nobody at it would allow whatever the file says later.
pub(super) fn check_way(mut words: Vec<String>) -> Done<Vec<String>> {
    let shown = words.join(" ");
    let parsed = crate::tree::parse(std::iter::once("ssh".to_string()).chain(words.iter().cloned()));
    let crate::parsed::Parsed::Command { refused, ssh: Some(mut ssh), .. } = parsed else {
        return Err(Fail::usage(format!("podssh ssh does not take the words {shown:?}")));
    };
    if let Some((flag, instead, why)) = refused.first() {
        return Err(Fail::usage(format!("{flag} is not for a machine: {why}; {instead}")));
    }
    if ssh.destination.is_none() {
        return Err(Fail::usage(format!("no host in the words {shown:?}: give them as after podssh ssh")));
    }
    if !ssh.command.is_empty() {
        return Err(Fail::usage("a machine takes the words of podssh ssh up to the host, and no command"));
    }
    check_forwards(&ssh)?;
    if ssh.allow_proxy_command {
        use crate::ssh::{consent, resolve::Env};
        (ssh.no_command, ssh.pinned, ssh.past_mux) = (true, true, true);
        let allowed = consent::resolve("mux", &ssh, &Env::from_process(), &mut std::io::stderr());
        allowed.map_err(|refusal| Fail::config(refusal.message))?;
        words.retain(|word| word != "--allow-proxy-command");
    }
    if ssh.jump_proxy.is_some()
        || ssh.jump_host_key.is_some()
        || ssh.jump_login.is_some()
        || ssh.login_method.is_some()
        || ssh.share_carrier
        || !ssh.dial_env.is_empty()
        || ssh.dial_env_file.is_some()
    {
        // Refuse an incomplete carrier or fallback before saving it. The
        // program and private environment are opened only by the dialer.
        let mut way = *ssh;
        (way.no_command, way.pinned, way.past_mux) = (true, true, true);
        crate::ssh::resolve::resolve(&way, &crate::ssh::resolve::Env::from_process()).map_err(Fail::usage)?;
    }
    Ok(words)
}

fn check_forwards(ssh: &crate::ssh::args::SshArgs) -> Done<()> {
    let forwards = [&ssh.remote_forwards, &ssh.local_forwards, &ssh.dynamic_forwards];
    if ssh.detach || ssh.persist || forwards.iter().any(|f| !f.is_empty()) {
        return Err(Fail::usage("-R, -L, -D, --detach and --persist are not for a machine: podssh mux tunnel add"));
    }
    Ok(())
}

/// `--fallback WORDS`, each with its words split as ssh_config splits them;
/// `none` alone is no further way.
fn fallbacks(given: &[String]) -> Done<Vec<Vec<String>>> {
    if given.len() == 1 && given[0] == "none" {
        return Ok(Vec::new());
    }
    given.iter().map(|text| check_way(crate::ssh::options::words(text))).collect()
}

/// `--host-key`: the key's line, or a file that holds it.
fn host_key(given: &str) -> Done<String> {
    if given.split_whitespace().count() >= 2 && !std::path::Path::new(given).exists() {
        return check_key(given);
    }
    let text = podssh_relay::cache::read_own(std::path::Path::new(given), podssh_relay::cache::Others::Read);
    match text {
        Ok(Some(text)) => {
            let lines: Vec<&str> =
                text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
            match lines.as_slice() {
                [line] => check_key(line),
                _ => Err(Fail::config(format!("--host-key {given}: the file holds {} keys, not one", lines.len()))),
            }
        }
        Ok(None) => Err(Fail::config(format!("--host-key {given}: neither a public key nor a file"))),
        Err(why) => Err(Fail::config(format!("--host-key {given}: {why}"))),
    }
}

/// The entry that `add` and a document of `apply` ask for.
pub(super) fn machine(flags: &HomeFlags, more: &More, name: &str, words: Vec<String>) -> Done<Machine> {
    if words.is_empty() {
        return Err(Fail::usage("give the host: podssh mux add NAME --host-key KEY [--] [OPTIONS] [USER@]HOST"));
    }
    let words = check_way(words)?;
    let given = flags.host_key.as_deref().ok_or_else(|| {
        Fail::no_key("give the machine's host key with --host-key: podssh takes no key that nobody checked")
    })?;
    Ok(Machine {
        revision: 0,
        name: name.to_string(),
        aliases: flags.aliases.clone(),
        args: words,
        fallbacks: fallbacks(&flags.fallbacks)?,
        host_key: host_key(given)?,
        settings: settings(flags, more, Settings::default())?,
        other: Map::new(),
    })
}

pub async fn add(
    home: &Home,
    flags: &HomeFlags,
    more: &More,
    name: &str,
    words: Vec<String>,
    said: &mut Said<'_>,
) -> Done<i32> {
    let machine = machine(flags, more, name, words)?;
    let mut turn = None;
    let registry = Registry::change(home, |registry| {
        turn = super::super::env_keep::update(home, registry, flags.env_keep.as_deref())?;
        registry.install(machine, flags.replace)?;
        Ok(registry.clone())
    })?;
    drop(turn);
    place::remove(&home.off(name));
    let applied = client::tell(home, &registry).await?;
    knows_lock(home, &registry, name, more, applied).await?;
    Ok(said.done(json!({"applied": applied}), &changed(name, "added", applied)))
}

fn changed(name: &str, what: &str, applied: bool) -> String {
    let when = if applied { "" } else { "; nothing runs, so it counts from the next podssh mux start" };
    format!("{name} is {what}{when}")
}

pub async fn change(
    home: &Home,
    flags: &HomeFlags,
    more: &More,
    name: &str,
    words: Vec<String>,
    said: &mut Said<'_>,
) -> Done<i32> {
    let words = if words.is_empty() { words } else { check_way(words)? };
    let key = flags.host_key.as_deref().map(host_key).transpose()?;
    let ways = if flags.fallbacks.is_empty() { None } else { Some(fallbacks(&flags.fallbacks)?) };
    let nothing = flags.silent_limit.is_none() && flags.dial_limit.is_none() && more.ahead.is_none();
    let nothing = nothing && flags.answer_limit.is_none();
    let nothing = nothing && more.lock_file.is_none() && flags.valid_until.is_none() && flags.idle_limit.is_none();
    if words.is_empty() && key.is_none() && ways.is_none() && flags.aliases.is_empty() && nothing {
        return Err(Fail::usage("give what changes: --host-key, a setting, or the words of podssh ssh"));
    }
    let name = Registry::change(home, |registry| {
        let at = registry.at(name)?;
        if !flags.aliases.is_empty() {
            let none = flags.aliases.len() == 1 && flags.aliases[0] == "none";
            let new = if none { Vec::new() } else { flags.aliases.clone() };
            registry.check_free(&new.iter().map(String::as_str).collect::<Vec<_>>(), Some(at))?;
            registry.machines[at].aliases = new;
        }
        let machine = &mut registry.machines[at];
        machine.settings = settings(flags, more, machine.settings.clone())?;
        if !words.is_empty() {
            machine.args = words;
        }
        if let Some(key) = key {
            machine.host_key = key;
        }
        if let Some(ways) = ways {
            machine.fallbacks = ways;
        }
        Ok(machine.name.clone())
    })?;
    // The process sees which entry differs, and touches no other machine.
    let registry = Registry::load(home)?;
    let applied = client::tell(home, &registry).await?;
    knows_lock(home, &registry, &name, more, applied).await?;
    Ok(said.done(json!({"applied": applied}), &changed(&name, "changed", applied)))
}

/// Who gives a lock file relies on it, and the process that runs can be of a
/// podssh that knows none: it says what it has.
async fn knows_lock(home: &Home, registry: &Registry, name: &str, more: &More, runs: bool) -> Done<()> {
    let of = |settings: &Settings| settings.lock_file.clone();
    let Some(file) = registry.find(name).and_then(|machine| of(&machine.settings)) else { return Ok(()) };
    if more.lock_file.is_none() || !runs {
        return Ok(());
    }
    let state = status::collect(home, registry).await;
    match state.machines.iter().find(|machine| machine.name == name) {
        Some(row) if row.state != "no_answer" && row.lock_file.as_ref() == Some(&file) => Ok(()),
        _ => Err(Fail::busy(
            "the lock file is kept, and the process that runs did not say that it has it: podssh mux restart puts \
             this podssh in its place",
        )),
    }
}

/// `--while-pid`: the process by its number and its birth; `none` is none.
fn owner(text: &str) -> Done<Option<(u32, String)>> {
    if text == "none" {
        return Ok(None);
    }
    let pid: u32 =
        text.parse().map_err(|_| Fail::usage(format!("--while-pid {text}: the number of a process, or none")))?;
    let birth = super::process::born(pid);
    if birth.is_empty() {
        let text = format!("--while-pid {pid}: no such process runs, or this system does not say when it began");
        return Err(Fail::usage(text));
    }
    Ok(Some((pid, birth)))
}

/// `start --all [--processes one|each]`, or `start NAME`. It returns once the
/// home runs, and with `wait` once each machine that it names is connected.
pub async fn start(
    home: &Home,
    flags: &HomeFlags,
    name: Option<&str>,
    wait: Option<u64>,
    said: &mut Said<'_>,
) -> Done<i32> {
    let turn = lifetime::turn(home, std::time::Duration::from_secs(30))
        .await?
        .ok_or_else(|| Fail::busy("the home is changing"))?;
    let mut kept = None;
    let registry = Registry::change(home, |registry| {
        // A wrong name changes nothing.
        name.map(|name| registry.at(name)).transpose()?;
        kept = super::super::env_keep::update(home, registry, flags.env_keep.as_deref())?;
        // The end that the home had is not that of its next start, also where
        // it has not come to it yet.
        if home.stopped().exists() || Life::is_over(registry) {
            (registry.until_idle_s, registry.while_pid) = (0, None);
        }
        if let Some(text) = &flags.until_idle {
            registry.until_idle_s = time_or_none("--until-idle", text)?;
        }
        if let Some(text) = &flags.while_pid {
            registry.while_pid = owner(text)?;
        }
        let requested = match flags.processes.as_deref() {
            None => registry.processes,
            Some("solo") => Processes::Solo,
            Some("one") => Processes::One,
            Some("each") => Processes::Each,
            Some(other) => return Err(Fail::usage(format!("--processes {other}: one, each or solo"))),
        };
        if requested != registry.processes
            && [requested, registry.processes].contains(&Processes::Solo)
            && home.runs(registry.names().iter().map(String::as_str))
        {
            return Err(Fail::busy("stop --all before changing to or from --processes solo"));
        }
        registry.processes = requested;
        if let Some(text) = &flags.dials {
            registry.dials = dials(text)?;
        }
        Ok(registry.clone())
    })?;
    drop(kept);
    match name {
        Some(name) => place::remove(&home.off(&registry.find(name).ok_or_else(|| Fail::no_machine(name))?.name)),
        None => registry.machines.iter().for_each(|m| place::remove(&home.off(&m.name))),
    }
    place::remove(&home.stopped());
    let new = client::ensure_guard(home).await?;
    if !new && !client::tell(home, &registry).await? {
        return Err(Fail::busy("the guard did not answer the start"));
    }
    drop(turn);
    let name = name.and_then(|name| registry.find(name)).map(|machine| machine.name.clone());
    if !new {
        // One that refused is asked again: somebody may have signed in.
        client::want(home, &registry, name.as_deref()).await;
    }
    if let Some(wait) = wait {
        let names = name.map_or_else(|| registry.names(), |name| vec![name]);
        connected(home, &names, wait, said).await?;
    }
    let line = if new { "started" } else { "runs already" };
    Ok(said.done(json!({"running": true}), &format!("{line}: {}", home.dir.display())))
}

/// Wait until each of `names` is connected, `wait` seconds at most; the
/// first that is not, by its reason.
async fn connected(home: &Home, names: &[String], wait: u64, said: &mut Said<'_>) -> Done<()> {
    let ups = names.iter().map(|name| async move {
        let mut lines = Vec::new();
        let request = binding::request(Some(name), None, &Op::Up { within: Some(wait) });
        let at = Found::Machine(home.clone(), name.clone());
        let within = Some(std::time::Duration::from_secs(wait));
        let up = mux::client::ask(&at, name, &request, within, &mut |line| lines.push(line)).await;
        (name, up.map(drop))
    });
    let failed: Vec<_> = futures_util::future::join_all(ups).await.into_iter().filter(|(_, up)| up.is_err()).collect();
    if !said.json && failed.len() > 1 {
        for (name, up) in &failed[1..] {
            said.note(&format!("{name}: {}", up.as_ref().err().map_or("", |failed| failed.line.as_str())));
        }
    }
    match failed.into_iter().next() {
        Some((name, Err(failed))) => {
            let fail = Fail::said(&failed.why, failed.code);
            Err(Fail { text: format!("{name}: {}", fail.text), ..fail })
        }
        _ => Ok(()),
    }
}

/// `restart`: this program in the place of the one that runs.
pub async fn restart(home: &Home, flags: &HomeFlags, said: &mut Said<'_>) -> Done<i32> {
    let registry = Registry::load(home)?;
    if home.stopped().exists() || !home.runs(registry.names().iter().map(String::as_str)) {
        return start(home, flags, None, None, said).await;
    }
    let took = client::restart(home, &registry).await?;
    let of = |t: &client::Took| t.name.as_ref().map_or_else(String::new, |name| format!("{name}: "));
    let rows: Vec<_> = took.iter().map(|t| json!({"name": t.name, "ok": t.ok, "text": t.text})).collect();
    let failed: Vec<String> = took.iter().filter(|t| !t.ok).map(|t| format!("{}{}", of(t), t.text)).collect();
    let json = said.json;
    for note in took.iter().filter(|t| t.ok && !t.text.is_empty() && !json) {
        said.note(&format!("{}{}", of(note), note.text));
    }
    let also = json!({"running": true, "processes": rows});
    if failed.is_empty() {
        let line = format!("podssh {} serves {} machines", super::version(), registry.machines.len());
        return Ok(said.done(also, &line));
    }
    let fail = Fail::busy(format!("not taken over, the process before goes on: {}", failed.join("; ")));
    Ok(said.failed(&fail, also))
}

pub async fn status(home: &Home, only: Option<&str>, said: &mut Said<'_>) -> Done<i32> {
    let mut registry = Registry::load(home)?;
    if let Some(name) = only {
        let at = registry.at(name)?;
        registry.machines = vec![registry.machines.swap_remove(at)];
    }
    let state = status::collect(home, &registry).await;
    let running = state.running;
    let lines: Vec<String> = state.machines.iter().map(line).collect();
    let fields = serde_json::to_value(&state).map_err(|e| Fail::internal(e.to_string()))?;
    said.done(fields, &lines.join("\n"));
    if !said.json {
        match (running, state.pid) {
            (false, _) => said.note("nothing runs in this home; podssh mux start --all starts it"),
            (true, None) => said.note("no guard runs just now; the machines start one"),
            _ => {}
        }
        let (waiting, hanging) = (state.commands_waiting, state.dials_hanging);
        if waiting > 0 || hanging > 0 {
            said.note(&format!(
                "commands that wait for a connection: {waiting}; dials with no answer for over 10 s: {hanging}"
            ));
        }
    }
    Ok(if running { 0 } else { EX_UNAVAILABLE })
}

/// One machine for a person: name, state, since, round trip, why it waits.
fn line(m: &MachineStatus) -> String {
    let trip = m.round_trip_ms.map_or_else(|| "-".to_string(), |ms| format!("{ms:.0} ms"));
    let since = m.silent_since.as_deref().or(m.since.as_deref()).unwrap_or("-");
    let more = [
        (m.taking_over, "a new process takes over"),
        (m.retiring, "an older process ends its commands"),
        (m.way.as_deref() == Some("fallback"), "over a fallback way"),
    ];
    let hangs = m.dial_hangs_since.as_ref().map(|since| format!("the dial has no answer since {since}"));
    let locked = m.lock_reason.as_ref().map(|why| format!("locked: {why}"));
    let more = more.into_iter().filter(|(is, _)| *is).map(|(_, text)| text.to_string());
    let waits = m.waits_for_road.iter().map(|w| {
        let since = w.since.as_deref().unwrap_or("-");
        crate::mux::engine::told::waits(w.connection, since, w.until.as_deref(), w.commands as usize)
    });
    let notes: Vec<String> =
        locked.into_iter().chain(hangs).chain(m.waiting_reason.clone()).chain(waits).chain(more).collect();
    format!("{}\t{}\t{since}\t{trip}\t{}", m.name, m.state, notes.join("; ")).trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Valid durations still need a representable deadline.
    #[test]
    fn an_idle_limit_must_fit_the_clock() {
        for flag in ["--idle-limit", "--until-idle"] {
            assert_eq!(time_or_none(flag, &u64::MAX.to_string()).unwrap_err().exit, 64);
            for (text, want) in [("0", 0), ("none", 0), ("5m", 300)] {
                assert_eq!(time_or_none(flag, text).unwrap(), want);
            }
        }
    }

    /// A user can choose ten minutes even though that is also the default.
    #[test]
    fn an_explicit_default_silence_limit_survives_a_change() {
        let flags = HomeFlags { silent_limit: Some("10m".into()), ..HomeFlags::default() };
        let chosen = settings(&flags, &More { ahead: None, lock_file: None }, Settings::default()).unwrap();
        let saved = serde_json::to_vec(&chosen).unwrap();
        let read = serde_json::from_slice(&saved).unwrap();
        let changed = settings(&HomeFlags::default(), &More { ahead: Some(2), lock_file: None }, read).unwrap();
        assert_eq!(changed.silent_limit_s, 600);
        assert!(changed.silent_given);
        assert!(!Settings::default().silent_given);
    }
}
