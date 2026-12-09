//! A connection's stream that serve can close from outside its task
//! (T-1232). russh runs a connection on a task of its own, and dropping
//! its `RunningSession` does not end that task: a client that sent its
//! version line and then nothing holds it in the key exchange, and with it
//! the socket. [`Cut::cut`] drops the socket at once, whatever the task
//! waits for, and wakes the task so that its next read fails and it ends.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll, Waker};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// The stream, until a cut, and the task that last polled it.
struct State<S> {
    inner: Option<S>,
    waker: Option<Waker>,
}

/// A stream that [`Cut::cut`] closes; each poll after it fails.
pub(super) struct Cuttable<S> {
    state: Arc<Mutex<State<S>>>,
}

/// The closer of one [`Cuttable`]; it keeps no stream alive.
#[derive(Clone)]
pub(super) struct Cut {
    close: Arc<dyn Fn() + Send + Sync>,
}

impl Cut {
    /// Close the stream now. A second cut, or one after the stream ended,
    /// does nothing.
    pub(super) fn cut(&self) {
        (self.close)();
    }
}

/// `inner`, closable from outside by the [`Cut`] that comes with it.
pub(super) fn cuttable<S: Send + 'static>(inner: S) -> (Cuttable<S>, Cut) {
    let state = Arc::new(Mutex::new(State { inner: Some(inner), waker: None }));
    let weak: Weak<Mutex<State<S>>> = Arc::downgrade(&state);
    let close = move || {
        let Some(state) = weak.upgrade() else { return };
        let (inner, waker) = {
            let mut state = lock(&state);
            (state.inner.take(), state.waker.take())
        };
        // The socket closes here, outside the lock.
        drop(inner);
        if let Some(waker) = waker {
            waker.wake();
        }
    };
    (Cuttable { state }, Cut { close: Arc::new(close) })
}

/// A poisoned lock still holds a stream that can be closed.
fn lock<S>(state: &Arc<Mutex<State<S>>>) -> MutexGuard<'_, State<S>> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn closed() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, "closed by serve")
}

/// The stream and its task's waker, or the error of a cut.
fn polled<'a, S>(state: &'a mut State<S>, cx: &Context<'_>) -> io::Result<Pin<&'a mut S>>
where
    S: Unpin,
{
    let Some(inner) = state.inner.as_mut() else { return Err(closed()) };
    if !state.waker.as_ref().is_some_and(|w| w.will_wake(cx.waker())) {
        state.waker = Some(cx.waker().clone());
    }
    Ok(Pin::new(inner))
}

impl<S: AsyncRead + Unpin> AsyncRead for Cuttable<S> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let mut state = lock(&self.state);
        match polled(&mut *state, cx) {
            Ok(inner) => inner.poll_read(cx, buf),
            Err(e) => Poll::Ready(Err(e)),
        }
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Cuttable<S> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        let mut state = lock(&self.state);
        match polled(&mut *state, cx) {
            Ok(inner) => inner.poll_write(cx, data),
            Err(e) => Poll::Ready(Err(e)),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let mut state = lock(&self.state);
        match polled(&mut *state, cx) {
            Ok(inner) => inner.poll_flush(cx),
            Err(e) => Poll::Ready(Err(e)),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let mut state = lock(&self.state);
        match polled(&mut *state, cx) {
            Ok(inner) => inner.poll_shutdown(cx),
            // A cut stream is shut already.
            Err(_) => Poll::Ready(Ok(())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A cut closes the far end at once, also while a read of the near end
    /// waits, and that read then fails; a second cut does nothing.
    #[tokio::test]
    async fn a_cut_closes_the_stream_while_a_read_waits() {
        let (near, mut far) = tokio::io::duplex(64);
        let (mut cuttable, cut) = cuttable(near);
        let reading = tokio::spawn(async move {
            let mut buffer = [0u8; 8];
            cuttable.read(&mut buffer).await
        });
        tokio::task::yield_now().await;
        cut.cut();
        cut.cut();
        let mut buffer = [0u8; 8];
        let read = tokio::time::timeout(std::time::Duration::from_secs(5), far.read(&mut buffer)).await;
        assert_eq!(read.expect("the far end sees the close").expect("an EOF"), 0);
        let waited = tokio::time::timeout(std::time::Duration::from_secs(5), reading).await;
        let error = waited.expect("the read ends").expect("no panic").expect_err("a cut read fails");
        assert_eq!(error.kind(), io::ErrorKind::ConnectionAborted);
        assert!(far.write_all(b"x").await.is_err(), "the near end is gone");
    }
}
