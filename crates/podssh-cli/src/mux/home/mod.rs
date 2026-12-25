//! A home of `podssh mux` (`--home DIR`, or `PODSSH_MUX_HOME`): one
//! installation, with its machines, its tunnels and its processes. Each
//! machine has a process of its own (`life`), so one that fails takes no
//! other with it; a guard over them (`guard`) starts each one again; a new
//! version takes over machine by machine (`takeover`).
//!
//! The engine of a machine's process, which holds the connection, is behind
//! the trait `engine::Engine`.

pub mod answer;
mod autostart;
pub mod client;
mod cmd;
pub mod engine;
mod engine_stub;
mod guard;
mod kids;
mod life;
pub mod listen;
pub mod log;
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
use std::path::PathBuf;

use clap::ArgMatches;
use serde_json::Value;

use answer::{Done, Fail, Said};
use place::Home;

use super::MuxArgs;

/// The version that this process says; a test build may say another.
pub fn version() -> String {
    #[cfg(debug_assertions)]
    if let Ok(other) = std::env::var("PODSSH_MUX_TEST_VERSION") {
        return other;
    }
    crate::help::version().to_string()
}

/// The flags of `mux` that belong to a home.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HomeFlags {
    pub home: Option<String>,
    pub json: bool,
    pub all: bool,
    pub host_key: Option<String>,
    pub silent_limit: Option<String>,
    pub dial_limit: Option<String>,
    pub spares: Option<String>,
    pub fallbacks: Vec<String>,
    pub aliases: Vec<String>,
}

impl HomeFlags {
    pub fn from_matches(m: &ArgMatches) -> HomeFlags {
        let one = |id: &str| m.get_one::<String>(id).cloned();
        let many = |id: &str| m.get_many::<String>(id).map(|v| v.cloned().collect()).unwrap_or_default();
        HomeFlags {
            home: one("home"),
            json: m.get_flag("json"),
            all: m.get_flag("all"),
            host_key: one("host-key"),
            silent_limit: one("silent-limit"),
            dial_limit: one("dial-limit"),
            spares: one("spares"),
            fallbacks: many("fallback"),
            aliases: many("alias"),
        }
    }
}

/// The subcommands that only a home has.
const OWN: &[&str] = &["add", "change", "remove", "status", "tunnel", "restart", "autostart", "run", "guard"];

