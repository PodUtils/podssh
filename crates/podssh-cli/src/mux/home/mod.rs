//! A home of `podssh mux` (`--home DIR`, or `PODSSH_MUX_HOME`): one
//! installation, with its machines, its tunnels and its processes. One
//! process holds all machines (`host`), each a set of tasks of its own
//! (`machines`), or each machine has one, where the home says so; a guard
//! starts what ended (`guard`); a new version takes over from the one that
//! runs (`takeover`).

pub mod answer;
mod apply;
mod autostart;
pub mod client;
mod cmd;
pub(super) mod cmd_end;
pub mod deleted;
mod drain;
mod guard;
mod host;
mod kids;
mod lifetime;
pub mod listen;
#[cfg(debug_assertions)]
mod live_bytes;
pub mod log;
pub(in crate::mux) mod machines;
#[cfg(debug_assertions)]
pub(crate) mod names_tests;
pub(in crate::mux) mod pending;
pub mod place;
mod process;
pub mod registry;
pub mod slots;
mod spawn;
pub mod status;
mod takeover;
mod tunnel;
pub mod wire;

#[cfg(test)]
mod tests;

use std::io::Write;

use clap::ArgMatches;
use serde_json::Value;

use answer::{Done, Fail, Said};
use place::Home;

use super::{client_exec::batch, MuxArgs};

/// The version that this process says; a test build may say another.
pub fn version() -> String {
    #[cfg(debug_assertions)]
    if let Ok(other) = std::env::var(names_tests::VERSION) {
        return other;
    }
    crate::help::version().to_string()
}

/// The flags of `mux` that belong to a home.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HomeFlags {
    pub json: bool,
    pub all: bool,
    pub env_keep: Option<String>,
    pub host_key: Option<String>,
    pub until_idle: Option<String>,
    pub each: Option<String>,
    pub prune: bool,
    pub replace: bool,
    pub while_pid: Option<String>,
    pub idle_limit: Option<String>,
    pub valid_until: Option<String>,
    pub silent_limit: Option<String>,
    pub dial_limit: Option<String>,
    pub answer_limit: Option<String>,
    pub fallbacks: Vec<String>,
    pub aliases: Vec<String>,
    pub processes: Option<String>,
    /// `--dials N` of `start`.
    pub dials: Option<String>,
    /// `--drain SECONDS` of `remove` and `stop`.
    pub drain: Option<String>,
}

impl HomeFlags {
    pub fn from_matches(m: &ArgMatches) -> HomeFlags {
        let one = |id: &str| m.get_one::<String>(id).cloned();
        let many = |id: &str| m.get_many::<String>(id).map(|v| v.cloned().collect()).unwrap_or_default();
        HomeFlags {
            json: m.get_flag("json"),
            all: m.get_flag("all"),
            env_keep: one("env-keep"),
            host_key: one("host-key"),
            until_idle: one("until-idle"),
            each: one("each"),
            prune: m.get_flag("prune"),
            replace: m.get_flag("replace"),
            while_pid: one("while-pid"),
            idle_limit: one("idle-limit"),
            valid_until: one("valid-until"),
            silent_limit: one("silent-limit"),
            dial_limit: one("dial-limit"),
            answer_limit: one("answer-limit"),
            fallbacks: many("fallback"),
            aliases: many("alias"),
            processes: one("processes"),
            dials: one("dials"),
            drain: one("drain"),
        }
    }
}

/// The subcommands that only a home has.
const OWN: &[&str] = &["apply", "add", "change", "remove", "status", "tunnel", "restart", "autostart", "run", "guard"];

