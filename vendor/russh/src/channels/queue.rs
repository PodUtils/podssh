//! The queue between a session and the [`super::ChannelReadHalf`] of one of
//! its channels.
//!
//! The receive window bounds channel data in bytes. The queue bounds messages
//! by their number. Many small packets would fill the queue before the window
//! is spent and stall the session for every channel. Data that arrives behind
//! other data of any kind is appended to it and takes no new slot. Empty data
//! packets cost the peer no window and are not queued

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

use bytes::{Buf, Bytes, BytesMut};

use super::ChannelMsg;

enum Entry {
    Msg(ChannelMsg),
    /// Consecutive data packets in one buffer. Each stretch is the kind and
    /// length of a part of it, with `Some(ext)` for extended data.
    ///
    /// A stretch takes 16 bytes and the deque may hold twice the capacity
    /// that it uses. 1-byte packets of alternating kinds take 33 times the
    /// window at worst
    Data(BytesMut, VecDeque<(Option<u32>, usize)>),
}

fn data_parts(msg: &ChannelMsg) -> Option<(Option<u32>, &Bytes)> {
    match msg {
        ChannelMsg::Data { data } => Some((None, data)),
        ChannelMsg::ExtendedData { data, ext } => Some((Some(*ext), data)),
        _ => None,
    }
}

/// Data of this size or more is passed on as it came: joining it to other
/// data would copy it, into memory that is new to the process each time. The
/// data of one stretch of the queue is then more than one entry, and still
/// takes one slot (podssh's patch, vendor/patches/russh/).
const WHOLE: usize = 16 * 1024;

/// A run of joined data grows to this size, for the same reason.
const RUN: usize = 256 * 1024;

fn is_data(entry: Option<&Entry>) -> bool {
    match entry {
        Some(Entry::Data(..)) => true,
        Some(Entry::Msg(msg)) => data_parts(msg).is_some(),
        None => false,
    }
}

struct State {
    entries: VecDeque<Entry>,
    /// The slots that the entries take
    slots: usize,
    capacity: usize,
    sender_gone: bool,
    receiver_closed: bool,
    /// The session is the only sender. There is one receiver
    sender_waker: Option<Waker>,
    receiver_waker: Option<Waker>,
}

impl State {
    /// `Err` returns a message that needs a slot when none is free
    fn push(&mut self, msg: ChannelMsg) -> Result<(), ChannelMsg> {
        let Some((ext, data)) = data_parts(&msg) else {
            return self.push_entry(msg);
        };
        // An empty packet costs the peer no window. It must not take a slot
        if data.is_empty() {
            return Ok(());
        }
        if data.len() >= WHOLE {
            return self.push_entry(msg);
        }
        // The tail is a single data message. Convert it to a run that can grow
        if let Some(Entry::Msg(tail)) = self.entries.back()
            && let Some((tail_ext, tail_data)) = data_parts(tail)
            && tail_data.len() < WHOLE
        {
            let mut buf = BytesMut::with_capacity(tail_data.len() + data.len());
            buf.extend_from_slice(tail_data);
            let run = Entry::Data(buf, VecDeque::from([(tail_ext, tail_data.len())]));
            self.entries.pop_back();
            self.entries.push_back(run);
        }
        let Some(Entry::Data(buf, stretches)) = self.entries.back_mut() else {
            return self.push_entry(msg);
        };
        if buf.len() >= RUN {
            return self.push_entry(msg);
        }
        buf.extend_from_slice(data);
        match stretches.back_mut() {
            Some((last, len)) if *last == ext => *len += data.len(),
            _ => stretches.push_back((ext, data.len())),
        }
        Ok(())
    }

    fn pop(&mut self) -> Option<ChannelMsg> {
        let (data, entries) = (is_data(self.entries.front()), self.entries.len());
        let msg = self.pop_msg();
        // A stretch of data gives its slot back with its last entry
        if self.entries.len() < entries && !(data && is_data(self.entries.front())) {
            self.slots -= 1;
        }
        msg
    }

    fn pop_msg(&mut self) -> Option<ChannelMsg> {
        let Some(Entry::Data(buf, stretches)) = self.entries.front_mut() else {
            return match self.entries.pop_front()? {
                Entry::Msg(msg) => Some(msg),
                Entry::Data(..) => None,
            };
        };
        let (ext, len) = stretches.pop_front()?;
        let data = if stretches.is_empty() {
            let Some(Entry::Data(buf, _)) = self.entries.pop_front() else {
                return None;
            };
            buf.freeze()
        } else {
            // A reader that holds a part of the buffer would make every push
            // reallocate and copy the rest. Copy the stretch out
            let data = Bytes::copy_from_slice(buf.get(..len).unwrap_or_default());
            buf.advance(len);
            data
        };
        Some(match ext {
            None => ChannelMsg::Data { data },
            Some(ext) => ChannelMsg::ExtendedData { data, ext },
        })
    }