/// Run the command line where it is one of a home; none: it is one of the
/// mux of a single host.
pub fn front(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> Option<i32> {
    let sub = args.subcommand.as_deref()?;
    let own = OWN.contains(&sub);
    let flags = &args.home;
    let dir = flags.home.clone().map(PathBuf::from).or_else(|| {
        let given = std::env::var_os(place::HOME_ENV).filter(|v| !v.is_empty()).map(PathBuf::from);
        given.filter(|_| own || matches!(sub, "start" | "stop"))
    });
    let mut sink = std::io::sink();
    let err: &mut dyn Write = if args.ssh.quiet > 0 { &mut sink } else { err };
    let mut said = Said { json: flags.json, out, err };
    let asked = match &dir {
        // Each flag of a home on the mux of one host would be a silent no-op.
        None if !own && *flags == HomeFlags::default() && args.ssh.remote_forwards.is_empty() => return None,
        None => Err(Fail::usage(format!("give the home of {sub}: --home DIR, or {}", place::HOME_ENV))),
        Some(_) if !own && !matches!(sub, "start" | "stop") => {
            let text = format!("{sub} does not take --home in this build: the engine of a home is not in it");
            Err(Fail { kind: answer::Kind::Refused, ..Fail::internal(text) })
        }
        Some(dir) => check(args, sub).map(|()| dir.clone()),
    };
    let done = asked.and_then(|dir| match super::runtime(said.err) {
        Some(runtime) => runtime.block_on(run(args, sub, &dir, &mut said)),
        None => Ok(super::NO_RUNTIME),
    });
    Some(done.unwrap_or_else(|fail| said.failed(&fail, Value::Null)))
}

/// Each flag that the subcommand would not read is refused.
fn check(args: &MuxArgs, sub: &str) -> Done<()> {
    let (flags, ssh) = (&args.home, &args.ssh);
    let entry: &[&str] = &["add", "change"];
    let forwards = [&ssh.remote_forwards, &ssh.local_forwards, &ssh.dynamic_forwards];
    let mut other = ssh.clone();
    (other.remote_forwards, other.local_forwards, other.dynamic_forwards) = Default::default();
    for (given, flag, takes) in [
        (flags.host_key.is_some(), "--host-key", entry),
        (flags.silent_limit.is_some(), "--silent-limit", entry),
        (flags.dial_limit.is_some(), "--dial-limit", entry),
        (flags.spares.is_some(), "--spares", entry),
        (!flags.fallbacks.is_empty(), "--fallback", entry),
        (!flags.aliases.is_empty(), "--alias", entry),
        (flags.all, "--all", &["start", "stop", "restart"]),
        (forwards.iter().any(|f| !f.is_empty()), "-R, -L and -D", &["tunnel"]),
        (args.control_persist.is_some(), "--control-persist", &[]),
    ] {
        if given && !takes.contains(&sub) {
            let for_ = if takes.is_empty() { "start without --home".into() } else { takes.join(" and ") };
            return Err(Fail::usage(format!("{flag} is for {for_}, not for {sub}")));
        }
    }
    if super::connection_flags(&other) || ssh.tty > 0 || ssh.stdin_null {
        return Err(Fail::usage(
            "a flag of the connection goes behind --: podssh mux add NAME --host-key KEY -- -p 22 USER@HOST",
        ));
    }
    Ok(())
}

async fn run(args: &MuxArgs, sub: &str, dir: &std::path::Path, said: &mut Said<'_>) -> Done<i32> {
    let flags = &args.home;
    let words: Vec<String> = args.second.iter().chain(&args.rest).cloned().collect();
    // A question about a home that is not there makes none.
    let home = Home::open(dir, matches!(sub, "add" | "start" | "run" | "guard"))?;
    let name = args.word.as_deref();
    let need = || name.ok_or_else(|| Fail::usage(format!("give the machine: podssh mux {sub} --home DIR NAME")));
    let alone = || match words.first() {
        None => Ok(()),
        Some(word) => Err(Fail::usage(format!("{sub} takes nothing after the name, and got {word:?}"))),
    };
    if !matches!(sub, "add" | "change" | "tunnel") {
        alone()?;
    }
    match sub {
        "add" => cmd::add(&home, flags, need()?, words, said).await,
        "change" => cmd::change(&home, flags, need()?, words, said).await,
        "remove" => cmd::remove(&home, need()?, said).await,
        "status" => cmd::status(&home, name, said).await,
        "start" | "stop" => {
            if flags.all == name.is_some() {
                return Err(Fail::usage(format!("{sub} takes --all, or the name of one machine")));
            }
            match sub {
                "start" => cmd::start(&home, name, said).await,
                _ => cmd::stop(&home, name, said).await,
            }
        }
        "restart" if name.is_some() => Err(Fail::usage("restart is for the whole home, and takes no name")),
        "restart" => cmd::restart(&home, said).await,
        "autostart" => autostart::run(&home, name, said),
        "tunnel" => tunnels(&home, args, said).await,
        "guard" => Ok(guard::run(home).await),
        _ => {
            let take_over = std::env::var_os(spawn::TAKE_OVER).is_some();
            Ok(life::run::<engine_stub::Stub>(home, need()?, take_over).await)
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
        ("add" | "remove", None) => Err(Fail::usage(format!("podssh mux tunnel {what} NAME -R SPEC"))),
        ("add", Some(name)) => tunnel::add(home, name, &tunnel::asked(&args.ssh)?, said).await,
        ("remove", Some(name)) => tunnel::remove(home, name, &tunnel::asked(&args.ssh)?, said).await,
        _ => Err(Fail::usage("tunnel takes add, remove or list: podssh mux tunnel add NAME -R SPEC")),
    }
}