/// Run the command line where it is one of a home; none: it is one of the
/// mux of a single host.
pub fn front(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> Option<i32> {
    let mut sub = args.subcommand.as_deref()?;
    let flags = &args.machines;
    let shared = matches!(sub, "start" | "stop");
    let dir = args.home();
    // A forward of a machine is one of its standing tunnels: it is kept.
    let knows = |name: &str| dir.as_deref().is_some_and(|dir| client::machine_of(dir, name).is_some());
    if sub == "forward" && args.second.as_deref().is_some_and(knows) {
        sub = "tunnel";
    }
    let own = OWN.contains(&sub) || sub == "exec" && (flags.each.is_some() || flags.all);
    // `start` and `stop` of a host that is no machine of the home are those
    // of its engine alone; so are `exec`, `forward`, `check` and `list`.
    if !own && !(shared && dir.as_deref().is_some_and(|dir| for_machines(args, dir))) {
        // `check` has a document of its own.
        let json = flags.json;
        if *flags == (HomeFlags { json, env_keep: flags.env_keep.clone(), ..HomeFlags::default() }) {
            return None;
        }
    }
    let mut sink = std::io::sink();
    let err: &mut dyn Write = if args.ssh.quiet > 0 { &mut sink } else { err };
    let mut said = Said { json: flags.json, out, err };
    if let Some(Err(fail)) = dir.as_deref().map(Home::check_owner) {
        return Some(said.failed(&fail, Value::Null));
    }
    let asked = match &dir {
        None => Err(Fail::usage(format!("give the home of {sub}: --home DIR, or {}", place::HOME_ENV))),
        Some(_) if !own && !shared => {
            Err(Fail::usage(format!("{sub} takes no --json and no flag of the machines of a home")))
        }
        Some(dir) => check(args, sub).map(|()| dir.clone()),
    };
    let done = asked.and_then(|dir| match super::runtime(said.err) {
        Some(runtime) => runtime.block_on(run(args, sub, &dir, &mut said)),
        None => Ok(super::NO_RUNTIME),
    });
    Some(done.unwrap_or_else(|fail| said.failed(&fail, Value::Null)))
}

/// Whether the home at `dir` keeps machines.
pub(in crate::mux) fn has_machines(dir: &std::path::Path) -> bool {
    let read = || registry::Registry::load(&Home::open(dir, false).ok()?).ok();
    read().is_some_and(|registry| !registry.machines.is_empty())
}

/// The refusal of `name`, which no machine of the home at `dir` has, where the
/// home keeps machines or its registry cannot be read.
pub(in crate::mux) fn no_such(dir: &std::path::Path, name: &str) -> Done<()> {
    let Ok(home) = Home::open(dir, false) else { return Ok(()) };
    match registry::Registry::load(&home)?.machines.is_empty() {
        true => Ok(()),
        false => Err(Fail::no_machine(name)),
    }
}

/// Whether `start` or `stop` is for the machines of the home at `dir`: with
/// `--all`, with the name of one, or with no name, which is refused.
fn for_machines(args: &MuxArgs, dir: &std::path::Path) -> bool {
    let Some(name) = args.word.as_deref() else { return true };
    args.machines.all || client::machine_of(dir, name).is_some()
}

/// `--wait`, once it is a number in its range.
fn wait(args: &MuxArgs) -> Done<Option<u64>> {
    match &args.bad_wait {
        Some(text) => Err(Fail::usage(format!("--wait {text}: a number of seconds from 1 to 86400"))),
        None => Ok(args.wait),
    }
}

/// `--drain`, once it is a number in its range.
fn drain(flags: &HomeFlags) -> Done<Option<u64>> {
    let Some(text) = &flags.drain else { return Ok(None) };
    match text.parse().ok().filter(|seconds| *seconds <= 86_400) {
        Some(seconds) => Ok(Some(seconds)),
        None => Err(Fail::usage(format!("--drain {text}: a number of seconds from 0 to 86400"))),
    }
}

/// `--ahead`, once it is a number in its range.
fn ahead(args: &MuxArgs) -> Done<Option<u32>> {
    match &args.bad_ahead {
        Some(text) => Err(Fail::usage(format!("--ahead {text}: a number of sessions from 0 to 8"))),
        None => Ok(args.ahead.and_then(|n| u32::try_from(n).ok())),
    }
}

/// Each flag that the subcommand would not read is refused.
fn check(args: &MuxArgs, sub: &str) -> Done<()> {
    let (flags, ssh) = (&args.machines, &args.ssh);
    let entry: &[&str] = &["add", "change"];
    let forwards = [&ssh.remote_forwards, &ssh.local_forwards, &ssh.dynamic_forwards];
    let mut other = ssh.clone();
    (other.remote_forwards, other.local_forwards, other.dynamic_forwards) = Default::default();
    for (given, flag, takes) in [
        (flags.env_keep.is_some(), "--env-keep", &["start", "add"][..]),
        (flags.host_key.is_some(), "--host-key", entry),
        (flags.until_idle.is_some(), "--until-idle", &["start"][..]),
        (flags.each.is_some(), "--each", &["exec"][..]),
        (flags.prune, "--prune", &["apply"][..]),
        (flags.replace, "--replace", &["add"][..]),
        (flags.while_pid.is_some(), "--while-pid", &["start"][..]),
        (flags.idle_limit.is_some(), "--idle-limit", entry),
        (flags.valid_until.is_some(), "--valid-until", entry),
        (flags.silent_limit.is_some(), "--silent-limit", entry),
        (flags.dial_limit.is_some(), "--dial-limit", entry),
        (flags.answer_limit.is_some(), "--answer-limit", entry),
        (args.ahead.is_some() || args.bad_ahead.is_some(), "--ahead", entry),
        (args.lock_file.is_some(), "--lock-file", entry),
        (args.result.is_some(), "--result", &["exec"]),
        (!flags.fallbacks.is_empty(), "--fallback", entry),
        (!flags.aliases.is_empty(), "--alias", entry),
        (flags.all, "--all", &["start", "stop", "restart", "exec"]),
        (flags.processes.is_some(), "--processes", &["start"]),
        (flags.dials.is_some(), "--dials", &["start"]),
        (forwards.iter().any(|f| !f.is_empty()), "-R, -L and -D", &["tunnel"]),
        (args.wait.is_some() || args.bad_wait.is_some(), "--wait", &["start", "stop", "exec"]),
        (flags.drain.is_some(), "--drain", &["remove", "stop"]),
        (args.id.is_some(), "--id", &["exec"]),
        (args.control_persist.is_some(), "--control-persist", &[]),
        (args.mux_key.is_some(), "--mux-key", &[]),
        (args.no_reconnect, "--no-reconnect", &[]),
        (args.no_start, "--no-start", &["exec", "connect", "ssh-config"]),
    ] {
        if given && !takes.contains(&sub) {
            let for_ = if takes.is_empty() { "start without --home".into() } else { takes.join(" and ") };
            return Err(Fail::usage(format!("{flag} is for {for_}, not for {sub}")));
        }
    }
    other.stdin_null &= sub != "exec";
    if super::connection_flags(&other) || super::given::session_flag(&other).is_some() {
        return Err(Fail::usage(
            "a flag of the connection goes behind --: podssh mux add NAME --host-key KEY -- -p 22 USER@HOST",
        ));
    }
    Ok(())
}

async fn run(args: &MuxArgs, sub: &str, dir: &std::path::Path, said: &mut Said<'_>) -> Done<i32> {
    let flags = &args.machines;
    let more = cmd::More { ahead: ahead(args)?, lock_file: args.lock_file.clone() };
    let words: Vec<String> = args.second.iter().chain(&args.rest).cloned().collect();
    // A question about a home that is not there makes none.
    let home = Home::open(dir, matches!(sub, "add" | "start" | "run" | "guard"))?;
    let name = args.word.as_deref();
    let need = || name.ok_or_else(|| Fail::usage(format!("give the machine: podssh mux {sub} --home DIR NAME")));
    let alone = || match words.first() {
        None => Ok(()),
        Some(word) => Err(Fail::usage(format!("{sub} takes nothing after the name, and got {word:?}"))),
    };
    if !matches!(sub, "add" | "change" | "tunnel" | "exec") {
        alone()?;
    }
    match sub {
        "exec" => {
            if args.id.is_some() || args.result.is_some() || flags.all == flags.each.is_some() {
                return Err(Fail::usage(
                    "exec on many machines takes --each or --all, and neither --result nor --id: each line has its own",
                ));
            }
            let first = name.ok_or_else(|| Fail::usage("give the command: podssh mux exec --each NAMES COMMAND"))?;
            let command = std::iter::once(first.to_string()).chain(words).collect::<Vec<_>>().join(" ");
            let seconds = wait(args)?.unwrap_or(batch::WAIT);
            batch::run(home.started_by_others(args.no_start), flags.each.as_deref(), &command, seconds, said.out)
        }
        "apply" => apply::run(&home, need()?, flags.prune, said).await,
        "add" => cmd::add(&home, flags, &more, need()?, words, said).await,
        "change" => cmd::change(&home, flags, &more, need()?, words, said).await,
        "remove" => cmd_end::remove(&home, need()?, drain(flags)?, said).await,
        "status" => cmd::status(&home, name, said).await,
        "start" | "stop" => {
            let lifetime =
                sub == "start" && name.is_none() && (flags.while_pid.is_some() || flags.until_idle.is_some());
            if (flags.all || lifetime) == name.is_some() {
                return Err(Fail::usage(format!("{sub} takes --all, or the name of one machine")));
            }
            match sub {
                "start" => cmd::start(&home, flags, name, wait(args)?, said).await,
                _ => cmd_end::stop(&home, name, drain(flags)?, wait(args)?, said).await,
            }
        }
        "restart" if name.is_some() => Err(Fail::usage("restart is for the whole home, and takes no name")),
        "restart" => cmd::restart(&home, flags, said).await,
        "autostart" => autostart::run(&home, name, said),
        "tunnel" => tunnels(&home, args, said).await,
        "guard" => Ok(guard::run(home).await),
        _ => {
            let take_over = std::env::var_os(spawn::TAKE_OVER).is_some();
            Ok(host::run(home, name, take_over).await)
        }
    }
}

/// `tunnel add | remove NAME -R SPEC`, `tunnel list [NAME]`.
async fn tunnels(home: &Home, args: &MuxArgs, said: &mut Said<'_>) -> Done<i32> {
    let what = args.word.as_deref().unwrap_or_default();
    if !args.rest.is_empty() {
        return Err(Fail::usage("tunnel takes add, remove or list, then one name"));
    }
    let name = args.second.as_deref();
    match (what, name) {
        ("list", name) => tunnel::list(home, name, said).await,
        ("add" | "remove" | "rm", None) => Err(Fail::usage(format!("podssh mux tunnel {what} NAME -R SPEC"))),
        ("add", Some(name)) => tunnel::add(home, name, &tunnel::asked(&args.ssh)?, said).await,
        ("remove" | "rm", Some(name)) => tunnel::remove(home, name, &tunnel::asked(&args.ssh)?, said).await,
        _ => Err(Fail::usage("tunnel takes add, remove or list: podssh mux tunnel add NAME -R SPEC")),
    }
}
