//! The one who started a background run, watched until the run is ready: a
//! `start` that was killed or given up before that leaves nothing behind.
//!
//! The run writes a line on the pipe to its starter every half a second,
//! which the starter drops. A write that fails says that nobody waits any
//! more. The same way on each system, however the run was started; a pid
//! could be another process by then.

use std::io::Write;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::watch;

/// The line that says nothing.
pub(super) const WAITS: &str = "podssh-detached waits";
const EVERY: Duration = Duration::from_millis(500);
/// How long the run has to end by itself once its starter is gone.
const ENDS: Duration = Duration::from_secs(5);

/// Whether the run is ready: from then on the pipe is the starter's no more.
static READY: Mutex<bool> = Mutex::new(false);

fn ready() -> MutexGuard<'static, bool> {
    READY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// No line after this; the pipe is the caller's while the guard lives.
pub(super) fn is_ready() -> MutexGuard<'static, bool> {
    let mut ready = ready();
    *ready = true;
    ready
}

/// Watch the starter of this run, on a thread of its own: the value becomes
/// true once it is gone. A run that is not ready then ends within [`ENDS`]
/// also where it hangs, and so does one that is not ready after `most`.
pub fn watch(verb: &'static str, most: Option<Duration>) -> watch::Receiver<bool> {
    let (gone, told) = watch::channel(false);
    let since = Instant::now();
    let beat = move || {
        let mut end: Option<Instant> = None;
        loop {
            std::thread::sleep(EVERY);
            let ready = ready();
            if *ready {
                return;
            }
            let late = most.is_some_and(|most| since.elapsed() >= most);
            if late || end.is_some_and(|end| Instant::now() >= end) {
                if late {
                    let waited = since.elapsed().as_secs();
                    let _ = writeln!(std::io::stderr(), "podssh {verb}: not ready after {waited} s; it ends");
                }
                std::process::exit(crate::exitmap::sysexits::EX_TEMPFAIL);
            }
            if end.is_none() {
                let mut out = std::io::stdout();
                if writeln!(out, "{WAITS}").and_then(|()| out.flush()).is_err() {
                    let _ = gone.send(true);
                    end = Some(Instant::now() + ENDS);
                }
            }
        }
    };
    if crate::detach::is_child() {
        let _ = std::thread::Builder::new().name("detach-starter".into()).spawn(beat);
    }
    told
}

/// Once the starter is gone; never, where it stays.
pub async fn gone(told: &mut watch::Receiver<bool>) {
    if told.wait_for(|gone| *gone).await.is_err() {
        std::future::pending::<()>().await;
    }
}
