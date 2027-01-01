//! More than one connection for a large file (`--connections K`, T-1309): one
//! TCP connection carries at most its window in each round trip, so a long way
//! with a wide line stays empty, and each loss halves the window. The further
//! connections log in while the first one copies already, and the copy goes on
//! without one that does not come or that dies.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use podssh_ssh::Log;

use crate::ssh::resolve::Resolved;

/// The most connections of one copy: a stock sshd begins to refuse at 10
/// logins at once (`MaxStartups`).
pub const MOST: usize = 8;

static CONNECTIONS: AtomicUsize = AtomicUsize::new(1);

/// The run's connections for each large file, from `--connections`.
pub(super) fn set(count: usize) {
    CONNECTIONS.store(count, Ordering::Relaxed);
}

/// The value of `--connections`; one with no flag.
pub(super) fn parse(text: Option<&str>) -> Result<usize, String> {
    let Some(text) = text else { return Ok(1) };
    match text.trim().parse::<usize>() {
        Ok(n) if (1..=MOST).contains(&n) => Ok(n),
        _ => Err(format!("--connections {text}: give 1 to {MOST} connections")),
    }
}

/// How the further connections of a link are made.
#[derive(Debug)]
pub struct More {
    pub(super) resolved: Resolved,
    pub(super) log: Arc<Log>,
    auto: bool,
    count: usize,
}

/// For a link of `resolved`; none when the run has one connection.
pub(super) fn of(resolved: &Resolved, log: &Arc<Log>, setup: std::time::Duration) -> Option<Arc<More>> {
    let requested = CONNECTIONS.load(Ordering::Relaxed);
    let auto = requested == 0;
    let count = match requested {
        // Opening the channel, subsystem, version and limits takes about
        // four round trips. Short paths did not reliably gain from more TCP.
        0 if setup.as_millis() >= 400
            && matches!(resolved.transport, crate::ssh::resolve::Transport::Direct)
            && resolved.warm.is_none() =>
        {
            3
        }
        _ => requested.saturating_sub(1),
    };
    (count > 0).then(|| Arc::new(More { resolved: resolved.clone(), log: log.clone(), auto, count }))
}

// A quarter GiB leaves two full rounds of four chunks per connection.
// Below that, extra logins can outlast the transfer.
fn additional(count: usize, auto: bool, size: u64) -> usize {
    if auto && size < 256 << 20 {
        0
    } else {
        count
    }
}

impl More {
    pub(super) fn additional(&self, size: u64) -> usize {
        additional(self.count, self.auto, size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_long_copy_pays_for_automatic_logins() {
        assert_eq!(additional(3, true, (256 << 20) - 1), 0);
        assert_eq!(additional(3, true, 256 << 20), 3);
        assert_eq!(additional(1, false, 9 << 20), 1);
    }

    #[test]
    fn the_connections_are_one_to_eight() {
        assert_eq!((parse(None), parse(Some("8"))), (Ok(1), Ok(8)));
        for bad in ["0", "9", "x"] {
            assert_eq!(parse(Some(bad)), Err(format!("--connections {bad}: give 1 to 8 connections")));
        }
    }
}
