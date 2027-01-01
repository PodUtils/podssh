//! A waiting session costs no flight when the connection is idle. Beside
//! another command, even a byte just received can be unrelated output already
//! on its way before the line went silent. Ask a question of our own then.
//! Concurrent questions travel together, each with its own SSH reply.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Commands(Arc<AtomicUsize>);

/// Count from before asking for a channel until its lease ends. Cancellation
/// at any await releases the place too.
pub(in crate::mux::engine) struct Command(Arc<AtomicUsize>);

impl Commands {
    pub(super) fn enter(&self) -> (Command, bool) {
        let alone = self.0.fetch_add(1, Ordering::SeqCst) == 0;
        (Command(self.0.clone()), alone)
    }
}

impl Drop for Command {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_needs_no_answer_until_the_last_leaves() {
        let line = Commands::default();
        let (first, alone) = line.enter();
        assert!(alone);
        let (second, alone) = line.enter();
        assert!(!alone);
        drop(first);
        assert!(!line.enter().1);
        drop(second);
        assert!(line.enter().1);
    }
}
