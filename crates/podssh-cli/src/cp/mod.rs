//! `podssh cp` and `podssh mv`: files between this host and a server, over
//! SFTP (T-133), or by exec when the server has no SFTP ([`byexec`]); `mv`
//! removes each source once its copy is verified ([`moving`], T-138). A copy
//! whose connection breaks goes on over a new one, at its offset
//! ([`resume`], T-136).
//!
//! **The destination's name never holds a file that was not verified**
//! ([`transfer`]): the bytes go to a temporary name beside it, the SHA-256 of
//! what was sent is compared with the far side's, and only then is the file
//! renamed onto the destination. The whole copy, the login included, has the
//! `--timeout` deadline.
//!
//! **Exit codes are sysexits**, as `proxy`'s: 64 a usage error; 66 a source
//! that is missing or cannot be read, or that changed during a move; 69 no
//! server to copy with (the relay or the host cannot be reached, or the
//! server has neither SFTP nor a copy by exec); 70 a copy that went wrong
//! (the digests differ, the session broke), or a verified move whose source
//! could not be removed; 73 a destination that cannot be written; 75 the
//! `--timeout` passed; 77 a login or a host key refused; 78 a setting of the
//! environment. With several files, the first failure's code.

mod across;
mod again;
pub(crate) mod bits;
pub mod byexec;
pub(crate) mod bysftp;
pub(crate) mod chunks;
pub mod clobber;
pub mod delta;
pub(crate) mod digest;
// The files that an earlier run of the same command did (T-1309).
mod earlier;
// A dry run's plan (T-924, T-934).
pub mod dry;
mod finish;
pub mod gauge;
pub mod in_place;
// One file into a session's inbox on the host (T-1172).
mod inbox;
// Where several sources go (T-935).
mod into;
// What a copy of many files has done, for the same command again (T-1309).
mod journal;
mod lanes;
pub(crate) mod link;
pub mod meta;
mod mirror;
mod moving;
// mv -r of a directory within one server (T-933).
mod moving_dir;
// Further connections for a large file (`--connections`, T-1309).
pub mod more;
pub mod operand;
mod outcome;
// How long a copy waits for its way after a break (T-1309).
pub mod patience;
pub(crate) mod pipe;
mod pieces;
pub mod plan;
pub mod rate;
mod report;
// `--result-file` of the copies, and its parts that `run` and `sftp` take
// (T-486).
mod remote_glob;
pub(crate) mod result;
pub(crate) mod resume;
pub(crate) mod session;
mod signals;
// From one server to another with no file here (T-1425).
mod stream;
mod stream_tree;
// Many small files at once over one SFTP session (T-1309).
mod small;
// A destination that is a device or a FIFO: written into, never replaced
// (T-1038).
pub(crate) mod special;
pub(crate) mod summary;
pub(crate) mod sync;
pub(crate) mod transfer;
pub mod tree;
pub(crate) mod tree_conn;
mod tree_copy;
// The far directories and links of a tree, many at once (T-1309).
mod tree_dirs;
mod tree_down;
mod tree_items;
mod tree_walk;
// The words of the lines: the system's, a bound, the partial copies (T-929,
// T-931).
pub(crate) mod words;

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use clap::ArgMatches;
use podssh_ssh::outcome::Scope;
use podssh_ssh::Log;

use crate::exitmap::sysexits::EX_DATAERR;
use crate::exitmap::Fault;
use crate::relay_settings::Refusal;
use crate::ssh::args::SshArgs;
use crate::ssh::resolve::{self, Env, Resolved};
use moving::After;
use operand::{Operand, Remote};
use outcome::Outcome;
use plan::{Direction, Plan};
use report::report;
use result::Did;
use session::session;
use transfer::Failed;

// The tests of several files at once read the default (T-474).
pub use pipe::FILES_AT_ONCE;
// The signals that end a run, which `edit` and `sftp` wait for too.
pub(crate) use signals::{interrupted, signalled, EXIT_INTERRUPTED, EXIT_TERMINATED};

