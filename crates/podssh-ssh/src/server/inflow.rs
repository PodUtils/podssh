//! The client's bytes of a forward on their way to its target (T-1102): a
//! queue of serve's own, bounded in bytes, between russh's channel and the
//! target.
//!
//! russh puts each message of a channel into a queue of 100, and its
//! connection's loop waits, inline, while that queue is full (T-118). A
//! window that grows past what 100 messages hold would make that loop wait
//! behind a slow target, and stop each other channel of the connection. So
//! a task reads the channel at all times ([`take`]) and puts the bytes
//! here; the target's side takes them from here, and the window opens only
//! as the target takes them (T-118's rule), with the growth that the path
//! asks for (T-1083, `super::window`).
//!
//! **The bound.** The bytes here are at most the channel's window: the
//! client sends no more than it was granted, and a grant follows a byte
//! that the target took. A window is at most `CAP` (16 MiB), and [`MOST`]
//! is that cap: a client that keeps to its window never fills the queue,
//! and russh's loop never waits on it. A client that sends past its window
//! finds the queue full, and its own connection waits: the memory stays
//! bounded. A message costs [`MSG_COST`] bytes at the least, so that
//! messages with no data are bounded too.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{ready, Context, Poll};

use bytes::Bytes;
use russh::{ChannelMsg, ChannelReadHalf};
use tokio::io::{AsyncRead, ReadBuf};
use tokio::sync::{mpsc, Semaphore};

use super::audit::Tally;
use super::channel::Window;

/// The most bytes that wait for one forward's target: the cap of a window
/// (T-1083), so that a client that keeps to its window never fills it.
pub const MOST: usize = super::window::CAP as usize;

/// What a message costs at the least: an empty CHANNEL_DATA costs memory
/// too.
pub const MSG_COST: usize = 64;

/// One thing for the target, in the order that the client sent it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Item {
    Data(Bytes),
    /// The client's EOF: the target's half-close.
    Eof,
}

impl Item {
    /// The room that this item takes in a queue of `most` bytes: its bytes,
    /// [`MSG_COST`] at the least, and never more than the whole queue, so
    /// that each item fits.
    fn cost(&self, most: usize) -> u32 {
        let bytes = match self {
            Item::Data(data) => data.len(),
            Item::Eof => 0,
        };
        // `most` is at most u32::MAX (`queue`).
        bytes.max(MSG_COST).min(most) as u32
    }
}

/// What a forward tells of the bytes: a channel's [`Window`], or a
/// stand-in in the tests.
pub(super) trait Meters: Send + Sync + 'static {
    /// `bytes` of the client's data came now.
    fn arrived(&self, bytes: usize);
    /// The target took `bytes`: give them back to the client's window.
    fn grant(&self, bytes: usize);
}

impl Meters for Window {
    fn arrived(&self, bytes: usize) {
        Window::arrived(self, bytes);
    }

    fn grant(&self, bytes: usize) {
        Window::grant(self, bytes);
    }
}

/// A queue that holds `most` bytes at the most (at least [`MSG_COST`]).
pub(super) fn queue(most: usize) -> (Sender, Receiver) {
    let most = most.clamp(MSG_COST, Semaphore::MAX_PERMITS.min(u32::MAX as usize));
    let room = Arc::new(Semaphore::new(most));
    let (tx, rx) = mpsc::unbounded_channel();
    let receiver = Receiver {
        rx,
        room: room.clone(),
        #[cfg(test)]
        most,
    };
    (Sender { tx, room, most }, receiver)
}

/// The side of the queue that russh's channel fills.
pub(super) struct Sender {
    tx: mpsc::UnboundedSender<(Item, u32)>,
    /// The room left, in bytes: each item takes its cost, and gives it back
    /// once the target took it.
    room: Arc<Semaphore>,
    most: usize,
}

impl Sender {
    /// Put `item` behind the others, once there is room for it. `Err` gives
    /// it back when the target's side is gone; a wait for room ends then.
    pub(super) async fn push(&self, item: Item) -> Result<(), Item> {
        let cost = item.cost(self.most);
        match self.room.acquire_many(cost).await {
            Ok(permit) => permit.forget(),
            Err(_) => return Err(item),
        }
        self.tx.send((item, cost)).map_err(|lost| {
            self.room.add_permits(cost as usize);
            let (item, _) = lost.0;
            item
        })
    }
}

