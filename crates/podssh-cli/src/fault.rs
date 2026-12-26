//! What a fault of the program itself (a panic) ends. The release build
//! unwinds, so that the process of a home of `podssh mux` can lose the task
//! of one machine and keep the others. Each other command ends with the
//! first fault, as it did while the release build aborted: half of a session
//! must not go on where a person waits for the whole.

use std::sync::atomic::{AtomicBool, Ordering};

/// A fault ends its task alone: the process of a home, whose machines are
/// such tasks.
static GOES_ON: AtomicBool = AtomicBool::new(false);

/// At the start of the process: a fault is said, then the process aborts,
/// but not one that [`goes_on`]. A build for tests unwinds, as it did, but
/// where a test asks for a planted fault.
pub fn install() {
    podssh_ssh::terminal::caught_by(caught);
    #[cfg(debug_assertions)]
    {
        if std::env::var_os(crate::mux::home::names_tests::FAULT).is_none() {
            return;
        }
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            panic!("a planted fault of a thread");
        });
    }
    let said = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        said(info);
        if ends(GOES_ON.load(Ordering::SeqCst), caught()) {
            std::process::abort();
        }
    }));
}

/// Whether a fault ends the process: not in one that goes on, and not where
/// the network stack catches it.
fn ends(goes_on: bool, caught: bool) -> bool {
    !goes_on && !caught
}

/// Whether the network stack of WARP or ZeroTier catches the fault of this
/// thread: one connection inside the network ends, and the session goes on.
/// A hook of a fault asks it before it ends or gives back anything.
pub(crate) fn caught() -> bool {
    #[cfg(any(feature = "warp", feature = "zerotier"))]
    {
        pod_netstack::panic_is_caught()
    }
    #[cfg(not(any(feature = "warp", feature = "zerotier")))]
    {
        false
    }
}

/// From now on a fault ends the task that it is in and no other; `say` gets
/// one line of it.
pub fn goes_on(say: impl Fn(&str) + Send + Sync + 'static) {
    GOES_ON.store(true, Ordering::SeqCst);
    std::panic::set_hook(Box::new(move |info| {
        let at = info.location().map_or_else(|| "?".to_string(), ToString::to_string);
        let why = info.payload_as_str().unwrap_or("no reason given");
        say(&format!("a fault of the program at {at}: {why}"));
    }));
}

/// `task` is one that a process that [`goes_on`] cannot do without: a fault in
/// it ends the process, and whoever watches it starts it again. A task that
/// is aborted or ends by itself does nothing.
pub fn needed(task: tokio::task::JoinHandle<()>) -> tokio::task::AbortHandle {
    let abort = task.abort_handle();
    tokio::spawn(async move {
        if task.await.is_err_and(|e| e.is_panic()) {
            std::process::abort();
        }
    });
    abort
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_ends_the_process_unless_somebody_catches_it() {
        for (goes_on, caught, want) in
            [(false, false, true), (false, true, false), (true, false, false), (true, true, false)]
        {
            assert_eq!(ends(goes_on, caught), want, "goes on {goes_on}, caught {caught}");
        }
        assert!(!caught(), "a test runs in no network stack");
    }
}