/// `cp`'s or `mv`'s command line as parsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CpArgs {
    /// SRC... DST, as typed.
    pub paths: Vec<String>,
    /// The connection flags, read as `ssh` reads them: `cp`'s rows share
    /// their ids. The destination comes from the operands.
    pub ssh: SshArgs,
    /// `mv`: each source goes once its copy is verified.
    pub moving: bool,
    /// The verb that the user typed, for messages: `cp`, `mv` or `scp`.
    pub verb: &'static str,
    /// scp's `-X NAME=VALUE`, for its SFTP requests (T-140).
    pub sftp_options: Vec<String>,
    /// `--parallel K` of `cp` and `mv`: the files at once and the tasks of
    /// one file (T-141, T-297); with none, [`FILES_AT_ONCE`] files (T-474).
    pub parallel: Option<String>,
    /// `--connections K` and `--retry-for DURATION` (T-1309).
    pub connections: Option<String>,
    pub retry_for: Option<String>,
    /// `--delta` of `cp` and `mv`: only the blocks that changed (T-142).
    pub delta: bool,
    /// `-r`, each `--exclude`, `--exclude-from` and `--dry-run` (T-143).
    pub recursive: bool,
    pub excludes: Vec<String>,
    pub exclude_from: Option<String>,
    pub dry_run: bool,
    /// `--delete` (T-144).
    pub delete: bool,
    /// `-l KBITS`: the bandwidth (T-145).
    pub limit: Option<String>,
    /// `-p`, `--owner` and `--sparse` (T-146).
    pub preserve: bool,
    pub owner: bool,
    pub sparse: bool,
    /// `--inplace` (T-147).
    pub inplace: bool,
    /// `-n`, `-u`, `-b` and `--suffix SUFFIX` (T-473).
    pub no_clobber: bool,
    pub update: bool,
    pub backup: bool,
    pub suffix: Option<String>,
    /// `--inbox`, `--session`, `--stdin-name`, `--inbox-max` and
    /// `--inbox-total` (T-1172).
    pub inbox: bool,
    pub session: Option<String>,
    pub stdin_name: Option<String>,
    pub inbox_max: Option<String>,
    pub inbox_total: Option<String>,
}

