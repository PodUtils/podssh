//! A client channel whose window opens as the application says that it is done
//! with the data, not as it takes the data out of the channel (podssh's patch,
//! vendor/patches/russh/). russh opens the window as [`super::Channel::wait`]
//! hands the data over: a reader that puts it into a buffer of its own, while
//! what it writes to stands still, would get a window for each byte that it
//! only keeps.

use tokio::sync::mpsc::UnboundedSender;

use super::ReadEvent;
use crate::ChannelId;

/// The reader's side of such a channel
/// ([`Channel::window_on_read`](super::Channel::window_on_read)).
#[derive(Clone, Debug)]
pub struct WindowReader {
    pub(super) id: ChannelId,
    pub(super) reads: UnboundedSender<ReadEvent>,
}

impl WindowReader {
    /// The reader is done with `bytes` of the channel's data or extended
    /// data. Each byte must be counted once: one that never is keeps its
    /// place in the window.
    pub fn took(&self, bytes: usize) {
        if bytes > 0 {
            let bytes = u32::try_from(bytes).unwrap_or(u32::MAX);
            let _ = self.reads.send((self.id, Some(bytes)));
        }
    }
}
