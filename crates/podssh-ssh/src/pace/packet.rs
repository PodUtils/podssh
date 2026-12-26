//! The largest message that the server may send on a channel, asked when the
//! channel opens and fixed from then on. Small ones cost: on a path with no
//! delay a copy in messages of 4 KiB took several times as long as in 32.
//! Large ones cost on a slow path, where a key's echo waits behind each
//! ([`super::PACKET`]). So the size follows the path.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

/// What OpenSSH's client asks for.
pub const LARGE: u32 = 32 * 1024;

/// From this rate on, bytes a second (20 Mbit/s), a large message takes 13 ms
/// at most.
const FAST: u64 = 2_500_000;

/// What a connection carries, as its caller knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Load {
    /// A terminal, or nobody said: small messages until the path was seen to
    /// be fast.
    #[default]
    Keys,
    /// No terminal: large ones until it was seen to be slow.
    Bulk,
    /// The same, and commands run beside a copy, as on a mux ([`super::even`]).
    Shared,
}

/// The size for the channels that open from now on, shared with russh.
#[derive(Debug, Clone)]
pub struct Size(Arc<AtomicU32>);

impl Size {
    pub fn new(load: Load) -> Size {
        let first = if load == Load::Keys { super::PACKET } else { LARGE };
        Size(Arc::new(AtomicU32::new(first)))
    }

    /// What russh reads at each open.
    pub fn shared(&self) -> Arc<AtomicU32> {
        self.0.clone()
    }

    pub fn now(&self) -> u32 {
        self.0.load(Relaxed)
    }

    /// The path's rate was measured. Between three quarters of [`FAST`] and
    /// it the size stays, so that it does not change to and fro.
    pub(super) fn measured(&self, rate: u64) {
        if rate >= FAST {
            self.0.store(LARGE, Relaxed);
        } else if rate < FAST / 4 * 3 {
            self.0.store(super::PACKET, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_follows_the_path_and_starts_by_what_is_carried() {
        const SMALL: u32 = super::super::PACKET;
        // what is carried, the rates measured, the size then
        let rows: [(Load, &[u64], u32); 8] = [
            (Load::Keys, &[], SMALL),
            (Load::Bulk, &[], LARGE),
            (Load::Shared, &[], LARGE),
            (Load::Keys, &[12_500_000], LARGE),
            (Load::Keys, &[2_000_000], SMALL),
            (Load::Bulk, &[125_000], SMALL),
            (Load::Shared, &[2_600_000, 2_000_000], LARGE),
            (Load::Shared, &[1_000_000, 2_000_000], SMALL),
        ];
        for (load, rates, want) in rows {
            let size = Size::new(load);
            rates.iter().for_each(|rate| size.measured(*rate));
            assert_eq!(size.now(), want, "{load:?} after {rates:?}");
        }
    }
}