impl CpArgs {
    /// Read the values out of the matches of `verb`: `cp`, `mv` or `scp`.
    pub fn from_matches(m: &ArgMatches, verb: &'static str) -> Self {
        let paths = if m.try_contains_id("paths").unwrap_or(false) {
            m.get_many::<String>("paths").map(|v| v.cloned().collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut ssh = SshArgs::from_matches(m);
        // scp's -B is OpenSSH's BatchMode.
        if m.try_get_one::<bool>("batch-mode").ok().flatten().copied().unwrap_or(false) {
            ssh.options.push("BatchMode=yes".into());
        }
        let sftp_options = if m.try_contains_id("sftp-option").unwrap_or(false) {
            m.get_many::<String>("sftp-option").map(|v| v.cloned().collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let parallel = if m.try_contains_id("parallel").unwrap_or(false) {
            m.get_one::<String>("parallel").cloned()
        } else {
            None
        };
        let flag = |id: &str| m.try_get_one::<bool>(id).ok().flatten().copied().unwrap_or(false);
        let many = |id: &str| -> Vec<String> {
            if m.try_contains_id(id).unwrap_or(false) {
                m.get_many::<String>(id).map(|v| v.cloned().collect()).unwrap_or_default()
            } else {
                Vec::new()
            }
        };
        let exclude_from = many("exclude-from").pop();
        CpArgs {
            paths,
            ssh,
            moving: verb == "mv",
            verb,
            sftp_options,
            parallel,
            connections: many("connections").pop(),
            retry_for: many("retry-for").pop(),
            delta: flag("delta"),
            recursive: flag("recursive"),
            excludes: many("exclude"),
            exclude_from,
            dry_run: flag("dry-run"),
            delete: flag("delete"),
            limit: many("limit").pop(),
            preserve: flag("preserve"),
            owner: flag("owner"),
            sparse: flag("sparse"),
            inplace: flag("inplace"),
            no_clobber: flag("no-clobber"),
            update: flag("update"),
            backup: flag("backup"),
            suffix: many("suffix").pop(),
            inbox: flag("inbox"),
            session: many("session").pop(),
            stdin_name: many("stdin-name").pop(),
            inbox_max: many("inbox-max").pop(),
            inbox_total: many("inbox-total").pop(),
        }
    }
}

/// What `-r` and its flags ask for (T-143); `None` without `-r`. `scp -r`
/// follows links, as OpenSSH's does; `cp -r` copies them as links.
/// `--dry-run` goes with a single file too, so it is no flag of a tree alone
/// (T-1128).
fn tree_of(args: &CpArgs) -> Result<Option<tree::Tree>, (i32, String)> {
    if !args.recursive {
        if args.delete || !args.excludes.is_empty() || args.exclude_from.is_some() {
            return Err((Fault::Usage.code(), "--delete, --exclude and --exclude-from go with -r".into()));
        }
        return Ok(None);
    }
    let mut excludes = args.excludes.clone();
    if let Some(file) = &args.exclude_from {
        // Bytes that are no text are 65, as each verb's file (T-1129), and
        // so is a file past the bound of a list (T-1235).
        let path = std::path::Path::new(file);
        let read = tree::read_excludes(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::InvalidData => (EX_DATAERR, format!("--exclude-from {file}: not UTF-8 text")),
            kind => {
                let code = if kind == std::io::ErrorKind::FileTooLarge { EX_DATAERR } else { Fault::Usage.code() };
                (code, format!("--exclude-from {file}: {}", crate::secret_file::public_said(path, &e)))
            }
        })?;
        excludes.extend(read);
    }
    let (dry_run, follow, delete) = (args.dry_run, args.verb == "scp", args.delete);
    Ok(Some(tree::Tree { excludes, dry_run, follow, delete, ..tree::Tree::default() }))
}

/// `--inplace` down: a local destination that is a link or a directory,
/// refused before anything connects (T-147); `None` when each may be written.
fn inplace_before(plan: &Plan) -> Option<String> {
    let (Direction::Down, Operand::Local(dest)) = (plan.direction, &plan.destination) else { return None };
    if plan.tree.is_some() {
        return None;
    }
    let many = plan.sources.len() > 1;
    plan.sources.iter().find_map(|source| {
        let Operand::Remote(remote) = source else { return None };
        let name = remote.path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        in_place::check_before(dest, name, many).err()
    })
}

/// Run `podssh cp`, `podssh mv` or `podssh scp`; returns the process exit
/// code. With `--result-file FILE`, the run's record goes to FILE at its
/// end, on each path (T-486).
pub fn run_cp(args: &CpArgs, deadline: Option<Duration>, jsonl: bool, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let file = args.ssh.result_file.as_deref();
    if crate::ssh::result::dash(args.verb, file, err) {
        return Fault::Usage.code();
    }
    // A record that could not be written at the end: refused before
    // anything connects (T-928).
    if let Some(why) = file.and_then(crate::ssh::result::no_place) {
        let _ = writeln!(err, "podssh {}: {why}.\n  Nothing has been attempted.", args.verb);
        return Fault::CantCreate.code();
    }
    let (started, scope, mut did) = (std::time::Instant::now(), Scope::new(), Did::default());
    // The plan of a dry run and the objects of --jsonl are the answer on
    // stdout: a write of it that fails is said once, 74 where the copy gave
    // 0, as for `run` (T-1130). Inside the record's code.
    let code = crate::output::deliver(args.verb, out, err, |out, err| {
        run_copy(args, deadline, jsonl, out, err, &scope, &mut did)
    });
    if let Some(path) = file {
        let object = result::copy_object(args.verb, code, started.elapsed(), &scope.record(), &did);
        // A run that did its work, and whose record is missing, does not
        // end 0 (T-928).
        if !crate::ssh::result::write(args.verb, path, &object, err) && code == 0 {
            return Fault::CantCreate.code();
        }
    }
    code
}

/// A refusal before anything connects: said, kept for the record, and 64.
fn refuse(verb: &str, why: String, err: &mut dyn Write, did: &mut Did) -> i32 {
    refuse_as(verb, (Fault::Usage.code(), why), err, did)
}

/// [`refuse`] with the code of its cause: 65 for a file that is no text.
fn refuse_as(verb: &str, (code, why): (i32, String), err: &mut dyn Write, did: &mut Did) -> i32 {
    let _ = writeln!(err, "podssh {verb}: {why}.\n  Nothing has been attempted.");
    did.error = Some(why);
    code
}

/// A refusal of the command line or the settings, kept for the record.
fn refused(verb: &str, refusal: &Refusal, err: &mut dyn Write, did: &mut Did) -> i32 {
    did.error = Some(refusal.message.clone());
    refusal.report(verb, err)
}

/// The copy of [`run_cp`], its connections in `scope`, what it did in
/// `did`; the exit code.
fn run_copy(
    args: &CpArgs,
    deadline: Option<Duration>,
    jsonl: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    scope: &Scope,
    did: &mut Did,
) -> i32 {
    let verb = args.verb;
    // One file into the inbox is its own run (T-1172).
    match inbox::Request::of(args, cfg!(windows)) {
        Ok(Some(req)) => return inbox::run(args, &req, deadline, jsonl, out, err, scope, did),
        Ok(None) => {}
        Err(why) => return refuse_as(verb, why, err, did),
    }
    let mut plan = match plan::plan(&args.paths, cfg!(windows)) {
        Ok(plan) => plan,
        Err(why) => return refuse(verb, why, err, did),
    };
    // -P names its own refusal, as -p is --preserve here (T-1128).
    if let Some(why) = plan::port_refusal(args.ssh.port.as_deref()) {
        return refuse(verb, why, err, did);
    }
    plan.dry_run = args.dry_run;
    let keep = meta::Keep { times: args.preserve, owner: args.owner, sparse: args.sparse };
    let shape = pipe::pipeline(None, None, &args.sftp_options).and_then(|pipe| {
        let (files, tasks, small) = pipe::at_once(args.parallel.as_deref())?;
        let (inplace, suffix) = (args.inplace, args.suffix.as_deref());
        let clobber = clobber::of(args.no_clobber, args.update, args.backup, suffix, inplace)?;
        Ok(pipe::Shape { pipe, files, tasks, small, delta: args.delta, keep, inplace, mode: None, clobber })
    });
    plan.shape = match shape {
        Ok(shape) => shape,
        Err(why) => return refuse(verb, why, err, did),
    };
    let limit = match args.limit.as_deref().map(|text| rate::parse("-l", text)).transpose() {
        Ok(limit) => limit,
        Err(why) => return refuse(verb, why, err, did),
    };
    rate::set(limit);
    // One stream keeps a limit best, and its requests small (T-145).
    if limit.is_some() && args.parallel.is_none() {
        plan.shape.tasks = 1;
    }
    match more::parse(args.connections.as_deref()) {
        Ok(count) => more::set(count),
        Err(why) => return refuse(verb, why, err, did),
    }
    let wait = args.retry_for.as_deref().map(|t| crate::non_interactive::parse_duration("--retry-for", t)).transpose();
    match wait {
        Ok(wait) => patience::set(Some(wait.unwrap_or(patience::DEFAULT))),
        Err(no) => return refuse_as(verb, (no.fault.code(), no.message), err, did),
    }
    plan.tree = match tree_of(args) {
        Ok(tree) => tree,
        Err(why) => return refuse_as(verb, why, err, did),
    };
    if let Some(why) = args.inplace.then(|| inplace_before(&plan)).flatten() {
        return refuse(verb, why, err, did);
    }
    // A move's verb is `mv`; the login directory never moves (T-1128), nor one file named twice (T-1221).
    let no_move = args.moving.then(|| moving::refusal(&plan)).flatten();
    if let Some(why) = no_move {
        return refuse(verb, why, err, did);
    }
    if let Err(refusal) = crate::pins::apply(args.ssh.relay_addr.as_deref()) {
        return refused(verb, &refusal, err, did);
    }
    // Each session to a node ends with its link (T-612); resolve checks that
    // a node is named.
    crate::no_resume::ask(args.ssh.no_resume);
    let resolve_for = |server: &Remote| {
        let mut ssh = args.ssh.clone();
        ssh.destination = Some(server.destination());
        // A URI's port is that operand's own, over -P (T-139).
        if let Some(port) = server.port {
            ssh.port = Some(port.to_string());
        }
        resolve::resolve_or_refuse(&ssh, &Env::from_process())
    };
    let servers: Vec<Remote> = match (&plan.sources[0], &plan.destination) {
        (Operand::Remote(a), Operand::Remote(b)) => vec![a.clone(), b.clone()],
        _ => plan.server().cloned().into_iter().collect(),
    };
    let mut resolved = Vec::new();
    for server in &servers {
        match resolve_for(server) {
            Ok(mut r) => {
                // Each new connection of this run meets the first one's host
                // key (T-136), and logs in as the first did, with no second
                // question (T-137).
                r.options.host_key_pin = Some(podssh_ssh::hostkey::Pin::default());
                r.options.remembered = Some(podssh_ssh::remember::Remembered::default());
                // A copy runs nothing on the server that would use the agent
                // (T-036), so no agent channel is ever accepted.
                r.options.forward_agent = podssh_ssh::Agent::Off;
                resolved.push(r);
            }
            Err(refusal) => return refused(verb, &refusal, err, did),
        }
    }
    let log = Arc::new(Log::new(resolved[0].options.log_level));
    // scp keeps OpenSSH's output: no plain line in a pipe, and no summary.
    let scp = verb == "scp";
    gauge::init(jsonl, resolved[0].options.log_level == podssh_ssh::LogLevel::Quiet, !scp);
    // With a summary, the first failure is the last line (T-1129).
    outcome::hold_first(!scp && !args.dry_run);
    // Before any byte moves, and before the first line of -v.
    if let Some(text) = args.moving.then(|| moving::notice(&args.paths, &plan)).flatten() {
        log.info(&text);
    }
    if args.inplace {
        log.info(in_place::NOTICE);
    }
    for r in &resolved {
        for note in &r.notes {
            log.verbose(note);
        }
        for warning in &r.warnings {
            log.warning(warning);
        }
    }
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let why = format!("could not start the async runtime: {}", podssh_ws::text::said(&e));
            log.error(&why);
            (did.failure, did.error) = (Some("session"), Some(why));
            return Fault::SessionFault.code();
        }
    };
    let after = if args.moving { After::Remove } else { After::Keep };
    let (started, mut timed_out) = (std::time::Instant::now(), false);
    // On the heap: the copy's future is large, and Windows gives the main
    // thread 1 MiB of stack. Its connections write the run's own record,
    // which outlives a future that the --timeout drops (T-486).
    let run = Box::pin(scope.run(run_plan(&plan, &resolved, &log, after)));
    // A carrier that the copy's connections shared ends after it (T-595).
    let outcome = runtime.block_on(crate::ssh::transport::settled(async {
        let run = async {
            match deadline {
                Some(limit) => crate::ssh::login_wait::command_timeout(limit, run).await.unwrap_or_else(|_| {
                    timed_out = true;
                    if let Some(held) = outcome::take_held() {
                        log.error(&held);
                    }
                    // The partial copy that it keeps, as an interruption
                    // names it (T-931).
                    let kept = words::kept(&resume::each_current());
                    let why = format!("the --timeout of {} passed{kept}", words::limit(limit));
                    Outcome { failed: Some((String::new(), Failed::new(Fault::TimedOut, why))), ..Outcome::default() }
                }),
                None => run.await,
            }
        };
        // The first SIGINT or SIGTERM (Ctrl-C on Windows) ends the copy in
        // flight and keeps what it made; a second one ends podssh at once.
        // Each exits 128 + its number, as a shell reads it (T-1130).
        tokio::select! {
            outcome = run => Ok(outcome),
            code = signalled() => {
                tokio::spawn(async {
                    std::process::exit(signalled().await);
                });
                Err(code)
            }
        }
    }));
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(code) => {
            if let Some(held) = outcome::take_held() {
                log.error(&held);
            }
            // Several files at once leave a partial copy each (T-297).
            let kept = words::kept(&resume::each_current());
            let by = if code == EXIT_TERMINATED { " by SIGTERM" } else { "" };
            let _ = writeln!(err, "podssh {verb}: interrupted{by}{kept}");
            (did.failure, did.error) = (Some("interrupted"), Some(format!("interrupted{by}{kept}")));
            runtime.shutdown_background();
            return code;
        }
    };
    runtime.shutdown_background();
    // After the --timeout the run's records went with its future, so a
    // summary would count nothing that it did (T-472), and the record
    // gives no files.
    let took = (!scp && !args.dry_run && !timed_out).then(|| started.elapsed());
    did.copied = (!timed_out).then(|| result::Copied::of(&outcome, plan.direction));
    if let Some((_, failed)) = &outcome.failed {
        (did.failure, did.error) = (Some(result::class(failed, &scope.record().facts)), Some(failed.message.clone()));
    }
    report(&outcome, jsonl, out, &log, took)
}

/// Run each copy of the plan; `after` says what becomes of each source.
async fn run_plan(plan: &Plan, resolved: &[Resolved], log: &Arc<Log>, after: After) -> Outcome {
    match plan.direction {
        Direction::Up | Direction::Down => {
            session(plan, &resolved[0], log, None, after).await.expect("up and down need no copy-data")
        }
        Direction::Across => across::across(plan, resolved, log, after).await,
    }
}
