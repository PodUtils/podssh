//! The stream under a connection: when its last byte came, when it ended,
//! and a way to end it while the far side is silent.

use std::io::{Error, ErrorKind};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;
use tokio::time::Instant;

pub(super) struct Wire {
    started: Instant,
    /// The last byte, in milliseconds from the start.
    heard: AtomicU64,
    /// The reader and the writer that wait, or `None` once it is cut.
    waiting: Mutex<Option<[Option<Waker>; 2]>>,
    ended: watch::Sender<bool>,
}

impl Wire {
    pub(super) fn new() -> Arc<Wire> {
        Arc::new(Wire {
            started: Instant::now(),
            heard: AtomicU64::new(0),
            waiting: Mutex::new(Some([None, None])),
            ended: watch::channel(false).0,
        })
    }

    pub(super) fn watch<S>(self: &Arc<Self>, inner: S) -> Watched<S> {
        Watched { inner, wire: self.clone() }
    }

    pub(super) fn last_heard(&self) -> Instant {
        self.started + Duration::from_millis(self.heard.load(Ordering::Relaxed))
    }

    /// Resolves once nothing reads or writes the stream any more.
    pub(super) async fn ended(&self) {
        let _ = self.ended.subscribe().wait_for(|ended| *ended).await;
    }

    pub(super) fn has_ended(&self) -> bool {
        *self.ended.borrow()
    }

    /// Fail each read and write from now on, those that wait too.
    fn cut(&self) {
        let waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner).take();
        waiting.into_iter().flatten().flatten().for_each(Waker::wake);
    }

    /// The error of a cut stream; else the caller waits for the cut too.
    fn check(&self, side: usize, cx: &Context<'_>) -> Result<(), Error> {
        match &mut *self.waiting.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(waiting) => {
                if !waiting[side].as_ref().is_some_and(|w| w.will_wake(cx.waker())) {
                    waiting[side] = Some(cx.waker().clone());
                }
                Ok(())
            }
            None => Err(Error::new(ErrorKind::ConnectionAborted, "podssh ended the connection")),
        }
    }
}

/// Cuts its stream when dropped.
pub(super) struct Cut(pub Arc<Wire>);

impl Drop for Cut {
    fn drop(&mut self) {
        self.0.cut();
    }
}

pub(super) struct Watched<S> {
    inner: S,
    wire: Arc<Wire>,
}

impl<S> Drop for Watched<S> {
    fn drop(&mut self) {
        self.wire.ended.send_replace(true);
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Watched<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        self.wire.check(0, cx)?;
        let before = buf.filled().len();
        let polled = Pin::new(&mut self.inner).poll_read(cx, buf);
        if buf.filled().len() > before {
            let now = u64::try_from(self.wire.started.elapsed().as_millis()).unwrap_or(u64::MAX);
            self.wire.heard.store(now, Ordering::Relaxed);
        }
        polled
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Watched<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<std::io::Result<usize>> {
        self.wire.check(1, cx)?;
        Pin::new(&mut self.inner).poll_write(cx, data)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.wire.check(1, cx)?;
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.wire.check(1, cx)?;
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