/// The side of the queue that the target's side takes from.
pub(super) struct Receiver {
    rx: mpsc::UnboundedReceiver<(Item, u32)>,
    room: Arc<Semaphore>,
    #[cfg(test)]
    most: usize,
}

/// An item's room in the queue, given back when it is dropped: once the
/// target took its bytes, so that the bytes being written count too.
pub(super) struct Held {
    room: Arc<Semaphore>,
    cost: u32,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.room.add_permits(self.cost as usize);
    }
}

impl Receiver {
    /// The next item, with its room; `None` once the channel ended and
    /// each item before its end was taken.
    pub(super) async fn next(&mut self) -> Option<(Item, Held)> {
        std::future::poll_fn(|cx| self.poll_next(cx)).await
    }

    fn poll_next(&mut self, cx: &mut Context<'_>) -> Poll<Option<(Item, Held)>> {
        let got = ready!(self.rx.poll_recv(cx));
        Poll::Ready(got.map(|(item, cost)| (item, Held { room: self.room.clone(), cost })))
    }

    /// The bytes that wait now, or are being written, by their cost.
    #[cfg(test)]
    pub(super) fn queued(&self) -> usize {
        self.most.saturating_sub(self.room.available_permits())
    }
}

impl Drop for Receiver {
    // A sender that waits for room wakes, and hears that no one takes it.
    fn drop(&mut self) {
        self.room.close();
    }
}

/// Read `read` at all times, from its open to its close: each message is
/// taken as it comes, so russh's loop never waits on this channel while the
/// client keeps to its window. Its data goes into `queue`, counted as it
/// comes (`window`'s round trip, `tally`); its extended data, which no
/// target reads, is given back at once; its EOF follows the data before it.
/// The channel's close, or the connection's end, ends the queue behind what
/// waits; a target's side that is gone ends this task.
pub(super) async fn take<M: Meters>(mut read: ChannelReadHalf, queue: Sender, window: M, tally: Arc<Tally>) {
    while let Some(message) = read.wait().await {
        match message {
            ChannelMsg::Data { data } => {
                let n = data.len();
                window.arrived(n);
                tally.took(n);
                if queue.push(Item::Data(data)).await.is_err() {
                    return;
                }
            }
            ChannelMsg::ExtendedData { data, .. } => {
                window.arrived(data.len());
                window.grant(data.len());
            }
            ChannelMsg::Eof => {
                if queue.push(Item::Eof).await.is_err() {
                    return;
                }
            }
            ChannelMsg::Close => return,
            _ => {}
        }
    }
}

/// The queue as a stream of bytes, for a reader that is not serve's (a
/// channel of `-R`, `remote_forward::Forwarded`): a message is given back
/// to the window once the reader took the whole of it. The client's EOF,
/// or the channel's end, is the stream's end.
pub(super) struct Reader<M: Meters> {
    queue: Receiver,
    window: M,
    /// The message being read: what is left of it, its length, its room.
    chunk: Option<(Bytes, usize, Held)>,
    /// The stream's end was read.
    ended: bool,
}

impl<M: Meters> Reader<M> {
    pub(super) fn new(queue: Receiver, window: M) -> Reader<M> {
        Reader { queue, window, chunk: None, ended: false }
    }
}

impl<M: Meters + Unpin> AsyncRead for Reader<M> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        loop {
            if let Some((rest, len, _)) = this.chunk.as_mut() {
                let len = *len;
                if !rest.is_empty() {
                    if buf.remaining() == 0 {
                        return Poll::Ready(Ok(()));
                    }
                    let n = rest.len().min(buf.remaining());
                    buf.put_slice(&rest.split_to(n));
                    if rest.is_empty() {
                        // Its room first, then the window: the room is there
                        // before the bytes that the grant lets in.
                        this.chunk = None;
                        this.window.grant(len);
                    }
                    return Poll::Ready(Ok(()));
                }
                // A message with no data: nothing to read.
                this.chunk = None;
                this.window.grant(len);
                continue;
            }
            if this.ended {
                return Poll::Ready(Ok(()));
            }
            match ready!(this.queue.poll_next(cx)) {
                Some((Item::Data(data), held)) => {
                    let len = data.len();
                    this.chunk = Some((data, len, held));
                }
                Some((Item::Eof, _)) | None => {
                    this.ended = true;
                    return Poll::Ready(Ok(()));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "inflow_tests.rs"]
mod tests;
