//! The one who started a background run, watched until the run is ready: a
//! `start` that was killed or given up before that leaves nothing behind.
//!
//! The run writes a line on the pipe to its starter every half a second,
//! which the starter drops. A write that fails says that nobody waits any
//! more. The same way on each system, however the run was started; a pid
//! could be another process by then.
//!
//! A starter that lives and does not read holds such a write for ever, so the
//! limit of the start has a thread of its own, which waits for no write.

use std::io::Write;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::watch;

/// The line that says nothing.
pub(super) const WAITS: &str = "podssh-detached waits";
const EVERY: Duration = Duration::from_millis(500);
/// How long the run has to end by itself once its starter is gone.
const ENDS: Duration = Duration::from_secs(5);
/// How long the last line of a run that is late may take.
const SAYS: Duration = Duration::from_secs(1);

/// Who writes to the starter now.
static PIPE: Mutex<()> = Mutex::new(());
/// Where the run stands: it leaves [`WAITING`] once, for one of the others.
static STANDS: AtomicU8 = AtomicU8::new(WAITING);
const WAITING: u8 = 0;
const READY: u8 = 1;
const OVER: u8 = 2;

/// A replacement keeps the detached streams. Only the first binary can
/// answer the starter on the original pipe.
pub(crate) fn awaiting_ready() -> bool {
    crate::detach::is_child() && !crate::node_upgrade::took() && STANDS.load(Ordering::SeqCst) == WAITING
}

fn pipe() -> MutexGuard<'static, ()> {
    PIPE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the run stands at `at` from now on, where it waited until now.
fn stands(at: u8) -> bool {
    STANDS.compare_exchange(WAITING, at, Ordering::SeqCst, Ordering::SeqCst).is_ok()
}

/// No line after this; the pipe is the caller's while the guard lives.
pub(super) fn is_ready() -> MutexGuard<'static, ()> {
    let pipe = pipe();
    if !stands(READY) && STANDS.load(Ordering::SeqCst) == OVER {
        // The process ends at this moment, and says nothing of ready.
        loop {
            std::thread::park();
        }
    }
    pipe
}

/// End this run with `line`, unless it is ready.
fn over(line: Option<String>) {
    if !stands(OVER) {
        return;
    }
    if let Some(line) = line {
        // Nobody may read this one either.
        let (tell, told) = std::sync::mpsc::channel();
        let say = move || {
            let _ = writeln!(std::io::stderr(), "{line}");
            let _ = tell.send(());
        };
        if std::thread::Builder::new().spawn(say).is_ok() {
            let _ = told.recv_timeout(SAYS);
        }
    }
    std::process::exit(crate::exitmap::sysexits::EX_TEMPFAIL);
}

/// Watch the starter of this run, on a thread of its own: the value becomes
/// true once it is gone. A run that is not ready then ends within [`ENDS`]
/// also where it hangs, and so does one that is not ready after `most`.
pub fn watch(verb: &'static str, most: Option<Duration>) -> watch::Receiver<bool> {
    let (gone, told) = watch::channel(false);
    let since = Instant::now();
    let waiting = || STANDS.load(Ordering::SeqCst) == WAITING;
    let beat = move || loop {
        std::thread::sleep(EVERY);
        let pipe = pipe();
        if !waiting() {
            return;
        }
        let mut out = std::io::stdout();
        if writeln!(out, "{WAITS}").and_then(|()| out.flush()).is_err() {
            drop(pipe);
            let _ = gone.send(true);
            std::thread::sleep(ENDS);
            return over(None);
        }
    };
    let limit = move || {
        let Some(most) = most else { return };
        while waiting() {
            let left = most.saturating_sub(since.elapsed());
            if left.is_zero() {
                let waited = since.elapsed().as_secs();
                return over(Some(format!("podssh {verb}: not ready after {waited} s; it ends")));
            }
            std::thread::sleep(left.min(EVERY));
        }
    };
    if crate::detach::is_child() {
        let _ = std::thread::Builder::new().name("detach-starter".into()).spawn(beat);
        if most.is_some() {
            let _ = std::thread::Builder::new().name("detach-limit".into()).spawn(limit);
        }
    }
    told
}

/// Once the starter is gone; never, where it stays.
pub async fn gone(told: &mut watch::Receiver<bool>) {
    if told.wait_for(|gone| *gone).await.is_err() {
        std::future::pending::<()>().await;
    }
}
