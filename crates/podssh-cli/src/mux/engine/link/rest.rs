//! When a link holds no connection on purpose: the time of its machine is
//! over, or nobody used it for its limit. What runs goes to its end, on a
//! connection that new work does not get any more, and nothing is dialed.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::super::{Conn, Dialer};
use super::Actor;
use crate::mux::engine::gate;

/// The clock of the PC can be set ahead with no sleep: the end of the time is
/// looked for again this soon. A command is asked for it at each send.
const CLOCK: Duration = Duration::from_secs(30);
/// How soon the end of its use is seen; a tenth of the limit within these.
const USE_LEAST: Duration = Duration::from_secs(1);
const USE_MOST: Duration = Duration::from_secs(10);

/// One that uses the link with no connection of its own yet, or beside it: a
/// client that waits, or one that speaks SSH and may ask for a session later.
pub(crate) struct Using(Arc<AtomicUsize>);

impl Using {
    pub(in crate::mux::engine::link) fn one_more(users: &Arc<AtomicUsize>) -> Using {
        users.fetch_add(1, Ordering::SeqCst);
        Using(users.clone())
    }
}

impl Drop for Using {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(super) struct Rest {
    /// The [`Using`] that live.
    users: Arc<AtomicUsize>,
    /// A standing tunnel wants the connection.
    stands: bool,
    /// When somebody used it last, as far as it was seen.
    used: Instant,
    in_use: bool,
    /// It rests until somebody wants it.
    pub idle: bool,
}

impl Rest {
    pub(super) fn new(users: Arc<AtomicUsize>) -> Rest {
        Rest { users, stands: false, used: Instant::now(), in_use: false, idle: false }
    }

    /// Somebody came, and may be gone at the next look.
    pub(super) fn used(&mut self, now: Instant) {
        (self.used, self.in_use) = (now, true);
    }

    /// Somebody wants a connection.
    pub(super) fn wake(&mut self, now: Instant) {
        self.used(now);
        self.idle = false;
    }

    pub(super) fn stands(&mut self, yes: bool, now: Instant) {
        if self.stands != yes {
            self.stands = yes;
            self.used(now);
            self.idle &= !yes;
        }
    }
}

impl<D: Dialer> Actor<D> {
    /// The time of the machine is over, by the clock of the PC.
    pub(super) fn expired(&self) -> bool {
        self.settings.valid_until.is_some() && gate::expired(self.settings.valid_until, (self.settings.wall)())
    }

    /// Whether the link holds nothing on purpose now.
    pub(super) fn rests(&mut self, now: Instant) -> bool {
        if self.expired() {
            // With more time it connects again, as at its start.
            self.rest.wake(now);
            return true;
        }
        let limit = self.settings.idle_limit;
        if limit.is_zero() {
            self.rest.idle = false;
        }
        if limit.is_zero() || self.rest.idle {
            return self.rest.idle;
        }
        let rest = &mut self.rest;
        let uses =
            rest.stands || rest.users.load(Ordering::SeqCst) > 0 || self.held.iter().any(|held| held.conn.awaited());
        // Its use ended at the last look at the soonest: it counts from now.
        if std::mem::replace(&mut rest.in_use, uses) || uses {
            rest.used = now;
        }
        rest.idle = now.duration_since(rest.used) >= limit;
        rest.idle
    }

    /// When [`Actor::rests`] can give another answer with no event; none:
    /// never.
    pub(super) fn rests_at(&self, now: Instant) -> Option<Instant> {
        let (end, limit) = (self.settings.valid_until, self.settings.idle_limit);
        let clock = end.map(|end| {
            let end = std::time::UNIX_EPOCH + Duration::from_secs(u64::try_from(end).unwrap_or(0));
            let left = end.duration_since((self.settings.wall)()).ok().filter(|left| !left.is_zero());
            now + left.map_or(CLOCK, |left| left.clamp(Duration::from_millis(1), CLOCK))
        });
        let use_ = (!limit.is_zero() && !self.rest.idle).then(|| match self.rest.in_use {
            true => now + (limit / 10).clamp(USE_LEAST, USE_MOST),
            false => self.rest.used + limit,
        });
        clock.into_iter().chain(use_).min()
    }
}
