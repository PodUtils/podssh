//! What a fault of the program itself (a panic) ends. The release build
//! unwinds, so that the process of a home of `podssh mux` can lose the task
//! of one machine and keep the others. Each other command ends with the
//! first fault, as it did while the release build aborted: half of a session
//! must not go on where a person waits for the whole.

use std::sync::atomic::{AtomicBool, Ordering};

/// A fault ends its task alone.
static GOES_ON: AtomicBool = AtomicBool::new(false);

/// At the start of the process: a fault is said, then the process aborts,
/// but not one that [`goes_on`]. A build for tests unwinds, as it did.
pub fn install() {
    if cfg!(debug_assertions) {
        return;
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
