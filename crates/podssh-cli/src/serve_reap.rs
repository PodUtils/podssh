//! The reaper of `podssh serve` (T-1076, GitHub #371): as PID 1 of a
//! container, or with `--reap`, this process starts serve as its child (this
//! binary again, with the same words) and does nothing else: it reaps each
//! process that the kernel gives it, passes each stop and each reload on to
//! serve, and exits with serve's code once serve ends.
//!
//! Why a child, and not a reaper inside serve: serve waits for its own
//! children (each session's program, by its pid), and a `waitpid(-1)` in the
//! same process would take their statuses first, so that a session's exit
//! code would be lost. Here the two waits are in two processes: serve's
//! children stay serve's while serve lives, and only an orphan (a daemon
//! that a session started, whose parent ended) comes to the reaper. As PID
//! 1 the kernel gives each orphan of the namespace to this process; with
//! `--reap` on Linux, this process is a subreaper (prctl), so that each
//! orphan below it comes here, not to the host's init.
//!
//! serve leads a process group of its own, so that a Ctrl-C of a terminal
//! reaches it once, from the reaper, and not twice. Where stdin is the
//! terminal of the reaper's foreground group, serve's group takes it. The
//! signals are passed to serve alone, never to its group: serve ends its
//! sessions itself on a stop, and a second SIGTERM of the same moment would
//! kill them at once. This binary started again at the user's request (the
//! container's command, or `--reap`) is no helper (Q61). The reaper holds no
//! runtime, no thread of its own and no connection.

use std::io::Write;

/// The variable that the reaper sets in serve's run: its own pid. A run
/// whose parent has that pid reaps nothing; a run in a session of serve,
/// whose parent is a shell, takes no notice of a copy of it.
pub const REAPER_VARIABLE: &str = "PODSSH_SERVE_REAPER";

/// Whether this run of serve reaps: as PID 1, or with `--reap`; never in the
/// run that a reaper started. Unix's alone: elsewhere serve does not run.
pub fn wanted(reap: bool) -> bool {
    cfg!(unix) && !started_by_reaper() && (reap || std::process::id() == 1)
}

/// Whether a reaper started this run: [`REAPER_VARIABLE`] names this
/// process's parent.
pub fn started_by_reaper() -> bool {
    #[cfg(unix)]
    {
        let named = std::env::var(REAPER_VARIABLE).ok().and_then(|v| v.trim().parse::<libc::pid_t>().ok());
        // SAFETY: getppid has no preconditions and cannot fail.
        named.is_some_and(|pid| pid == unsafe { libc::getppid() })
    }
    #[cfg(not(unix))]
    {
        // No reaper starts serve where serve does not run.
        let _ = REAPER_VARIABLE;
        false
    }
}

/// The reaper's whole run: serve's code, 128 and its signal when a signal
/// ended it, or 70 when serve cannot start.
#[cfg(unix)]
pub fn run(err: &mut dyn Write) -> i32 {
    let Some(words) = crate::detach::run_words() else {
        let _ = writeln!(err, "podssh serve: --reap: the words of this run were not kept");
        return crate::exit_codes::EXIT_NOT_IMPLEMENTED;
    };
    let first = std::process::id() == 1;
    if !first {
        if let Err(why) = unix::subreaper() {
            let _ = writeln!(
                err,
                "podssh serve: --reap: this process is no subreaper here ({why}): the orphans of the sessions go to \
                 this host's init; serve's end and the signals are still passed on"
            );
        }
    }
    unix::catch();
    let serve = match unix::spawn(words) {
        Ok(pid) => pid,
        Err(why) => {
            let _ = writeln!(err, "podssh serve: --reap: serve could not start: {why}");
            return crate::exit_codes::EXIT_NOT_IMPLEMENTED;
        }
    };
    let role = if first { "PID 1" } else { "a subreaper" };
    let _ = writeln!(err, "podssh serve: the reaper, {role}, pid {}, runs serve as pid {serve}", std::process::id());
    let _ = err.flush();
    unix::wait_for(serve)
}

#[cfg(not(unix))]
pub fn run(err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "podssh serve: not on Windows: it serves a Unix host");
    crate::exit_codes::EXIT_NOT_IMPLEMENTED
}

/// A raw status of `waitpid` as a shell says it: the code, or 128 and the
/// signal.
#[cfg(unix)]
pub fn code_of(status: libc::c_int) -> i32 {
    if libc::WIFEXITED(status) {
        libc::WEXITSTATUS(status)
    } else if libc::WIFSIGNALED(status) {
        128 + libc::WTERMSIG(status)
    } else {
        podssh_ssh::EXIT_FAILURE
    }
}

#[cfg(unix)]
#[path = "serve_reap_unix.rs"]
mod unix;
