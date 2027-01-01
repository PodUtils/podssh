//! When the node said yes. An operator sends its first bytes with its proof,
//! before the node's verdict, so a read of the application is no sign of a
//! yes. The verdict is the node's second frame: once it is in the channel,
//! the channel judges it before it touches the application again, so the
//! first touch after that frame is the yes. The layer and the channel run as
//! parts of one task, so no touch falls between the two.

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{ready, Context, Poll, Waker};

use podssh_relay::e2e::{Error, MAGIC};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::task::coop;

/// The frames of the node up to its verdict: its part of the handshake, then
/// the verdict.
const TO_VERDICT: usize = 2;

/// Whether the node let the operator in.
#[derive(Debug, Default)]
pub struct Yes {
    verdict: AtomicBool,
    come: AtomicBool,
    /// The application failed a read or a write of the channel, or left.
    app_failed: AtomicBool,
    waiting: Mutex<Vec<Waker>>,
}

impl Yes {
    pub fn has_come(&self) -> bool {
        self.come.load(Ordering::SeqCst)
    }

    /// Whether the channel's end `e` is a cut. A write to a layer that ended
    /// is one too, as the end that a read finds: bytes of this side were
    /// under way. An application that failed or left is none.
    pub fn cut_by(&self, e: &Error) -> bool {
        matches!(e, Error::Cut) || matches!(e, Error::Io(_)) && !self.app_failed.load(Ordering::SeqCst)
    }

    /// The far end said yes: each that waits goes on.
    pub fn come(&self) {
        if !self.come.swap(true, Ordering::SeqCst) {
            self.wake();
        }
    }

    fn wake(&self) {
        let waiting = std::mem::take(&mut *self.waiting.lock().unwrap_or_else(|e| e.into_inner()));
        waiting.into_iter().for_each(Waker::wake);
    }

    pub fn poll(&self, cx: &mut Context<'_>) -> Poll<()> {
        if self.has_come() {
            return Poll::Ready(());
        }
        let mut waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        if !waiting.iter().any(|waker| waker.will_wake(cx.waker())) {
            waiting.push(cx.waker().clone());
        }
        drop(waiting);
        // It can have come before the waker was in its place.
        match self.has_come() {
            true => Poll::Ready(()),
            false => Poll::Pending,
        }
    }

    /// Until the node said yes; for ever where it does not.
    pub async fn wait(&self) {
        std::future::poll_fn(|cx| self.poll(cx)).await;
    }
}

/// The frames of the node, counted in its bytes as the layer writes them.
#[derive(Debug, Default)]
struct Frames {
    magic: usize,
    /// The first byte of a length whose second did not come yet.
    half: Option<u8>,
    body: usize,
    whole: usize,
}

impl Frames {
    /// Whether the verdict is whole once `bytes` came too.
    fn take(&mut self, mut bytes: &[u8]) -> bool {
        let magic = (MAGIC.len() - self.magic).min(bytes.len());
        self.magic += magic;
        bytes = &bytes[magic..];
        while self.whole < TO_VERDICT && !bytes.is_empty() {
            if self.body > 0 {
                let n = self.body.min(bytes.len());
                self.body -= n;
                self.whole += usize::from(self.body == 0);
                bytes = &bytes[n..];
                continue;
            }
            match self.half.take() {
                None => self.half = Some(bytes[0]),
                Some(high) => self.body = usize::from(u16::from_be_bytes([high, bytes[0]])),
            }
            bytes = &bytes[1..];
        }
        self.whole >= TO_VERDICT
    }
}

/// The layer's side of the channel, which sees the verdict go in.
pub(super) struct Hearing<P> {
    pub pipe: P,
    frames: Option<Frames>,
    yes: Arc<Yes>,
}

impl<P> Hearing<P> {
    pub fn new(pipe: P, yes: Arc<Yes>) -> Hearing<P> {
        Hearing { pipe, frames: Some(Frames::default()), yes }
    }
}

impl<P: AsyncRead + Unpin> AsyncRead for Hearing<P> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.pipe).poll_read(cx, buf)
    }
}

impl<P: AsyncWrite + Unpin> AsyncWrite for Hearing<P> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        let n = ready!(Pin::new(&mut self.pipe).poll_write(cx, buf))?;
        if self.frames.as_mut().is_some_and(|frames| frames.take(&buf[..n])) {
            self.frames = None;
            self.yes.verdict.store(true, Ordering::SeqCst);
            self.yes.wake();
        }
        Poll::Ready(Ok(n))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.pipe).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.pipe).poll_shutdown(cx)
    }
}

