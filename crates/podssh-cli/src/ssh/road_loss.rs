//! Where a loss of the session stands (T-1378): which road carries it, when
//! the last fallbacks join, and what their far ends said. Apart from
//! `road_resume.rs`, whose race it guides, for the length of that file.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

use crate::ssh::road_link::Kind;

/// How long after a loss the last fallbacks join: two attempts of
/// 6 s (`RESUME_ATTEMPT`) in a silent cut, the first of which can wait 1 s for
/// the word of the last leg.
pub(super) const LAST_AFTER: Duration = Duration::from_secs(12);

/// The first sweep comes up to this much later at random, so that many
/// clients that lost their links together do not start it in step.
const LAST_SPREAD: Duration = Duration::from_secs(5);

/// From one sweep of the last fallbacks to the next in one loss: this, then
/// twice as long each time, up to [`SWEEP_GAP_MOST`].
const SWEEP_GAP: Duration = Duration::from_secs(60);
const SWEEP_GAP_MOST: Duration = Duration::from_secs(15 * 60);

/// How long after a loss the last fallback that carried the session is tried
/// at each attempt; then it goes with the sweeps too.
const CARRIER_EACH: Duration = Duration::from_secs(600);

/// How long after a first refusal over a last fallback one is still asked in
/// a loss: a wrong process waits an hour for the pair's slot
/// (`crate::node_conflict::SERVICE_WAIT`), and the right node may wait at the
/// relay after it. Then only the session's own roads are tried.
const REFUSED_MOST: Duration = Duration::from_secs(90 * 60);

/// The road that carries the session, and where a loss of it stands.
#[derive(Default)]
pub(crate) struct Carried {
    /// The road that won the last race.
    pub(super) won: Option<Kind>,
    /// The road that carries the session, or carried it until the loss.
    pub(super) on: Option<Kind>,
    /// Whether `-v` said when the last fallbacks join a resume.
    pub(super) said: bool,
    /// When the first last fallback of this race started.
    pub(super) sweep: Option<Instant>,
    /// When the session lost its link, until a new one carries it.
    pub(super) lost: Option<Instant>,
    /// The sweeps since the loss, and when the next one may start.
    pub(super) sweeps: u32,
    pub(super) next: Option<Instant>,
    /// The last fallbacks whose far end did not take the session in this
    /// loss, since when, and the line of the first one, not said yet.
    pub(super) refused: Vec<Kind>,
    pub(super) refused_since: Option<Instant>,
    pub(super) refused_line: Option<String>,
}

impl Carried {
    /// An attempt starts at `now` with no link left: the loss, at the first.
    pub(super) fn lost_at(&mut self, now: Instant) {
        if self.lost.is_none() {
            self.lost = Some(now);
            self.next.get_or_insert(now + LAST_AFTER + LAST_SPREAD.mul_f64(rand::random()));
        }
    }

    /// When last fallbacks join an attempt that starts at `now`, and whether
    /// each of them does, or only the one that carries the session
    /// (`on_a_last`). `None`: none, as beside a link that still stands.
    pub(super) fn joins(&self, now: Instant, on_a_last: bool) -> Option<(Instant, bool)> {
        if self.refused_since.is_some_and(|since| now >= since + REFUSED_MOST) {
            return None;
        }
        let sweep = self.lost.and(self.next);
        let carrier = on_a_last && self.lost.is_none_or(|lost| now < lost + CARRIER_EACH);
        let carrier = carrier && self.refused.is_empty();
        match sweep {
            Some(at) if at <= now || !carrier => Some((at, true)),
            _ => carrier.then_some((now, false)),
        }
    }

    /// A sweep starts at `now`: the next one waits twice as long as this did.
    pub(super) fn swept_at(&mut self, now: Instant) {
        let gap = SWEEP_GAP.saturating_mul(1 << self.sweeps.min(8)).min(SWEEP_GAP_MOST);
        self.next = Some(now + apart(gap, 0.25));
        self.sweeps += 1;
    }

    /// The far end on `kind` did not take the session, for `why`.
    pub(super) fn refused_on(&mut self, kind: Kind, why: &str) {
        if !self.refused.contains(&kind) {
            self.refused.push(kind);
        }
        if self.refused_since.is_none() {
            self.refused_since = Some(Instant::now());
            self.refused_line = Some(format!(
                "what answers on {} does not take the session ({why}): the node started again, or another process \
                 waits there; the session waits for a road of its own",
                kind.name()
            ));
        }
    }

    /// The road that won carries the session, and the loss is over: the line
    /// when the session went onto a last fallback, or back from one.
    pub(super) fn carried_on(&mut self, a_last: impl Fn(Kind) -> bool) -> Option<String> {
        let (before, now) = (self.on, self.won?);
        *self = Carried { won: Some(now), on: Some(now), said: self.said, ..Carried::default() };
        let name = now.name();
        match a_last(now) {
            true if before != Some(now) => Some(format!(
                "the session goes on over {name}, a last fallback, whose server sees sealed bytes only; a later \
                 resume takes it back to a road of its own that answers"
            )),
            false if before.is_some_and(a_last) => Some(format!("the session is back on a road of its own, {name}")),
            _ => None,
        }
    }
}

/// `wait`, longer or shorter by a random part of it, `most` at most, so that
/// many clients that lost their links together do not stay in step.
pub(super) fn apart(wait: Duration, most: f64) -> Duration {
    wait.mul_f64(1.0 - most + 2.0 * most * rand::random::<f64>())
}

pub(super) fn lock(carried: &Mutex<Carried>) -> MutexGuard<'_, Carried> {
    carried.lock().unwrap_or_else(PoisonError::into_inner)
}
