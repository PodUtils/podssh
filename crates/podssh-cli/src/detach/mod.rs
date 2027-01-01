//! `--detach` (T-380, `docs/detach.md`): a run sent into the background by
//! podssh itself, where `&` and `nohup` fail. The parent starts this binary
//! again with [`CHILD_FLAG`] first, its stdout a pipe back, its stdin and
//! stderr the caller's, and waits. The child runs the command as in the
//! foreground, its prompts on the caller's terminal, until it is ready; then
//! it leaves the terminal and the caller's streams ([`ready`]) and says so on
//! the pipe, and the parent exits 0. A child that ends first gives the parent
//! its code, its lines already on the caller's stderr.
//!
//! This binary started again is no helper: the rule against helpers is about
//! podssh's own shims (Q22), and `podssh session start` does the same (T-186).
//! A fork once the runtime runs is unsafe, and Windows has none.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

pub(crate) mod apart;
pub mod beat;
mod child;
pub mod control;
pub(crate) mod cwd;
#[cfg(target_os = "linux")]
mod dbus;
mod hazards;
pub mod lock;
mod log;
#[cfg(windows)]
pub mod outside;
#[cfg(target_os = "linux")]
pub mod scope;
pub mod starter;
pub mod supervise;
pub mod title;

pub(crate) use child::name_it;
pub use child::{keep_own_handles, prepare_process, ready};
pub use cwd::stay_here;
pub(crate) use log::log_in;

/// The first word of a detached child's command line, which podssh alone
/// writes: the child is the run that the user typed, after it.
pub const CHILD_FLAG: &str = "--detach-child";
/// The line of a child that is ready, on its stdout, the pipe to its parent.
const READY: &str = "podssh-detached ready";

static CHILD: AtomicBool = AtomicBool::new(false);
static SUPERVISOR: AtomicBool = AtomicBool::new(false);
static ARGS: OnceLock<Vec<OsString>> = OnceLock::new();
/// A variable for the child alone.
static TOLD: OnceLock<(&'static str, String)> = OnceLock::new();

/// The child that [`start`] starts has the variable `name`, which says what
/// this process learned before.
pub(crate) fn tell_child(name: &'static str, value: String) {
    let _ = TOLD.set((name, value));
}

/// Whether this process is a detached child, before its ready or after it.
pub fn is_child() -> bool {
    CHILD.load(Ordering::SeqCst)
}

/// Whether this process is the supervisor of a run of `--restart` (T-390).
pub fn is_supervisor() -> bool {
    SUPERVISOR.load(Ordering::SeqCst)
}

/// `args` without [`CHILD_FLAG`], which makes this process a child, or
/// [`supervise::SUPERVISE_FLAG`], which makes it a supervisor; the words are
/// kept, to start the run again.
pub fn take_child_flag(args: Vec<OsString>) -> Vec<OsString> {
    let (supervisor, args) = split_flag(args, supervise::SUPERVISE_FLAG);
    let (child, args) = if supervisor { (false, args) } else { split_child_flag(args) };
    CHILD.store(child, Ordering::SeqCst);
    SUPERVISOR.store(supervisor, Ordering::SeqCst);
    let _ = ARGS.set(args.clone());
    args
}

/// The words of the program after it took what its starter gave it (Windows,
/// [`outside`]): before any thread.
pub fn given(args: Vec<OsString>) -> Vec<OsString> {
    #[cfg(windows)]
    let args = outside::take(args);
    args
}

/// `args` of this process, as it gives them to one that it starts: without
/// the words of its own start, which hold for this process alone.
#[cfg(windows)]
pub(crate) fn own_words(mut args: Vec<OsString>) -> Vec<OsString> {
    if args.first().is_some_and(|word| word == outside::GIVEN_FLAG) {
        args.drain(..args.len().min(2));
    }
    args
}

/// Whether `args` begin with [`CHILD_FLAG`], and the words after it.
fn split_child_flag(args: Vec<OsString>) -> (bool, Vec<OsString>) {
    split_flag(args, CHILD_FLAG)
}

/// Whether `args` begin with `flag`, and the words after it.
fn split_flag(mut args: Vec<OsString>, flag: &str) -> (bool, Vec<OsString>) {
    let found = args.first().is_some_and(|a| a == flag);
    if found {
        args.remove(0);
    }
    (found, args)
}

/// The verb of [`when_requested`], for its hook.
static REQUESTED_VERB: OnceLock<&'static str> = OnceLock::new();

/// In a detached child of `podssh ssh`: ready as the run's request goes
/// (`Phase::Requested`: after the login, `-L` and `-D` bound before it).
/// The step runs in the task that sends the request, before it goes, so
/// that the command's first output goes to the log, never to the caller's
/// stdout (T-979); a thread that reads the phase stays as a second path.
pub fn when_requested(verb: &'static str) {
    if !is_child() {
        return;
    }
    let _ = REQUESTED_VERB.set(verb);
    podssh_ssh::retry::on_request(|| {
        if let Some(verb) = REQUESTED_VERB.get() {
            ready(verb);
        }
    });
    let _ = std::thread::Builder::new().name("detach-ready".into()).spawn(move || loop {
        if podssh_ssh::retry::phase() >= podssh_ssh::retry::Phase::Requested {
            ready(verb);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    });
}

/// In a detached child of `podssh node`: ready at its line `online`.
pub fn on_line(verb: &str, line: &str) {
    if line.starts_with("online") {
        ready(verb);
    }
}

/// The ways to start this binary again: `/proc/self/exe`, which runs this
/// image even when `podssh update` replaced its file; the path that the
/// system gives; the name that started it, when it holds a directory.
pub(crate) fn binaries() -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/proc/self/exe").exists() {
        out.push(PathBuf::from("/proc/self/exe"));
    }
    if let Ok(path) = std::env::current_exe() {
        if path.exists() && !out.contains(&path) {
            out.push(path);
        }
    }
    if let Some(first) = title::args_os().into_iter().next().map(PathBuf::from) {
        if first.components().count() > 1 && first.exists() && !out.contains(&first) {
            out.push(first);
        }
    }
    out
}

