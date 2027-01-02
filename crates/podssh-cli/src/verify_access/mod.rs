//! `podssh verify-access TARGET` (T-1077, GitHub #371): each road of a
//! target checked from end to end, one road after the other, as `podssh ssh`
//! would take that road alone: the road, the end-to-end channel where it
//! runs one (the node's key, as the channel checked it), the SSH login, and
//! `true` run there, each step with its time. One row for each road
//! (`show`); the exit is 0 when each required road passed, else the code of
//! the first required road that failed. The roads are listed first
//! (`roads`), and each is checked with the connect code of the copies and
//! of `ping` (`check`): no dialer of its own.

mod check;
mod roads;
pub(crate) mod show;

use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::ArgMatches;
use podssh_ssh::Log;

use crate::exitmap::sysexits::{EX_TEMPFAIL, EX_UNAVAILABLE};
use crate::relay_settings::Refusal;
use crate::ssh::args::SshArgs;
use crate::ssh::resolve::{Env, Resolved};
use check::Row;

/// The command's name in its lines.
const VERB: &str = "verify-access";
/// The bound of each road with neither `--timeout` nor `PODSSH_TIMEOUT`.
const ROAD_LIMIT: Duration = Duration::from_secs(60);
/// The longest bound of a road.
const MOST: Duration = Duration::from_secs(600);

/// What `podssh verify-access` was given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerifyArgs {
    /// The connection flags and TARGET, read as `ssh` reads them: the rows
    /// of `verify-access` share their ids.
    pub ssh: SshArgs,
    /// Each `--road`, as given: `ROAD` or `ROAD,ROAD`.
    pub roads: Vec<String>,
    pub json: bool,
    pub timeout: Option<String>,
    /// `(flag as written, what to use instead, why)`, as each verb carries
    /// them, so that a `Refused` row added later refuses.
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl VerifyArgs {
    /// Read the values out of `verify-access`'s matches.
    pub fn from_matches(m: &ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> Self {
        let roads = m.try_get_many::<String>("road").ok().flatten().map(|v| v.cloned().collect()).unwrap_or_default();
        let json = m.try_get_one::<bool>("json").ok().flatten().copied().unwrap_or(false);
        let timeout = m.try_get_one::<String>("timeout").ok().flatten().cloned();
        VerifyArgs { ssh: SshArgs::from_matches(m), roads, json, timeout, refused }
    }
}

/// Why no road could be listed: the code and the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unlisted {
    pub code: i32,
    pub why: String,
}

/// Run `podssh verify-access`; the process exit code. With `--json`, the
/// object comes after a failure too, once TARGET is given.
pub fn run(args: &VerifyArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(target) = args.ssh.destination.as_deref() else {
        return Refusal::usage("give the target: podssh verify-access TARGET").report(VERB, err);
    };
    let found = verified(args);
    // The choice of a road ends with the run.
    crate::ssh::road_only::only(None);
    let code = match &found {
        Ok(rows) => show::exit(rows),
        Err(unlisted) => Refusal { message: unlisted.why.clone(), code: unlisted.code }.report(VERB, err),
    };
    if args.json {
        let _ = writeln!(out, "{}", show::json(target, &found, code));
    } else if let Ok(rows) = &found {
        for line in show::lines(target, rows) {
            let _ = writeln!(out, "{line}");
        }
    }
    code
}

/// The rows of the run, or why there are none: each check of the command
/// line first, before anything connects (64), then TARGET resolved as
/// `podssh ssh` resolves it, its roads listed and checked.
fn verified(args: &VerifyArgs) -> Result<Vec<Row>, Unlisted> {
    let refused = |refusal: Refusal| Unlisted { code: refusal.code, why: refusal.message };
    let named = named(&args.roads).map_err(refused)?;
    let bound = bound(args.timeout.as_deref(), |name| std::env::var(name).ok()).map_err(refused)?;
    crate::pins::apply(args.ssh.relay_addr.as_deref()).map_err(refused)?;
    // `true` needs no terminal and no input.
    let mut ssh = args.ssh.clone();
    ssh.no_tty = true;
    ssh.stdin_null = true;
    let resolved = crate::ssh::consent::resolve("verify-access", &ssh, &Env::from_process(), &mut std::io::stderr())
        .map_err(refused)?;
    if podssh_relay::open::offline() {
        return Err(Unlisted { code: EX_UNAVAILABLE, why: podssh_relay::open::offline_line() });
    }
    checked(&resolved, &named, bound)
}

/// List the roads of `resolved`'s target, then check each, on a runtime of
/// the run's own.
fn checked(resolved: &Resolved, named: &[String], bound: Duration) -> Result<Vec<Row>, Unlisted> {
    let log = Arc::new(Log::new(resolved.options.log_level));
    for note in &resolved.notes {
        log.verbose(note);
    }
    for warning in &resolved.warnings {
        log.warning(warning);
    }
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            let why = format!("could not start the async runtime: {}", podssh_ws::text::said(&e));
            return Err(Unlisted { code: podssh_ssh::EXIT_FAILURE, why });
        }
    };
    // On the heap: the future of a road is large, and Windows gives the main
    // thread 1 MiB of stack.
    let found = runtime.block_on(crate::ssh::transport::settled(Box::pin(each(resolved, named, bound, &log))));
    // A road's dialer may have left a task behind; the checks are done.
    runtime.shutdown_background();
    found
}

