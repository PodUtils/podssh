//! A pipe endpoint owned by a stream client.
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::pump::End;

/// An end of `podssh pipe` as one stream; a program's child is waited for
/// once the stream goes, so that none stays a zombie.
pub(crate) struct Joined {
    io: tokio::io::Join<crate::pipe::pump::Reader, crate::pipe::pump::Writer>,
    child: Option<tokio::process::Child>,
    stop_child: bool,
}

impl Joined {
    pub(crate) fn of(end: End) -> Joined {
        Joined { io: tokio::io::join(end.read, end.write), child: end.child, stop_child: false }
    }

    pub(crate) fn proxy(end: End) -> Joined {
        let mut joined = Self::of(end);
        joined.stop_child = true;
        joined
    }
}

impl Drop for Joined {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            if self.stop_child {
                let _ = child.start_kill();
            }
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    let _ = child.wait().await;
                });
            }
        }
    }
}

impl AsyncRead for Joined {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl AsyncWrite for Joined {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.io).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
