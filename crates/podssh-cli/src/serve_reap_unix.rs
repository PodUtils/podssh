//! The calls of the reaper on Unix (T-1076): the subreaper, the handlers of
//! the signals that it passes on, serve's start in a group of its own, and
//! the loop of `waitpid(-1, WNOHANG)`.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{code_of, REAPER_VARIABLE};

/// The signals that the reaper passes on to serve: a stop, a reload, and
/// the two of the user.
const PASSED: &[libc::c_int] =
    &[libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGQUIT, libc::SIGUSR1, libc::SIGUSR2];

/// The signals that came and are not passed on yet, one bit each.
static PENDING: AtomicU64 = AtomicU64::new(0);

/// The longest sleep between two looks: a signal ends it earlier.
const TICK_NS: libc::c_long = 250_000_000;

/// On Linux, make this process a subreaper, so that each orphan below it
/// comes here. Elsewhere there is no such call.
pub(super) fn subreaper() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let (one, zero): (libc::c_ulong, libc::c_ulong) = (1, 0);
        // SAFETY: each argument is an integer of the width that prctl(2) reads.
        if unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, one, zero, zero, zero) } == 0 {
            return Ok(());
        }
        Err(podssh_ws::text::said(&std::io::Error::last_os_error()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("only Linux has a subreaper".to_string())
    }
}

extern "C" fn on_signal(signal: libc::c_int) {
    if (0..64).contains(&signal) {
        PENDING.fetch_or(1u64 << signal, Ordering::SeqCst);
    }
}

/// SIGCHLD only ends the sleep, so that an end is seen at once.
extern "C" fn on_child(_: libc::c_int) {}

/// The handlers, with no restart, so that a signal ends the sleep. A
/// handler, not the default: as PID 1 a signal with its default action is
/// not delivered at all.
pub(super) fn catch() {
    let install = |signal: libc::c_int, handler: extern "C" fn(libc::c_int)| {
        // SAFETY: a zeroed sigaction is a valid start; the handler only
        // stores to an atomic, which is safe in a handler of a signal.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handler as *const () as libc::sighandler_t;
            libc::sigemptyset(&mut action.sa_mask);
            action.sa_flags = 0;
            libc::sigaction(signal, &action, std::ptr::null_mut());
        }
    };
    for &signal in PASSED {
        install(signal, on_signal);
    }
    install(libc::SIGCHLD, on_child);
}

/// serve started: this binary again with `words`, in a process group of its
/// own, with [`REAPER_VARIABLE`] set to this pid; its pid.
pub(super) fn spawn(words: &[OsString]) -> Result<libc::pid_t, String> {
    // SAFETY: isatty, tcgetpgrp and getpgrp only read.
    let foreground = unsafe { libc::isatty(0) == 1 && libc::tcgetpgrp(0) == libc::getpgrp() };
    let mut tried = Vec::new();
    for program in crate::detach::binaries() {
        let mut cmd = Command::new(&program);
        cmd.args(words).env(REAPER_VARIABLE, std::process::id().to_string());
        // Only calls that are safe between fork and exec (setpgid, signal,
        // tcsetpgrp, getpid), and no allocation.
        let hook = move || {
            // SAFETY: each call takes integers alone and touches no memory of
            // this process.
            unsafe {
                if libc::setpgid(0, 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // The terminal goes with the group that the user typed at:
                // SIGTTOU is ignored for the change, as the new group is not
                // the foreground one yet. A failure leaves the terminal as it was.
                if foreground {
                    libc::signal(libc::SIGTTOU, libc::SIG_IGN);
                    libc::tcsetpgrp(0, libc::getpid());
                    libc::signal(libc::SIGTTOU, libc::SIG_DFL);
                }
            }
            Ok(())
        };
        // SAFETY: the hook above runs in the child between fork and exec,
        // and makes only calls that are safe there.
        unsafe {
            cmd.pre_exec(hook);
        }
        match cmd.spawn() {
            // The child is waited for by waitpid(-1) below, never by `Child`.
            Ok(child) => return libc::pid_t::try_from(child.id()).map_err(|_| "a pid past the range".to_string()),
            Err(e) => tried.push(format!("{}: {}", program.display(), podssh_ws::text::said(&e))),
        }
    }
    if tried.is_empty() {
        tried.push("no path of this program was found".to_string());
    }
    Err(tried.join("; "))
}

/// Pass on each signal, reap each child that ended, and sleep, until serve
/// ends: its code.
pub(super) fn wait_for(serve: libc::pid_t) -> i32 {
    loop {
        let pending = PENDING.swap(0, Ordering::SeqCst);
        for &signal in PASSED {
            if pending & (1u64 << signal) != 0 {
                // SAFETY: serve is not reaped yet, so its pid is not reused.
                unsafe { libc::kill(serve, signal) };
            }
        }
        if let Some(status) = reap(serve) {
            return code_of(status);
        }
        // SAFETY: a zeroed timespec is valid; nanosleep only reads it.
        unsafe {
            let mut wait: libc::timespec = std::mem::zeroed();
            wait.tv_nsec = TICK_NS;
            libc::nanosleep(&wait, std::ptr::null_mut());
        }
    }
}

/// Each child that ended, reaped: serve's raw status when serve was one.
/// No child left at all (ECHILD) is serve's end too, as a status that
/// another wait took cannot come back.
fn reap(serve: libc::pid_t) -> Option<libc::c_int> {
    let mut ended = None;
    loop {
        let mut status: libc::c_int = 0;
        // SAFETY: status is a valid place for one int.
        let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
        match pid {
            _ if pid == serve => ended = Some(status),
            // An orphan, reaped: nothing else to do.
            _ if pid > 0 => {}
            0 => return ended,
            _ => match std::io::Error::last_os_error().raw_os_error() {
                Some(libc::EINTR) => {}
                // ECHILD: no child is left; serve's status, if it came, is kept.
                _ => return ended.or(Some(podssh_ssh::EXIT_FAILURE << 8)),
            },
        }
    }
}