    fn push_entry(&mut self, msg: ChannelMsg) -> Result<(), ChannelMsg> {
        let joins = data_parts(&msg).is_some() && is_data(self.entries.back());
        if !joins {
            if self.slots >= self.capacity {
                return Err(msg);
            }
            self.slots += 1;
        }
        self.entries.push_back(Entry::Msg(msg));
        Ok(())
    }
}

struct Shared(Mutex<State>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Nothing here panics while holding the lock
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn wake(waker: Option<Waker>) {
    if let Some(waker) = waker {
        waker.wake()
    }
}

/// The receiver is gone or has stopped taking messages
#[derive(Debug)]
pub struct Closed;

pub struct QueueSender(Arc<Shared>);

pub struct QueueReceiver(Arc<Shared>);

/// A queue with `capacity` slots. See the module documentation
pub fn queue(capacity: usize) -> (QueueSender, QueueReceiver) {
    let shared = Arc::new(Shared(Mutex::new(State {
        entries: VecDeque::new(),
        slots: 0,
        capacity: capacity.max(1),
        sender_gone: false,
        receiver_closed: false,
        sender_waker: None,
        receiver_waker: None,
    })));
    (QueueSender(shared.clone()), QueueReceiver(shared))
}

impl std::fmt::Debug for QueueSender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QueueSender").finish_non_exhaustive()
    }
}

