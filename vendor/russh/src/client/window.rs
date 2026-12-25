//! What the client does with a channel's receive window (podssh's patch,
//! vendor/patches/russh/): the handler gives each channel's target, asked
//! each time that the window may be adjusted, with the room left under which it
//! is, and hears each adjust with its bytes. russh used the configured window alone.
//!
//! The window of a channel that is read opens as its reader takes the data,
//! and what waits unread counts against the target, as in russh itself; that
//! of a channel whose reader is gone opens as the data arrives.

use super::{Handler, Session};
use crate::ChannelId;
use crate::session::DataReceived;

/// The target of `channel`'s window, as the handler gives it now; 0 keeps the
/// configured one.
fn target<H: Handler>(handler: &mut H, channel: ChannelId, configured: u32) -> u32 {
    match handler.window_target(channel, configured) {
        0 => configured,
        target => target,
    }
}

impl Session {
    /// `data` came on `channel`: count it against the window. False when the
    /// server had no window for it, so that it must not be passed on.
    pub(super) fn window_took<H: Handler>(
        &mut self,
        handler: &mut H,
        channel: ChannelId,
        data: &[u8],
    ) -> Result<bool, crate::Error> {
        let configured = self.common.config.window_size;
        let read = self
            .channels
            .get(&channel)
            .is_some_and(|chan| !chan.is_closed());
        let Some(ref mut enc) = self.common.encrypted else {
            return Ok(true);
        };
        if read {
            // Adjusted once it is read: see `window_read`.
            return Ok(!matches!(
                enc.data_received(channel, data, configured, 0, true)?,
                DataReceived::Dropped
            ));
        }
        let before = enc.sender_window_size(channel);
        let left = before.checked_sub(data.len()).unwrap_or(before);
        let target = target(handler, channel, configured);
        let low = handler.window_low(channel, target);
        if let DataReceived::WindowAdjusted =
            enc.data_received(channel, data, target, low, false)?
        {
            let granted = enc.sender_window_size(channel).saturating_sub(left);
            self.window_opened(handler, channel, granted as u32);
        }
        Ok(true)
    }

    /// `bytes` of `channel`'s data were read, or its reader is gone (None):
    /// open the window up to the target, less what still waits unread.
    pub(super) fn window_read<H: Handler>(
        &mut self,
        handler: &mut H,
        channel: ChannelId,
        bytes: Option<u32>,
    ) -> Result<(), crate::Error> {
        let configured = self.common.config.window_size;
        let Some(ref mut enc) = self.common.encrypted else {
            return Ok(());
        };
        if !enc.has_channel(channel) {
            return Ok(());
        }
        let before = enc.sender_window_size(channel);
        let target = target(handler, channel, configured);
        let low = handler.window_low(channel, target);
        if enc.data_read(channel, bytes, target, low)? {
            let granted = enc.sender_window_size(channel).saturating_sub(before);
            self.window_opened(handler, channel, granted as u32);
        }
        Ok(())
    }

    /// An adjust of `granted` bytes went out.
    fn window_opened<H: Handler>(&mut self, handler: &mut H, channel: ChannelId, granted: u32) {
        handler.window_granted(channel, granted);
        let next = handler.adjust_window(channel, self.target_window_size);
        if next > 0 {
            self.target_window_size = next
        }
    }
}