/// The application's side of the channel, whose first touch after the
/// verdict is the yes.
pub(super) struct Touched<A> {
    pub app: A,
    pub yes: Arc<Yes>,
}

impl<A> Touched<A> {
    /// The budget of the task first: without it the channel can leave a
    /// verdict that is there unread, and read the application.
    fn touch(&self, cx: &mut Context<'_>) -> Poll<()> {
        if !self.yes.has_come() {
            ready!(coop::poll_proceed(cx)).made_progress();
            if self.yes.verdict.load(Ordering::SeqCst) {
                self.yes.come();
            }
        }
        Poll::Ready(())
    }

    fn done<T>(&self, did: Poll<std::io::Result<T>>) -> Poll<std::io::Result<T>> {
        if matches!(did, Poll::Ready(Err(_))) {
            self.yes.app_failed.store(true, Ordering::SeqCst);
        }
        did
    }
}

impl<A: AsyncRead + Unpin> AsyncRead for Touched<A> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        ready!(self.touch(cx));
        let did = Pin::new(&mut self.app).poll_read(cx, buf);
        self.done(did)
    }
}

impl<A: AsyncWrite + Unpin> AsyncWrite for Touched<A> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        ready!(self.touch(cx));
        let did = Pin::new(&mut self.app).poll_write(cx, buf);
        self.done(did)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let did = Pin::new(&mut self.app).poll_flush(cx);
        self.done(did)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let did = Pin::new(&mut self.app).poll_shutdown(cx);
        self.done(did)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The verdict is the second frame after the magic, in whatever pieces
    /// the bytes come.
    #[test]
    fn the_second_frame_is_the_verdict_in_any_pieces() {
        let mut bytes = MAGIC.to_vec();
        bytes.extend([1, 2]);
        bytes.extend([7; 258]);
        let verdict = bytes.len() + 2 + 20;
        bytes.extend([0, 20]);
        bytes.extend([9; 20]);
        bytes.extend([0, 5, 1, 1, 1, 1, 1]);
        for piece in [1, 2, 3, 7, 64, 1000] {
            let (mut frames, mut at) = (Frames::default(), 0);
            for part in bytes.chunks(piece) {
                at += part.len();
                assert_eq!(frames.take(part), at >= verdict, "{at} bytes in pieces of {piece}");
            }
        }
    }

    /// The yes is the node's verdict, and never a read of the application:
    /// that comes before it, as the first bytes go with the proof. A node
    /// that refuses gives none.
    #[tokio::test]
    async fn only_the_verdict_of_the_node_is_its_yes() {
        use crate::channel::{late, node_end, Ends, Expect, Operator};
        use podssh_relay::e2e::{ends, Ask};
        use podssh_relay::identity::{Identity, PublicKey};
        use tokio::io::AsyncWriteExt;

        for lets_in in [true, false] {
            let (identity, node) = (Arc::new(Identity::from_seed(&[1; 32])), Identity::from_seed(&[2; 32]));
            let (expect, yes) = (Expect::Ticket(node.public()), Arc::<Yes>::default());
            let (app, mut near) = tokio::io::duplex(1024);
            near.write_all(b"before the verdict").await.unwrap();
            let channel = Operator { identity, expect, route: None, yes: yes.clone() };
            let Ends { mut stream, session, .. } = late(app, Some(channel), |_| {});
            let admit =
                Arc::new(move |_: &PublicKey, _: &Ask| if lets_in { Ok(()) } else { Err("not today".to_string()) });
            let node = node_end("test", node, admit);
            let (mut link, far) = tokio::io::duplex(64 * 1024);
            let serving = async move {
                let (target, _held) = tokio::io::duplex(1024);
                ends::serve_node(far, &node, || async move { Ok::<_, String>(target) }).await;
            };
            // The layer and the channel are parts of one task, as in a run.
            let carried =
                async { tokio::join!(tokio::io::copy_bidirectional(&mut stream, &mut link), session.unwrap()).1 };
            let ended = tokio::select! {
                () = yes.wait() => None,
                (ended, ()) = async { tokio::join!(carried, serving) } => Some(ended),
            };
            assert_eq!(yes.has_come(), lets_in);
            assert_eq!(ended.is_some_and(|ended| ended.is_err()), !lets_in);
        }
    }
}
