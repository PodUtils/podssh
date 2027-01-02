//! `podssh each HOSTS -- COMMAND` (T-183): one command on many hosts at
//! once. Each host is resolved as `podssh ssh` resolves its destination,
//! before anything connects, so that a bad host fails the run with 64 and
//! nothing has run anywhere. Then one runtime runs a task for each host,
//! `--parallel` at once ([`fan`]), each on the road and the SSH client of
//! `podssh ssh` ([`host`]), with no terminal, no implicit input and no prompt.
//!
//! **Each line names its host.** The far output becomes lines that start
//! with `HOST: ` on stdout and stderr, and podssh's own messages of a host
//! start with `podssh: HOST: `; with `--output-dir` the bytes go unchanged
//! into a host's files ([`out`]). A summary on stderr gives each host and
//! its status.
//!
//! **The exit status** is the largest of the hosts': 0 only when each host
//! gave 0, and 255 when one could not connect or log in, as `podssh ssh`
//! exits. A usage error is 64 and a bad setting 78, before anything
//! connects; a file of `--output-dir` that cannot be made is 73.
//!
//! **A record for a program** ([`record`], T-484): with `--result-file
//! FILE` one JSON object in FILE at the end, each host's status, failure,
//! bytes and relay in it, the lines as they are; with `--json` the same
//! object on stdout, each host's streams in its record and no line with a
//! label.

// `--interactive`: each line typed to the shells of many hosts (T-185).
pub mod broadcast;
pub mod fan;
mod host;
pub(crate) use host::names_port;
pub mod input;
mod limits;
pub mod out;
pub(crate) mod record;
pub mod source;
pub mod watch;

// A host's line without the host that a prefix names already (T-981),
// for each verb that says a host before its line.
pub(crate) use host::unlabeled;

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use clap::ArgMatches;
use podssh_ssh::LogLevel;

use crate::relay_settings::Refusal;
use crate::snippets::Asking;
use crate::ssh::args::SshArgs;
use crate::ssh::resolve::Env;
use fan::Ended;
use host::Plan;
use out::Place;

/// `--parallel` when it is not given.
pub const PARALLEL: usize = 8;
/// The most hosts at once that `--parallel` takes.
pub const MOST_AT_ONCE: usize = 64;

