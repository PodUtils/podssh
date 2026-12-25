//! A client channel whose window opens as its reader takes the data, not as
//! the data arrives (podssh's patch, vendor/patches/russh/). russh's client
//! adjusts a window at each data message, read or not: a reader that stops
//! is held only by the channel's queue, and past it the session's loop
//! waits, and with it each other channel of the connection.
//!
//! The bytes that wait for the reader count as still in the window: the
//! handler's `window_target` and `window_low` rule as before, and a reader
//! that keeps up sees the window of before. An adjust that such bytes held
//! back goes out once the reader took enough of them: it wakes the loop for
//! that, once for each adjust.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, OnceLock};

use tokio::sync::mpsc::UnboundedSender;

use crate::ChannelId;

/// The count of one channel, shared by its reader and the session's loop.
#[derive(Debug, Default)]
pub(crate) struct ReadWindow {
    on_read: AtomicBool,
    /// Every byte that came, counted from the channel's open, so that a
    /// channel can be marked while its first bytes come.
    arrived: AtomicU64,
    taken: AtomicU64,
    /// The loop held an adjust back until fewer bytes than this wait; 0
    /// while none is held.
    wake_at: AtomicU64,
    /// Where the reader says so.
    wake: OnceLock<(UnboundedSender<ChannelId>, ChannelId)>,
}

impl ReadWindow {
    /// `bytes` came on the channel.
    pub(crate) fn arrived(&self, bytes: usize) {
        self.arrived.fetch_add(bytes as u64, SeqCst);
    }

    /// The bytes that wait for the reader; 0 for a channel not marked.
    pub(crate) fn unread(&self) -> u32 {
        if !self.on_read.load(SeqCst) {
            return 0;
        }
        let taken = self.taken.load(SeqCst);
        let unread = self.arrived.load(SeqCst).saturating_sub(taken);
        u32::try_from(unread).unwrap_or(u32::MAX)
    }

    /// Ask the reader to wake the loop once fewer than `below` bytes wait.
    /// True when that is so already, and the loop goes on itself.
    pub(crate) fn hold(&self, below: u32, id: ChannelId, wake: &UnboundedSender<ChannelId>) -> bool {
        self.wake.get_or_init(|| (wake.clone(), id));
        self.wake_at.store(u64::from(below), SeqCst);
        self.unread() < below && self.wake_at.swap(0, SeqCst) != 0
    }
}

/// The reader's side of a channel whose window opens as the reader takes the
/// data ([`Channel::window_on_read`](super::Channel::window_on_read)).
#[derive(Clone, Debug)]
pub struct WindowReader(pub(super) Arc<ReadWindow>);

impl WindowReader {
    pub(crate) fn mark(window: Arc<ReadWindow>) -> Self {
        window.on_read.store(true, SeqCst);
        WindowReader(window)
    }

    /// The reader is done with `bytes` of the channel's data or extended
    /// data. Each byte must be counted once: one that never is keeps its
    /// place in the window.
    pub fn took(&self, bytes: usize) {
        self.0.taken.fetch_add(bytes as u64, SeqCst);
        let below = self.0.wake_at.load(SeqCst);
        if below != 0
            && u64::from(self.0.unread()) < below
            && self.0.wake_at.swap(0, SeqCst) != 0
            && let Some((wake, id)) = self.0.wake.get()
        {
            let _ = wake.send(*id);
        }
    }
}