/// Send the run of `verb` into the background: the parent's whole part.
/// With `restart`, a supervisor goes between, which starts the run again
/// whenever it ends (T-390). `name` is `--detach-name` (T-392), which the
/// run's holder takes; with none it takes its verb and its pid. Its code: 0
/// once the child is ready; the child's own when it ended first (75 when
/// its name runs already); 64 for a name that names no file; 69 where a
/// detached run cannot outlive this one; 70 when this binary cannot start
/// itself.
pub fn start(verb: &str, restart: bool, name: Option<&str>, err: &mut dyn Write) -> i32 {
    start_with_env(verb, restart, name, None, err)
}

pub(crate) fn start_with_env(
    verb: &str,
    restart: bool,
    name: Option<&str>,
    env_keep: Option<&str>,
    err: &mut dyn Write,
) -> i32 {
    if let Some(Err(why)) = name.map(lock::check_name) {
        let _ = writeln!(err, "podssh {verb}: --detach-name {why}");
        return crate::exit_codes::EXIT_USAGE;
    }
    if let Some(why) = hazards::refusal() {
        let _ = writeln!(err, "podssh {verb}: --detach: {why}");
        return crate::exitmap::sysexits::EX_UNAVAILABLE;
    }
    for line in hazards::lines() {
        let _ = writeln!(err, "podssh {verb}: --detach: note: {line}");
    }
    // The old files of runs that ended, which nothing else removes (T-397).
    log::sweep();
    let Some(args) = ARGS.get() else {
        let _ = writeln!(err, "podssh {verb}: --detach: the words of this run were not kept");
        return crate::exit_codes::EXIT_NOT_IMPLEMENTED;
    };
    let mut tried = Vec::new();
    for program in binaries() {
        let mut cmd = Command::new(&program);
        if let Some(list) = env_keep {
            crate::mux::env_keep::apply(&mut cmd, list);
        }
        child::name_it(&mut cmd);
        cmd.arg(if restart { supervise::SUPERVISE_FLAG } else { CHILD_FLAG }).args(args);
        // The run's name, and nothing of a run that started this one: a
        // supervisor's variables would make the child take itself for one
        // of its runs.
        match name {
            Some(name) => cmd.env(lock::NAME_VARIABLE, name),
            None => cmd.env_remove(lock::NAME_VARIABLE),
        };
        cmd.env_remove(lock::SUPERVISOR_VARIABLE).env_remove(supervise::LOG_VARIABLE);
        cmd.envs(TOLD.get().map(|(name, value)| (name, value)));
        keep_own_handles();
        match child::start(&mut cmd, &mut |line| {
            let _ = writeln!(err, "podssh {verb}: --detach: note: {line}");
        }) {
            Ok((out, end)) => return wait_ready(out, end, verb, err),
            Err(e) => tried.push(format!("{}: {}", program.display(), podssh_ws::text::said(&e))),
        }
    }
    if tried.is_empty() {
        tried.push("no path of this program was found".to_string());
    }
    let _ = writeln!(err, "podssh {verb}: --detach: this program could not start itself again: {}", tried.join("; "));
    crate::exit_codes::EXIT_NOT_IMPLEMENTED
}

/// The parent's wait: the child's line of ready, or its end. A line before
/// it goes to this process's stdout, as the child wrote it.
fn wait_ready(from: std::io::PipeReader, end: child::End, verb: &str, err: &mut dyn Write) -> i32 {
    let mut out = std::io::stdout();
    for line in BufReader::new(from).lines() {
        let Ok(line) = line else { break };
        if let Some(rest) = line.strip_prefix(READY) {
            let _ = writeln!(err, "podssh {verb}: in the background,{rest}");
            return 0;
        }
        if line == starter::WAITS {
            continue;
        }
        let _ = writeln!(out, "{line}");
    }
    match end() {
        Ok(status) => code_of(status),
        Err(e) => {
            let _ = writeln!(err, "podssh {verb}: --detach: the background run: {}", podssh_ws::text::said(&e));
            crate::exitmap::sysexits::EX_SOFTWARE
        }
    }
}

/// A child's code; 128 and its signal when a signal ended it, as a shell
/// says it.
fn code_of(status: std::process::ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    podssh_ssh::EXIT_FAILURE
}

/// The words of this run after the binary, as typed and kept at its start:
/// what a service of `podssh ssh --install` runs again (T-393).
pub(crate) fn run_words() -> Option<&'static Vec<OsString>> {
    ARGS.get()
}

#[cfg(test)]
mod tests;
