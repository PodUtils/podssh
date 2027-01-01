//! stdin of a byte pipe. Its first bytes come from a read of our own, so that
//! the run knows at its end whether a byte was taken: tokio's stdin reads on a
//! thread, and a read that nobody waits for any more can still take bytes
//! that belong to the caller's next way. On Unix the thread waits until there
//! is something to read and then asks a gate; on Windows a pipe cannot be
//! waited on, so the gate ends the read that waits. After the first bytes the
//! question is settled, and tokio's stdin goes on.

use std::io::{self, Read};
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex};
use std::task::{ready, Context, Poll};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, ReadBuf};
use tokio::sync::oneshot;

use crate::channel::Yes;

/// How long an open session with a silent far end holds stdin with
/// `--hold-stdin`, where that end says no yes of its own: a service that
/// waits for its client never speaks first.
pub(super) const SILENCE: Duration = Duration::from_secs(5);
/// The first read: more than the first line of SSH and its first packet.
const FIRST: usize = 16 * 1024;
/// How long the end of a run waits for a read that goes on.
const ENDS: Duration = Duration::from_millis(500);

/// Where the first read stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reads {
    /// None goes on, and one may begin.
    Open,
    /// One goes on.
    Going,
    /// The run is over: none begins.
    Closed,
}

/// The gate of the first read: whether one may begin, and whether one took
/// bytes.
struct Gate {
    state: Mutex<(Reads, bool)>,
    changed: Condvar,
}

static GATE: Gate = Gate { state: Mutex::new((Reads::Open, false)), changed: Condvar::new() };

impl Gate {
    fn state(&self) -> std::sync::MutexGuard<'_, (Reads, bool)> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `read`, unless the run is over: then nothing is read.
    fn pass(&self, read: impl FnOnce() -> io::Result<usize>) -> Option<io::Result<usize>> {
        {
            let mut state = self.state();
            if state.0 == Reads::Closed {
                return None;
            }
            state.0 = Reads::Going;
        }
        let got = read();
        let mut state = self.state();
        state.1 |= matches!(got, Ok(n) if n > 0);
        if state.0 == Reads::Going {
            state.0 = Reads::Open;
        }
        self.changed.notify_all();
        Some(got)
    }

    /// Whether the first read took bytes; none begins from now on. One that
    /// goes on is ended by `stop`; where it does not end, it may take bytes
    /// yet, unless `idle` says that it waits for a person.
    fn close(&self, stop: impl Fn(), idle: impl Fn() -> bool) -> bool {
        let (until, mut state) = (Instant::now() + ENDS, self.state());
        while state.0 == Reads::Going && Instant::now() < until {
            stop();
            let wait = self.changed.wait_timeout(state, Duration::from_millis(5));
            state = wait.unwrap_or_else(|e| e.into_inner()).0;
        }
        let still = state.0 == Reads::Going;
        state.0 = Reads::Closed;
        state.1 || still && !idle()
    }
}

/// Whether a byte of stdin was read; none is read after this.
pub(super) fn close() -> bool {
    GATE.close(system::stop, system::a_person_s)
}

/// The far end's first byte, or its silence, for a far end with no yes.
static SPOKE: Mutex<Option<Arc<Yes>>> = Mutex::new(None);

fn spoke() -> Arc<Yes> {
    super::lock(&SPOKE).get_or_insert_default().clone()
}

/// The far end gave its first byte.
pub(super) fn far_spoke() {
    spoke().come();
}

/// stdin.
pub struct Stdin {
    /// What must come before the first read, with `--hold-stdin`.
    held: Option<Pin<Box<dyn Future<Output = ()> + Send>>>,
    first: First,
}

enum First {
    Unread,
    Reading(oneshot::Receiver<io::Result<Vec<u8>>>),
    /// The bytes of the first read that no reader took yet.
    Got(Vec<u8>, usize),
    Ended,
    Rest(tokio::io::Stdin),
}

/// stdin of this run, held until the far end's yes where the user asked so.
pub fn stdin() -> Stdin {
    let held = super::holds().then(|| {
        let held: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(async {
            let (far, up) = (super::lock(&super::FAR).clone(), super::lock(&super::UP).clone());
            match far {
                Some(yes) => yes.wait().await,
                None => {
                    if let Some(up) = up {
                        up.wait().await;
                    }
                    let _ = tokio::time::timeout(SILENCE, spoke().wait()).await;
                }
            }
        });
        held
    });
    Stdin { held, first: First::Unread }
}

/// The first bytes of stdin, read on a thread; nothing once the run is over.
fn read_first() -> io::Result<oneshot::Receiver<io::Result<Vec<u8>>>> {
    let (tell, told) = oneshot::channel();
    let read = move || loop {
        system::ready();
        let mut bytes = vec![0; FIRST];
        let Some(got) = GATE.pass(|| io::stdin().lock().read(&mut bytes)) else { return };
        let again = |e: &io::Error| matches!(e.kind(), io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock);
        if got.as_ref().is_err_and(again) {
            continue;
        }
        let _ = tell.send(got.map(|n| {
            bytes.truncate(n);
            bytes
        }));
        return;
    };
    let thread = std::thread::Builder::new().name("podssh-stdin".into()).spawn(read)?;
    system::reads_on(thread);
    Ok(told)
}