/// `each`'s command line as parsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EachArgs {
    /// The hosts, as typed.
    pub hosts: Option<String>,
    /// The connection flags and the command, read as `ssh` reads them:
    /// `each`'s rows share their ids. The destination is each host in turn.
    pub ssh: SshArgs,
    pub input: input::Files,
    /// `--parallel N`, as typed.
    pub parallel: Option<String>,
    pub fail_fast: bool,
    pub output_dir: Option<String>,
    /// `--json`: the record on stdout (T-484); `--result-file` is read
    /// with the connection flags, as `ssh`'s.
    pub json: bool,
    pub timeout: Option<String>,
    pub host_timeout: Option<String>,
    pub source: source::Source,
    pub watch: watch::Settings,
    pub jsonl: bool,
    /// `--interactive` and `--confirm` (T-185), and `--stop-key` (T-322).
    pub interactive: bool,
    pub confirm: bool,
    pub stop_key: Option<String>,
    /// `(flag as written, what to use instead, why)`, as each verb carries
    /// them, so that a `Refused` row added later refuses.
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl EachArgs {
    /// Read the values out of `each`'s matches.
    pub fn from_matches(m: &ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> Self {
        let one = |id: &str| {
            if m.try_contains_id(id).unwrap_or(false) {
                m.get_one::<String>(id).cloned()
            } else {
                None
            }
        };
        let flag = |id: &str| m.try_get_one::<bool>(id).ok().flatten().copied().unwrap_or(false);
        EachArgs {
            hosts: one("hosts"),
            input: crate::each::input::Files { script: one("script"), stdin: one("stdin"), lf: flag("lf") },
            ssh: SshArgs::from_matches(m),
            parallel: one("parallel"),
            fail_fast: flag("fail-fast"),
            output_dir: one("output-dir"),
            timeout: one("timeout"),
            host_timeout: one("host-timeout"),
            source: source::Source { all: flag("all"), home: one("home"), file: one("hosts-file") },
            watch: watch::Settings { interval: one("watch"), hook: one("hook"), disk: one("disk-limit") },
            jsonl: flag("jsonl"),
            json: flag("json"),
            interactive: flag("interactive"),
            confirm: flag("confirm"),
            stop_key: one("stop-key"),
            refused,
        }
    }
}

/// The value of `--parallel`: 1 to [`MOST_AT_ONCE`], else a refusal.
pub fn parallel(text: Option<&str>) -> Result<usize, String> {
    let Some(text) = text else { return Ok(PARALLEL) };
    match text.parse::<usize>() {
        Ok(n) if (1..=MOST_AT_ONCE).contains(&n) => Ok(n),
        _ => Err(format!("--parallel {text}: give a number of hosts from 1 to {MOST_AT_ONCE}")),
    }
}

/// Run `podssh each`; the process exit code. With `--json` the record goes
/// to `out`, the hosts' lines nowhere (T-484).
pub fn run_each(args: &EachArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut args = args.clone();
    let env = Env::from_process();
    let inventory = match source::select(&mut args, &env) {
        Ok(inventory) => inventory,
        Err(e) => return Refusal::usage(e).report("each", err),
    };
    let watch = match watch::Watch::prepare(&mut args) {
        Ok(w) => w,
        Err(e) => return Refusal::usage(e).report("each", err),
    };
    let bytes = match args.input.prepare(&mut args.ssh, err) {
        Ok(b) => b,
        Err(e) => return Refusal::usage(e).report("each", err),
    };
    let args = &args;
    let usage = |err: &mut dyn Write, why: String| Refusal::usage(why).report("each", err);
    if args.ssh.result_file.as_deref() == Some("-") {
        return usage(err, "--result-file -: stdout carries the hosts' lines; name a file, or give --json".into());
    }
    // An empty name is no directory: the files would land in the working
    // one, which nobody named (T-1061).
    if args.output_dir.as_deref().is_some_and(str::is_empty) {
        return usage(err, "--output-dir: an empty name is no directory; give . for this one".into());
    }
    // A record that could not be written at the end: refused before
    // anything connects, as a copy refuses it (T-928, T-977).
    if let Some(why) = args.ssh.result_file.as_deref().and_then(crate::ssh::result::no_place) {
        let _ = writeln!(err, "podssh each: {why}.\n  Nothing has been attempted.");
        return crate::exitmap::Fault::CantCreate.code();
    }
    if args.json && args.jsonl {
        return usage(err, "choose --json or --jsonl".into());
    }
    let limits = match limits::Limits::read(args) {
        Ok(l) => l,
        Err(e) => return usage(err, e),
    };
    if inventory.is_none() && args.hosts.is_none() {
        return usage(err, "give the hosts and the command: podssh each HOSTS -- COMMAND".into());
    };
    // `-o RemoteCommand=COMMAND` is a command too, the one that the host
    // picker's several hosts can carry (T-864).
    if !crate::ssh::picker::given_command(&args.ssh) {
        return usage(err, "give the command to run on each host: podssh each HOSTS -- COMMAND".into());
    }
    let parallel = match parallel(args.parallel.as_deref()) {
        Ok(n) => n,
        Err(why) => return usage(err, why),
    };
    if let Err(refusal) = crate::pins::apply(args.ssh.relay_addr.as_deref()) {
        return refusal.report("each", err);
    }
    // The hosts, their braces and groups expanded (T-184), then each host
    // before anything connects: a bad one fails the run, and nothing has
    // run anywhere. A snippet (T-187) goes through as written, and its
    // values go in for each host.
    let chosen = match crate::snippets::choose(&args.ssh, &env.settings.snippets) {
        Ok(chosen) => chosen,
        Err(refusal) => return refusal.report("each", err),
    };
    let ssh = chosen.as_ref().map_or(&args.ssh, |(ssh, _)| ssh);
    let labels = match &inventory {
        Some((_, registry)) => registry.names(),
        None => match crate::hosts::expand(args.hosts.as_deref().unwrap_or_default(), &env.settings.groups) {
            Ok(labels) => labels,
            Err(refusal) => return refusal.report("each", err),
        },
    };
    let mut plans = Vec::with_capacity(labels.len());
    for (index, label) in labels.iter().enumerate() {
        let home = inventory.as_ref().map(|(home, registry)| home.at_revision(registry.machines[index].revision));
        match host::plan(label, ssh, &env, home) {
            Ok(plan) => plans.push(plan),
            Err(refusal) => return refusal.report("each", err),
        }
    }
    // Shown and asked once for all the hosts, before a file is made.
    if let Some((_, snippet)) = &chosen {
        let asking = Asking {
            yes: args.ssh.yes,
            quiet: plans.iter().all(|p| p.resolved.options.log_level < LogLevel::Info),
            batch: plans.iter().any(|p| p.batch_mode),
        };
        let runs = plans.iter_mut().map(|p| (p.label.clone(), &mut p.resolved)).collect();
        if let Err(refusal) = crate::snippets::settle("each", snippet, runs, asking, err) {
            return refusal.report("each", err);
        }
    }
    let files = match out::prepare(&labels, args.output_dir.as_deref()) {
        Ok(files) => files,
        Err(refusal) => return refusal.report("each", err),
    };
    say_once(&plans);
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(err, "podssh each: could not start the async runtime: {}", podssh_ws::text::said(&e));
            return podssh_ssh::EXIT_FAILURE;
        }
    };
    if let Some(w) = watch {
        let code = runtime.block_on(Box::pin(watch::run(w, &plans, parallel, limits, args.jsonl, out)));
        runtime.shutdown_background();
        return code;
    }
    // What each host's session did, for the record (T-484).
    let ran: Vec<Mutex<Option<host::Ran>>> = plans.iter().map(|_| Mutex::new(None)).collect();
    // On the heap: the future of each host is large, and Windows gives the
    // main thread 1 MiB of stack.
    let spread = Spread {
        bytes: bytes.as_deref(),
        plans: &plans,
        ran: &ran,
        parallel,
        fail_fast: args.fail_fast,
        json: args.json || args.jsonl,
        retain: args.ssh.result_file.is_some(),
        limits,
        lines: args.jsonl.then_some(out as &mut dyn Write),
        dir: args.output_dir.as_deref().map(Path::new),
    };
    let (ends, mut unwritten) = runtime.block_on(Box::pin(fan_out(spread, files)));
    // A read of a helper thread may still wait; the run is over.
    runtime.shutdown_background();
    if plans.iter().any(|p| p.resolved.options.log_level > LogLevel::Quiet) {
        for line in fan::report(&labels, &ends, limits.whole.is_some_and(|d| tokio::time::Instant::now() >= d)) {
            let _ = writeln!(err, "podssh each: {line}");
        }
    }
    // The hosts' statuses are theirs; a host with no session is podssh's
    // failure (T-195).
    if !ends.iter().any(|end| matches!(end, Ended::Failed(_))) {
        crate::error_program::not_a_failure();
    }
    let mut code = fan::exit_status(&ends);
    if ends.contains(&Ended::NotStarted) && code == 0 {
        code = 255;
    }
    // The hosts' lines that stdout did not take: 74 where each host gave 0,
    // as `podssh ssh` gives it; a host's own status stays (T-1130).
    let ioerr = crate::exitmap::ioerr();
    if unwritten.is_some() && code == 0 {
        code = ioerr;
    }
    if args.json || args.ssh.result_file.is_some() {
        let dir = args.output_dir.as_deref().map(Path::new);
        // With --json and no --output-dir, each record has its streams, a
        // host that did not start too (empty: T-982).
        let streams = (args.json || args.jsonl) && dir.is_none();
        let hosts = plans.iter().zip(&ends).zip(&ran).map(|((plan, ended), ran)| {
            let ran = ran.lock().unwrap_or_else(|e| e.into_inner()).take();
            let files = dir.map(|dir| out::paths(dir, &plan.label));
            record::host(&plan.label, &host::destination(plan), ended, ran.as_ref(), files.as_ref(), streams)
        });
        let mut object = record::object(code, hosts.collect(), &ends);
        // --json's record first, so that the file of --result-file says the
        // exit of a record that stdout refused (T-1130).
        if args.json {
            let wrote = writeln!(out, "{object}").and_then(|()| out.flush()).and_then(|()| {
                // The runtime's /dev/null in place of a closed stdout takes the
                // record for written (T-1291).
                match crate::output::stdout_closed() {
                    true => Err(std::io::Error::other("stdout is closed")),
                    false => Ok(()),
                }
            });
            if let Some(e) = wrote.err().filter(crate::output::failed) {
                if code == 0 {
                    code = ioerr;
                    object["exit"] = code.into();
                }
                unwritten.get_or_insert(e);
            }
        }
        // A run whose hosts each gave 0, and whose record is missing, does
        // not end 0 (T-928, T-977).
        if let Some(path) = &args.ssh.result_file
            && !crate::ssh::result::write("each", path, &object, err)
            && code == 0
        {
            code = crate::exitmap::Fault::CantCreate.code();
        }
    }
    if let Some(e) = unwritten {
        let _ = writeln!(err, "podssh each: the output could not be written: {}", podssh_ws::text::said(&e));
    }
    code
}

