//! The stop of a command that runs until the user ends it (`podssh proxy`,
//! `podssh funnel`; T-1198). One rule with `podssh pipe`: SIGINT is 130 and
//! SIGTERM 143 (Ctrl-C on Windows is 130), with one line that names the
//! signal, and no line after it: a close that the stop caused is no failure.
//! A signal ignored at the start stays so, as `hangup` keeps it: a
//! background job's SIGINT, which its shell ignores so that Ctrl-C at the
//! foreground does not end it.

use std::sync::atomic::{AtomicI32, Ordering};

/// The code of the signal that stopped this run, or 0.
static BY: AtomicI32 = AtomicI32::new(0);

/// The signals that stop a command, registered at once so that none comes
/// between the start and the wait.
pub struct Signals {
    #[cfg(unix)]
    int: Option<tokio::signal::unix::Signal>,
    #[cfg(unix)]
    term: Option<tokio::signal::unix::Signal>,
    #[cfg(windows)]
    ctrl_c: tokio::signal::windows::CtrlC,
}

impl Signals {
    /// Register inside a runtime; `None` where the host gives no signal.
    pub fn register() -> Option<Signals> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            let take = |kind: SignalKind, number| match crate::hangup::ignored(number) {
                true => None,
                false => signal(kind).ok(),
            };
            let int = take(SignalKind::interrupt(), libc::SIGINT);
            let term = take(SignalKind::terminate(), libc::SIGTERM);
            // None taken: the defaults stand, a probe and not a guess.
            (int.is_some() || term.is_some()).then_some(Signals { int, term })
        }
        #[cfg(windows)]
        {
            Some(Signals { ctrl_c: tokio::signal::windows::ctrl_c().ok()? })
        }
        #[cfg(not(any(unix, windows)))]
        None
    }

    /// The exit code of the first signal, which is kept for [`by`].
    pub async fn next(&mut self) -> i32 {
        #[cfg(unix)]
        let code = {
            async fn recv(signal: &mut Option<tokio::signal::unix::Signal>) -> Option<()> {
                match signal {
                    Some(signal) => signal.recv().await,
                    None => std::future::pending().await,
                }
            }
            tokio::select! {
                Some(()) = recv(&mut self.int) => 130,
                Some(()) = recv(&mut self.term) => 143,
                else => std::future::pending().await,
            }
        };
        #[cfg(windows)]
        let code = match self.ctrl_c.recv().await {
            Some(()) => 130,
            None => std::future::pending().await,
        };
        #[cfg(not(any(unix, windows)))]
        let code: i32 = std::future::pending().await;
        BY.store(code, Ordering::SeqCst);
        code
    }
}

/// The name of the signal that `code` stands for.
pub fn named(code: i32) -> &'static str {
    match code {
        143 => "SIGTERM",
        _ => "SIGINT",
    }
}

/// The code of the signal that stopped this run, or 0 where none did.
pub fn by() -> i32 {
    BY.load(Ordering::SeqCst)
}

/// The exit code of a run that ended with `code`: the signal's, where a stop
/// ended it with success.
pub fn code_after(code: i32) -> i32 {
    match (code, by()) {
        (0, stopped) if stopped != 0 => stopped,
        _ => code,
    }
}

/// Whether `line` is one that a stop made: said after the signal, and not
/// the line "stopped" itself.
pub fn is_noise(line: &str) -> bool {
    by() != 0 && line != "stopped"
}

/// Stop the process at the first signal, for a command that has no
/// runtime of its own to wait in: the line, `hook` with the code (the
/// session log), then the exit. Once per process; a host with no signal
/// keeps the default end.
pub fn exit_on_signal(command: &'static str, hook: impl FnOnce(i32) + Send + 'static) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        let registered = {
            let _inside = rt.enter();
            Signals::register()
        };
        let Some(mut signals) = registered else { return };
        let _ = std::thread::Builder::new().name("stop-signal".into()).spawn(move || {
            let code = rt.block_on(signals.next());
            let say = format!("podssh {command}: {} stopped the {command}\n", named(code));
            let _ = std::io::Write::write_all(&mut std::io::stderr(), say.as_bytes());
            hook(code);
            std::process::exit(code);
        });
    });
}

/// The session log's line of a stopped `podssh proxy`, as its end writes it.
pub fn proxy_log(log: crate::session_log::Place, started: std::time::Instant, start_ms: i64) {
    exit_on_signal("proxy", move |code| {
        let line = crate::session_log::proxy_line(start_ms, started.elapsed().as_millis() as u64, code);
        if let Some(line) = line.filter(|_| log != crate::session_log::Place::Off) {
            let _ = crate::session_log::append(&log, &line);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_code_has_its_name_and_a_stop_makes_a_code() {
        assert_eq!((named(130), named(143)), ("SIGINT", "SIGTERM"));
        // BY is the process's: the one test that stores into it.
        assert_eq!(code_after(0), 0);
        assert!(!is_noise("a visitor failed"));
        BY.store(143, Ordering::SeqCst);
        assert_eq!((code_after(0), code_after(69)), (143, 69));
        assert!(is_noise("the connection closed before a whole head"));
        assert!(!is_noise("stopped"));
        BY.store(0, Ordering::SeqCst);
    }
}