/// The rows: each road listed, and checked when it is required.
async fn each(resolved: &Resolved, named: &[String], bound: Duration, log: &Arc<Log>) -> Result<Vec<Row>, Unlisted> {
    let listed = roads::list(resolved, log).await?;
    if let Some(stray) = named.iter().find(|id| !listed.iter().any(|road| &road.id == *id)) {
        let have: Vec<&str> = listed.iter().map(|road| road.id.as_str()).collect();
        let why = format!("--road {stray}: not a road of this target; its roads: {}", have.join(", "));
        return Err(Unlisted { code: crate::exitmap::sysexits::EX_USAGE, why });
    }
    let race = roads::raced(resolved);
    let mut rows = Vec::new();
    for road in &listed {
        let asked = named.contains(&road.id);
        if !named.is_empty() && !asked {
            continue;
        }
        let mut row = Row::listed(road, asked || !road.fallback);
        if !row.required {
            rows.push(row);
            continue;
        }
        // The list's read of a node's road reached its far end, or said why not.
        if let Some(Err(why)) = &road.read {
            (row.checked, row.step) = (true, Some(check::Step::Reach));
            row.fail(EX_UNAVAILABLE, why.clone());
            rows.push(row);
            continue;
        }
        crate::ssh::road_only::only(race.then_some(road.id.as_str()));
        let one = roads::alone(resolved, &road.id);
        let started = Instant::now();
        let ended = tokio::time::timeout(bound, Box::pin(check::run(&one, &mut row, started, log))).await;
        if ended.is_err() {
            let step = row.step.map_or("the start", check::Step::word);
            row.fail(EX_TEMPFAIL, format!("the bound of {} passed at the step {step}", crate::cp::words::limit(bound)));
        }
        rows.push(row);
    }
    crate::ssh::road_only::only(None);
    Ok(rows)
}

/// The words of `--road`, each once in the order given: each a word of a
/// road ([`crate::ssh::road_only::KNOWN`]), else refused before anything
/// connects (64).
fn named(given: &[String]) -> Result<Vec<String>, Refusal> {
    let mut out: Vec<String> = Vec::new();
    for word in given.iter().flat_map(|value| value.split(',')).map(str::trim) {
        if word.is_empty() {
            return Err(Refusal::usage("--road: an empty word; give ROAD, or ROAD,ROAD"));
        }
        if !crate::ssh::road_only::KNOWN.contains(&word) {
            let known = crate::ssh::road_only::KNOWN.join(", ");
            return Err(Refusal::usage(format!("--road {word}: no road has that word; the words: {known}")));
        }
        if !out.iter().any(|kept| kept == word) {
            out.push(word.to_string());
        }
    }
    Ok(out)
}

/// Each road's bound: `--timeout`, else `PODSSH_TIMEOUT`, else
/// [`ROAD_LIMIT`]; a flag past [`MOST`] is refused, a variable past it held
/// to it.
fn bound(flag: Option<&str>, var: impl Fn(&str) -> Option<String>) -> Result<Duration, Refusal> {
    let given = crate::non_interactive::optional_timeout(flag, var).map_err(|refusal| {
        // Its words name podssh already; `report` names the command.
        let message = refusal.message.trim_start_matches("podssh: ").to_string();
        Refusal { message, code: refusal.fault.code() }
    })?;
    match given {
        Some(limit) if limit > MOST && flag.is_some() => {
            Err(Refusal::usage(format!("--timeout: at most {} s for each road", MOST.as_secs())))
        }
        Some(limit) => Ok(limit.min(MOST)),
        None => Ok(ROAD_LIMIT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exitmap::sysexits::{EX_CONFIG, EX_USAGE};

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| w.to_string()).collect()
    }

    /// Each value of --road is split at commas, each word once in order;
    /// an empty word or one that names no road is a usage error.
    #[test]
    fn the_words_of_road_are_checked_before_anything_connects() {
        assert_eq!(named(&words(&["pair", "iroh,pair", " derp "])).unwrap(), words(&["pair", "iroh", "derp"]));
        assert_eq!(named(&[]).unwrap(), Vec::<String>::new());
        for (bad, said) in [("nosuch", "no road has that word"), ("pair,", "an empty word"), ("", "an empty word")] {
            let refusal = named(&words(&[bad])).unwrap_err();
            assert_eq!(refusal.code, EX_USAGE, "{bad:?}");
            assert!(refusal.message.contains(said), "{bad:?}: {}", refusal.message);
        }
    }

    /// The bound: the flag, else the variable, else 60 s; a flag past 10
    /// minutes is refused (64), a variable past it held to it, and a bad
    /// variable is a setting that cannot be used (78).
    #[test]
    fn each_road_has_its_bound() {
        let none = |_: &str| None;
        let var = |value: &'static str| move |name: &str| (name == "PODSSH_TIMEOUT").then(|| value.to_string());
        assert_eq!(bound(None, none).unwrap(), ROAD_LIMIT);
        assert_eq!(bound(Some("30s"), none).unwrap(), Duration::from_secs(30));
        assert_eq!(bound(None, var("2m")).unwrap(), Duration::from_secs(120));
        assert_eq!(bound(Some("5s"), var("2m")).unwrap(), Duration::from_secs(5), "the flag first");
        assert_eq!(bound(None, var("1h")).unwrap(), MOST);
        assert_eq!(bound(Some("11m"), none).unwrap_err().code, EX_USAGE);
        assert_eq!(bound(Some("0"), none).unwrap_err().code, EX_USAGE);
        assert_eq!(bound(None, var("soon")).unwrap_err().code, EX_CONFIG);
    }
}
