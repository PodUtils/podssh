//! What a fault of the program itself (a panic) ends. The release build
//! unwinds, so that the process of a home of `podssh mux` can lose the task
//! of one machine and keep the others. Each other command ends with the
//! first fault, as it did while the release build aborted: half of a session
//! must not go on where a person waits for the whole.

use std::sync::atomic::{AtomicBool, Ordering};

/// A fault ends its task alone: the process of a home, whose machines are
/// such tasks.
static GOES_ON: AtomicBool = AtomicBool::new(false);

/// In a build for tests: a thread that nobody waits for breaks, 1.5 s after
/// the start.
#[cfg(debug_assertions)]
const PLANTED: &str = "PODSSH_TEST_FAULT";

/// At the start of the process: a fault is said, then the process aborts,
/// but not one that [`goes_on`]. A build for tests unwinds, as it did, but
/// where a test asks for a planted fault.
pub fn install() {
    #[cfg(debug_assertions)]
    {
        if std::env::var_os(PLANTED).is_none() {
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
        if !GOES_ON.load(Ordering::SeqCst) {
            std::process::abort();
        }
    }));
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