/// The notes and the warnings of the hosts, each text once, with its host:
/// the same warning of fifty hosts is one line.
fn say_once(plans: &[Plan]) {
    let mut said: Vec<&str> = Vec::new();
    for plan in plans {
        for note in &plan.resolved.notes {
            if !said.contains(&note.as_str()) {
                said.push(note);
                plan.log.verbose(note);
            }
        }
        for warning in &plan.resolved.warnings {
            if !said.contains(&warning.as_str()) {
                said.push(warning);
                plan.log.warning(warning);
            }
        }
    }
}

/// What the fan-out takes: the hosts, a place for what each did, and the
/// flags of the fan-out.
struct Spread<'a> {
    retain: bool,
    limits: limits::Limits,
    lines: Option<&'a mut dyn Write>,
    dir: Option<&'a Path>,
    bytes: Option<&'a [u8]>,
    plans: &'a [Plan],
    ran: &'a [Mutex<Option<host::Ran>>],
    parallel: usize,
    fail_fast: bool,
    /// `--json`: each host's streams go into its record, not into lines.
    json: bool,
}

/// The fan-out, with one writer for the lines of each host: the ends of
/// the hosts, and the first failure of stdout ([`out::writer`]).
async fn fan_out(spread: Spread<'_>, files: Vec<Option<out::Files>>) -> (Vec<Ended>, Option<std::io::Error>) {
    let Spread { retain, limits, lines, dir, bytes, plans, ran, parallel, fail_fast, json } = spread;
    if let Some(first) = plans.first() {
        let token = host::first_token(&first.resolved, &first.log);
        if let Some((at, _)) = limits.next() {
            let _ = tokio::time::timeout_at(at, token).await;
        } else {
            token.await;
        }
    }
    let (to, pieces) = tokio::sync::mpsc::channel(64);
    let writer = tokio::spawn(out::writer(pieces));
    let mut files = files;
    let stream_only = lines.is_some() && !retain;
    let output = std::cell::RefCell::new((lines, None));
    let file_error = std::cell::Cell::new(None);
    let emit = |i: usize, end: &Ended, did: Option<&host::Ran>| {
        if let Some(why) = did.and_then(|ran| ran.output_error.as_ref()) {
            file_error.set(Some(std::io::Error::other(format!("{}: {why}", plans[i].label))));
        }
        let mut state = output.borrow_mut();
        let (Some(to), failure) = &mut *state else { return };
        if failure.is_some() {
            return;
        }
        let plan = &plans[i];
        let paths = dir.map(|d| out::paths(d, &plan.label));
        let obj = record::host(&plan.label, &host::destination(plan), end, did, paths.as_ref(), dir.is_none());
        *failure = writeln!(to, "{obj}").and_then(|_| to.flush()).err();
    };
    let ends = fan::fan_out(plans.len(), parallel, fail_fast, move |i| {
        let place = match files[i].take() {
            Some(files) => Place::Files(files),
            None if json => Place::Kept,
            None => Place::Lines { label: plans[i].label.clone(), to: to.clone() },
        };
        async move {
            if limits.whole.is_some_and(|d| tokio::time::Instant::now() >= d) {
                return Ended::NotStarted;
            }
            let (ended, did) = host::ran(&plans[i], place, bytes, limits.next()).await;
            emit(i, &ended, Some(&did));
            if !stream_only {
                *ran[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(did);
            }
            ended
        }
    })
    .await;
    // Each sender is gone with the closure: the writer ends with the last line.
    for (i, end) in ends.iter().enumerate() {
        if *end == Ended::NotStarted {
            emit(i, end, None);
        }
    }
    let unwritten = writer.await.ok().flatten().or(output.into_inner().1).or(file_error.into_inner());
    (ends, unwritten)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_is_one_to_64() {
        assert_eq!(parallel(None), Ok(PARALLEL));
        assert_eq!(parallel(Some("1")), Ok(1));
        assert_eq!(parallel(Some("64")), Ok(64));
        for bad in ["0", "65", "-1", "x", ""] {
            assert!(parallel(Some(bad)).is_err(), "{bad:?}");
        }
    }
}