impl QueueSender {
    /// Waits for a slot if the message needs one
    pub async fn send(&self, msg: ChannelMsg) -> Result<(), Closed> {
        let mut msg = Some(msg);
        std::future::poll_fn(|cx| {
            let mut state = self.0.lock();
            let Some(next) = msg.take() else {
                return Poll::Ready(Ok(()));
            };
            if state.receiver_closed {
                return Poll::Ready(Err(Closed));
            }
            match state.push(next) {
                Ok(()) => {
                    let waker = state.receiver_waker.take();
                    drop(state);
                    wake(waker);
                    Poll::Ready(Ok(()))
                }
                Err(next) => {
                    msg = Some(next);
                    state.sender_waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }

    /// Fails if the message would have to wait
    pub fn try_send(&self, msg: ChannelMsg) -> Result<(), Closed> {
        let mut state = self.0.lock();
        if state.receiver_closed || state.push(msg).is_err() {
            return Err(Closed);
        }
        let waker = state.receiver_waker.take();
        drop(state);
        wake(waker);
        Ok(())
    }

    pub fn is_closed(&self) -> bool {
        self.0.lock().receiver_closed
    }
}

impl Drop for QueueSender {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.sender_gone = true;
        let waker = state.receiver_waker.take();
        drop(state);
        wake(waker);
    }
}

impl QueueReceiver {
    pub fn poll_recv(&mut self, cx: &mut Context<'_>) -> Poll<Option<ChannelMsg>> {
        let mut state = self.0.lock();
        match state.pop() {
            Some(msg) => {
                let waker = state.sender_waker.take();
                drop(state);
                wake(waker);
                Poll::Ready(Some(msg))
            }
            None if state.sender_gone || state.receiver_closed => Poll::Ready(None),
            None => {
                state.receiver_waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }

    pub async fn recv(&mut self) -> Option<ChannelMsg> {
        std::future::poll_fn(|cx| self.poll_recv(cx)).await
    }

    pub fn is_empty(&self) -> bool {
        self.0.lock().entries.is_empty()
    }

    /// Refuses further messages. Those already queued can still be received
    pub fn close(&mut self) {
        let mut state = self.0.lock();
        state.receiver_closed = true;
        let waker = state.sender_waker.take();
        drop(state);
        wake(waker);
    }
}

impl Drop for QueueReceiver {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(bytes: &'static [u8]) -> ChannelMsg {
        ChannelMsg::Data {
            data: Bytes::from_static(bytes),
        }
    }

    fn stderr(bytes: &'static [u8]) -> ChannelMsg {
        ChannelMsg::ExtendedData {
            data: Bytes::from_static(bytes),
            ext: 1,
        }
    }

    #[tokio::test]
    async fn consecutive_data_shares_a_slot() {
        let (sender, mut receiver) = queue(2);
        for _ in 0..1000 {
            sender.try_send(data(b"ab")).expect("joins the data");
        }
        // Kinds may alternate. An empty packet is dropped
        for _ in 0..1000 {
            sender.try_send(stderr(b"e")).expect("joins the data");
            sender.try_send(data(b"")).expect("dropped");
            sender.try_send(stderr(b"f")).expect("joins the data");
            sender.try_send(data(b"x")).expect("joins the data");
        }
        // Other messages take a slot each. Data behind them takes one too
        sender.try_send(ChannelMsg::Eof).expect("second slot");
        assert!(sender.try_send(data(b"y")).is_err());

        match receiver.recv().await {
            Some(ChannelMsg::Data { data }) => assert_eq!(data.len(), 2000),
            other => panic!("unexpected {other:?}"),
        }
        for _ in 0..1000 {
            match receiver.recv().await {
                Some(ChannelMsg::ExtendedData { data, ext: 1 }) => assert_eq!(&data[..], b"ef"),
                other => panic!("unexpected {other:?}"),
            }
            match receiver.recv().await {
                Some(ChannelMsg::Data { data }) => assert_eq!(&data[..], b"x"),
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(matches!(receiver.recv().await, Some(ChannelMsg::Eof)));
        assert!(receiver.is_empty());
    }

    #[tokio::test]
    async fn data_joins_a_partly_read_run() {
        let (sender, mut receiver) = queue(1);
        // An empty packet is dropped even when the queue is empty
        sender.try_send(data(b"")).expect("dropped");
        assert!(receiver.is_empty());
        sender.try_send(data(b"ab")).expect("the slot");
        sender.try_send(stderr(b"cd")).expect("joins the data");
        sender.try_send(data(b"ef")).expect("joins the data");

        match receiver.recv().await {
            Some(ChannelMsg::Data { data }) => assert_eq!(&data[..], b"ab"),
            other => panic!("unexpected {other:?}"),
        }
        assert!(!receiver.is_empty());
        sender.try_send(data(b"gh")).expect("joins the data");
        sender.try_send(stderr(b"ij")).expect("joins the data");
        assert!(sender.try_send(ChannelMsg::Eof).is_err());

        match receiver.recv().await {
            Some(ChannelMsg::ExtendedData { data, ext: 1 }) => assert_eq!(&data[..], b"cd"),
            other => panic!("unexpected {other:?}"),
        }
        match receiver.recv().await {
            Some(ChannelMsg::Data { data }) => assert_eq!(&data[..], b"efgh"),
            other => panic!("unexpected {other:?}"),
        }
        match receiver.recv().await {
            Some(ChannelMsg::ExtendedData { data, ext: 1 }) => assert_eq!(&data[..], b"ij"),
            other => panic!("unexpected {other:?}"),
        }
        assert!(receiver.is_empty());
    }

    #[tokio::test]
    async fn send_waits_for_a_slot_and_order_is_kept() {
        let (sender, mut receiver) = queue(1);
        sender.send(ChannelMsg::Eof).await.expect("first slot");
        let blocked = tokio::spawn(async move {
            sender.send(ChannelMsg::Close).await.expect("receiver is there");
        });
        tokio::task::yield_now().await;
        assert!(!blocked.is_finished());

        assert!(matches!(receiver.recv().await, Some(ChannelMsg::Eof)));
        assert!(matches!(receiver.recv().await, Some(ChannelMsg::Close)));
        blocked.await.expect("sender task");
        // The sender is gone
        assert!(receiver.recv().await.is_none());
    }

    #[tokio::test]
    async fn close_keeps_what_is_queued_and_refuses_the_rest() {
        let (sender, mut receiver) = queue(4);
        sender.try_send(data(b"a")).expect("slot");
        receiver.close();
        assert!(sender.is_closed());
        assert!(sender.send(data(b"b")).await.is_err());
        assert!(matches!(receiver.recv().await, Some(ChannelMsg::Data { .. })));
        assert!(receiver.recv().await.is_none());
    }

    /// Large data goes through as it came, a long run of small data in parts,
    /// and a stretch of both takes one slot, in order.
    #[tokio::test]
    async fn large_data_is_not_copied_and_a_stretch_takes_one_slot() {
        let (sender, mut receiver) = queue(2);
        let large = Bytes::from(vec![7u8; WHOLE]);
        let small = Bytes::from(vec![8u8; 8 * 1024]);
        for _ in 0..3 {
            sender.try_send(ChannelMsg::Data { data: large.clone() }).expect("the stretch's slot");
            sender.try_send(ChannelMsg::Data { data: small.clone() }).expect("the stretch's slot");
        }
        for _ in 0..64 {
            sender.try_send(ChannelMsg::Data { data: small.clone() }).expect("the stretch's slot");
        }
        sender.try_send(ChannelMsg::Eof).expect("the second slot");
        assert!(sender.try_send(ChannelMsg::Close).is_err());

        let mut sizes = Vec::new();
        for _ in 0..3 {
            let Some(ChannelMsg::Data { data }) = receiver.recv().await else { panic!("data") };
            assert_eq!(data.as_ptr(), large.as_ptr(), "the same bytes, not a copy");
            assert!(sender.try_send(ChannelMsg::Close).is_err(), "the stretch is not read yet");
            let Some(ChannelMsg::Data { data }) = receiver.recv().await else { panic!("data") };
            sizes.push(data.len());
        }
        while let Some(ChannelMsg::Data { data }) = receiver.recv().await {
            sizes.push(data.len());
        }
        // The Eof was taken with the last of these
        assert_eq!(sizes.iter().sum::<usize>(), 67 * small.len(), "{sizes:?}");
        assert!(sizes.iter().all(|size| *size <= RUN + small.len()), "{sizes:?}");
        sender.try_send(ChannelMsg::Close).expect("both slots are free");
        sender.try_send(ChannelMsg::Eof).expect("both slots are free");
        assert!(sender.try_send(ChannelMsg::Eof).is_err());
    }
}
