//! The end of an SFTP session's stream, as its reader met it: EOF or an
//! error. A request that went out as the channel closed can wait for a
//! reply that never comes, as the library fails only the requests that it
//! held then; each wait of a pipeline also ends at this, after a short grace
//! for replies already read (T-1240).

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use futures_util::stream::{Stream, StreamExt};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::Notify;

/// The time that replies read before the end take to reach their requests.
const GRACE: Duration = Duration::from_secs(1);

/// Whether the session's stream ended.
#[derive(Default)]
pub(super) struct Gone {
    set: AtomicBool,
    notify: Notify,
}

impl Gone {
    fn mark(&self) {
        self.set.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    /// Ready once the stream ended, and the grace passed.
    async fn ended(&self) {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.set.load(Ordering::SeqCst) {
                break;
            }
            notified.await;
        }
        tokio::time::sleep(GRACE).await;
    }
}

/// Why a wait for the next reply ended with none.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Ended {
    /// Its limit passed.
    Elapsed,
    /// The session's stream ended.
    Gone,
}

/// The next item of `replies` within `limit`, unless the stream ended first.
pub(super) async fn next<S: Stream + Unpin>(
    gone: &Gone,
    limit: Duration,
    replies: &mut S,
) -> Result<Option<S::Item>, Ended> {
    tokio::select! {
        biased;
        got = tokio::time::timeout(limit, replies.next()) => got.map_err(|_| Ended::Elapsed),
        () = gone.ended() => Err(Ended::Gone),
    }
}

/// `inner`, whose reader marks `gone` at its end.
pub(super) struct Watched<S> {
    pub(super) inner: S,
    pub(super) gone: Arc<Gone>,
}

impl<S: AsyncRead + Unpin> AsyncRead for Watched<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let (room, before) = (buf.remaining(), buf.filled().len());
        let polled = Pin::new(&mut self.inner).poll_read(cx, buf);
        match &polled {
            Poll::Ready(Err(_)) => self.gone.mark(),
            Poll::Ready(Ok(())) if room > 0 && buf.filled().len() == before => self.gone.mark(),
            _ => {}
        }
        polled
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Watched<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, data)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::stream;
    use tokio::io::AsyncReadExt;

    /// The reader's EOF ends a wait for a reply that never comes, after the
    /// grace; with the stream open, the wait runs to its limit; a reply that
    /// is there is taken first.
    #[tokio::test(start_paused = true)]
    async fn a_wait_ends_at_the_stream_s_end_or_its_limit() {
        let (near, far) = tokio::io::duplex(64);
        let gone = Arc::new(Gone::default());
        let mut watched = Watched { inner: near, gone: gone.clone() };
        let mut never = stream::pending::<u8>();
        let open = next(&gone, Duration::from_secs(60), &mut never).await;
        assert_eq!(open, Err(Ended::Elapsed), "open: the limit");
        let mut ready = stream::iter([7u8]);
        drop(far);
        let mut buf = [0u8; 8];
        assert_eq!(watched.read(&mut buf).await.unwrap(), 0, "EOF");
        assert_eq!(next(&gone, Duration::from_secs(60), &mut ready).await, Ok(Some(7)), "a reply there first");
        let started = tokio::time::Instant::now();
        assert_eq!(next(&gone, Duration::from_secs(60), &mut never).await, Err(Ended::Gone));
        assert_eq!(started.elapsed(), GRACE, "after the grace, not the limit");
    }
}