impl AsyncRead for Stdin {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        if let First::Rest(rest) = &mut this.first {
            return Pin::new(rest).poll_read(cx, buf);
        }
        if let Some(held) = &mut this.held {
            ready!(held.as_mut().poll(cx));
            this.held = None;
        }
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        loop {
            match &mut this.first {
                First::Unread => this.first = First::Reading(read_first()?),
                First::Reading(told) => match ready!(Pin::new(told).poll(cx)) {
                    Ok(Ok(bytes)) if bytes.is_empty() => this.first = First::Ended,
                    Ok(Ok(bytes)) => this.first = First::Got(bytes, 0),
                    Ok(Err(e)) => {
                        this.first = First::Ended;
                        return Poll::Ready(Err(e));
                    }
                    // The run is over.
                    Err(_) => this.first = First::Ended,
                },
                First::Got(bytes, at) => {
                    let n = buf.remaining().min(bytes.len() - *at);
                    buf.put_slice(&bytes[*at..*at + n]);
                    *at += n;
                    if *at == bytes.len() {
                        this.first = First::Rest(tokio::io::stdin());
                    }
                    return Poll::Ready(Ok(()));
                }
                First::Ended => return Poll::Ready(Ok(())),
                First::Rest(rest) => return Pin::new(rest).poll_read(cx, buf),
            }
        }
    }
}

#[cfg(unix)]
mod system {
    /// Wait until a read of stdin gives something: bytes, an end or an error.
    /// `select`, as `poll` of macOS does not know a terminal.
    pub(super) fn ready() {
        // SAFETY: a set of this call's own that holds the number 0 alone; a
        // closed stdin fails with EBADF, and the read then says its end.
        unsafe {
            let mut set: libc::fd_set = std::mem::zeroed();
            libc::FD_ZERO(&mut set);
            libc::FD_SET(libc::STDIN_FILENO, &mut set);
            let none = std::ptr::null_mut();
            libc::select(libc::STDIN_FILENO + 1, &mut set, none, none, std::ptr::null_mut());
        }
    }

    pub(super) fn reads_on(_: std::thread::JoinHandle<()>) {}

    /// A read that began has what it reads, and ends by itself.
    pub(super) fn stop() {}

    pub(super) fn a_person_s() -> bool {
        false
    }
}

#[cfg(windows)]
mod system {
    use std::os::windows::io::AsRawHandle;
    use std::sync::Mutex;
    use std::thread::JoinHandle;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_CHAR};
    use windows_sys::Win32::System::IO::{CancelIoEx, CancelSynchronousIo};

    /// The thread of the first read.
    static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

    /// Nothing says it of a pipe: the read itself waits.
    pub(super) fn ready() {}

    pub(super) fn reads_on(thread: JoinHandle<()>) {
        *super::super::lock(&THREAD) = Some(thread);
    }

    /// End the read that waits, on a pipe of either kind. It then took no
    /// byte, or it says how many.
    pub(super) fn stop() {
        if let Some(thread) = super::super::lock(&THREAD).as_ref() {
            // SAFETY: the handle of a thread that this process holds, and
            // that of its stdin; a handle with no read refuses, and nothing
            // is done.
            unsafe {
                CancelSynchronousIo(thread.as_raw_handle() as HANDLE);
                CancelIoEx(std::io::stdin().as_raw_handle() as HANDLE, std::ptr::null());
            }
        }
    }

    /// A console gives a line once a person ends it: a read of it that
    /// cannot be ended took nothing.
    pub(super) fn a_person_s() -> bool {
        // SAFETY: a question about this process's own stdin.
        unsafe { GetFileType(std::io::stdin().as_raw_handle() as HANDLE) == FILE_TYPE_CHAR }
    }
}

#[cfg(not(any(unix, windows)))]
mod system {
    pub(super) fn ready() {}
    pub(super) fn reads_on(_: std::thread::JoinHandle<()>) {}
    pub(super) fn stop() {}
    pub(super) fn a_person_s() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate() -> Arc<Gate> {
        Arc::new(Gate { state: Mutex::new((Reads::Open, false)), changed: Condvar::new() })
    }

    /// No read begins once the run is over, and the run knows of each byte
    /// that a read took, also one that ended while the run ended.
    #[test]
    fn the_gate_knows_of_each_byte_and_lets_none_through_after() {
        let never = || false;
        let closed = gate();
        assert!(!closed.close(|| (), never), "nothing was read");
        assert!(closed.pass(|| unreachable!("a read after the end")).is_none());

        for (got, took) in [(3, true), (0, false)] {
            let read = gate();
            assert_eq!(read.pass(|| Ok(got)).unwrap().unwrap(), got);
            assert_eq!(read.close(|| (), never), took, "{got} bytes");
        }

        // A read that the end finds going on, and that `stop` ends.
        for (got, took) in [(3, true), (0, false)] {
            let (slow, (go, goes), (end, ends)) =
                (gate(), std::sync::mpsc::channel(), std::sync::mpsc::channel::<usize>());
            let reading = slow.clone();
            let thread = std::thread::spawn(move || {
                reading.pass(|| {
                    go.send(()).unwrap();
                    Ok(ends.recv().unwrap())
                })
            });
            goes.recv().unwrap();
            let stop = || {
                let _ = end.send(got);
            };
            assert_eq!(slow.close(stop, never), took, "{got} bytes at the end");
            thread.join().unwrap();
        }
    }

    /// A read that does not end may take bytes yet: that is no "nothing was
    /// read", but for a console, which waits for a person.
    #[test]
    fn a_read_that_does_not_end_counts_but_for_a_person() {
        for person in [false, true] {
            let (stuck, (go, goes)) = (gate(), std::sync::mpsc::channel());
            let reading = stuck.clone();
            std::thread::spawn(move || {
                reading.pass(|| {
                    go.send(()).unwrap();
                    loop {
                        std::thread::park();
                    }
                })
            });
            goes.recv().unwrap();
            assert_eq!(stuck.close(|| (), || person), !person);
        }
    }
}
