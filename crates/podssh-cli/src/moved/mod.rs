//! What a byte pipe on stdin and stdout (`proxy`, `operator`, `pipe`, `mux
//! connect`) says of a failure to a caller that has another way.
//!
//! A failure has the exit code of its cause only while no byte was read from
//! stdin and none was written to stdout: another way then loses nothing.
//! After the first byte each failure is 74, and its line names the cause by
//! one fixed word ([`word`]), as the report of `PODSSH_ERROR_PROGRAM` does.
//!
//! The first bytes of stdin are read before the far end said yes, as they go
//! with the opening of its session: a round trip less. `--hold-stdin` reads
//! nothing before that yes, and then the codes of the causes hold.

mod stdin;

use std::io::Write;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{ready, Context, Poll};

use tokio::io::AsyncWrite;

pub use stdin::{stdin, Stdin};

use crate::channel::Yes;
use crate::exitmap::sysexits;

/// Whether a byte went to stdout, or may have gone.
static WROTE: AtomicBool = AtomicBool::new(false);
/// `--hold-stdin`.
static HOLD: AtomicBool = AtomicBool::new(false);
/// The yes of the far end, where it says one.
static FAR: Mutex<Option<Arc<Yes>>> = Mutex::new(None);
/// Whether the session to a node is up; none for a road that is open before
/// stdin is asked.
static UP: Mutex<Option<Arc<Yes>>> = Mutex::new(None);
/// Why stdout took no more, where its reader is still there.
static UNWRITTEN: Mutex<Option<String>> = Mutex::new(None);
/// The word of the failure that this run said.
static CAUSE: Mutex<Option<&'static str>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// `--hold-stdin` of this run.
pub fn hold(asked: bool) {
    HOLD.store(asked, Ordering::SeqCst);
}

/// Whether stdin waits for the far end's yes.
pub fn holds() -> bool {
    HOLD.load(Ordering::SeqCst)
}

/// The far end of this run is a node, which says yes by `channel`'s verdict.
/// With none, its first byte is the yes, or its silence once the session is
/// [`up`] ([`stdin::SILENCE`]).
pub fn far(channel: Option<&crate::channel::Operator>) {
    *lock(&FAR) = channel.map(|channel| channel.yes.clone());
    *lock(&UP) = Some(Arc::default());
}

/// The layer to the node is up.
pub fn up() {
    if let Some(up) = lock(&UP).as_ref() {
        up.come();
    }
}

/// The open session of this run is the yes: its relay dialed the target
/// before it opened the session.
pub fn open() {
    let yes = Arc::new(Yes::default());
    yes.come();
    answered(&yes);
}

/// The far end of this run said `yes`.
pub fn answered(yes: &Arc<Yes>) {
    *lock(&FAR) = Some(yes.clone());
}

/// stdin and stdout went to a copy that counts nothing: bytes can have moved.
pub fn joined() {
    WROTE.store(true, Ordering::SeqCst);
}

/// Whether a byte of the session moved. No byte of stdin is read after this.
pub fn moved() -> bool {
    stdin::close() || WROTE.load(Ordering::SeqCst)
}

/// The fixed word of the cause that `code` stands for.
pub fn word(code: i32) -> &'static str {
    match code {
        sysexits::EX_USAGE => "usage",
        sysexits::EX_DATAERR => "data",
        sysexits::EX_NOINPUT => "no_input",
        sysexits::EX_UNAVAILABLE => "unavailable",
        sysexits::EX_SOFTWARE => "session",
        sysexits::EX_IOERR => "output",
        sysexits::EX_TEMPFAIL => "try_again",
        sysexits::EX_NOPERM => "refused",
        sysexits::EX_CONFIG => "config",
        _ => "failed",
    }
}

/// The word of the failure that this run said, for its report.
pub fn cause() -> Option<&'static str> {
    *lock(&CAUSE)
}

/// The code and the last line of a failure whose cause has `code`: as they
/// are while nothing moved, else 74 and the line with the word of the cause.
pub fn judged(code: i32, line: String) -> (i32, String) {
    *lock(&CAUSE) = Some(word(code));
    match moved() {
        true => (sysexits::EX_IOERR, format!("{line} [cause: {}]", word(code))),
        false => (code, line),
    }
}

/// The exit code of a run of `verb` that ends with `code`. A failure whose
/// own line named no cause gets one line more where bytes moved, and so does
/// an end without a fault whose stdout took no more.
pub fn settled(verb: &str, code: i32, err: &mut dyn Write) -> i32 {
    if let Some(why) = lock(&UNWRITTEN).take().filter(|_| code == 0) {
        let (code, line) = judged(sysexits::EX_IOERR, format!("stdout could not be written: {why}"));
        let _ = writeln!(err, "podssh {verb}: {line}");
        return code;
    }
    // A child's status, or a signal of the user: no failure of podssh.
    if !crate::error_program::failed(code, crate::error_program::passed_on()) {
        return code;
    }
    if cause().is_some() {
        return code;
    }
    let (judged, line) = judged(code, "the failure came after bytes of the session moved".into());
    if judged != code {
        let _ = writeln!(err, "podssh {verb}: {line}");
    }
    judged
}

/// `result` of stdout, kept where it failed and its reader did not leave: a
/// pipe that is closed ends a run without a fault.
fn kept<T>(result: std::io::Result<T>) -> std::io::Result<T> {
    use std::io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, NotConnected};
    if let Err(e) = &result {
        if !matches!(e.kind(), BrokenPipe | ConnectionReset | ConnectionAborted | NotConnected) {
            lock(&UNWRITTEN).get_or_insert_with(|| podssh_ws::text::said(e));
        }
    }
    result
}

/// stdout of a byte pipe, each write of which counts as moved.
pub struct Counted<W> {
    inner: W,
}

impl<W> Counted<W> {
    pub fn new(inner: W) -> Counted<W> {
        Counted { inner }
    }
}

impl<W: AsyncWrite + Unpin> AsyncWrite for Counted<W> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        let n = kept(ready!(Pin::new(&mut self.inner).poll_write(cx, buf)))?;
        if n > 0 && !WROTE.load(Ordering::Relaxed) {
            WROTE.store(true, Ordering::SeqCst);
            stdin::far_spoke();
        }
        Poll::Ready(Ok(n))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx).map(kept)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx).map(kept)
    }
}
