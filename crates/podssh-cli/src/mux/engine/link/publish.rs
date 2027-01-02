//! What the task of a link tells the others: the state, and what new work
//! finds.

use std::time::{Duration, SystemTime};

use tokio::time::Instant;

use super::super::state::{Phase, State};
use super::super::{Conn, Dialer, Kind, Offer, Offered, Refused};
use crate::mux::engine::gate;

use super::{Actor, Ended, Held, Step, ALL};

impl<D: Dialer> Actor<D> {
    /// A wait that ends on purpose needs a reason in the log too. It is
    /// neither a drop nor a failure of the next dial.
    pub(super) fn release(&mut self, held: Held<D::Conn>, why: &str) {
        if held.away.is_some() {
            self.record(held.generation, held.conn.busy(), why.into());
        }
        held.end();
    }

    pub(super) fn record(&mut self, connection: u64, work: usize, why: String) {
        self.ended += 1;
        self.ends.truncate(ALL - 1);
        self.ends.insert(0, Ended { connection, work, why });
    }

    pub(super) fn publish(&mut self, now: Instant) {
        let state = self.state(now);
        let refused = matches!(state.phase, Phase::Refused | Phase::Expired).then(|| Refused {
            code: state.reason_code.unwrap_or("internal"),
            kind: Kind::Refused,
            text: state.waiting_reason.clone().unwrap_or_default(),
        });
        self.state_out.send_if_modified(|old| {
            let changed = *old != state;
            *old = state;
            changed
        });
        let ready = self.serving().map(|h| (h.generation, h.door.clone()));
        let offered = ready.as_ref().map(|(generation, _)| *generation);
        let offer = match (ready, refused) {
            (Some((_, door)), _) => Offer::Ready(door),
            (None, Some(refused)) => Offer::No(refused),
            (None, None) if self.retiring => Offer::No(Refused {
                code: "busy_elsewhere",
                kind: Kind::Retry,
                text: format!("another process takes over the connection to {}", self.settings.name),
            }),
            (None, None) => Offer::Wait,
        };
        let same = |old: &Offered<D::Conn>| match (&old.offer, &offer) {
            _ if (old.changes, old.wants) != (self.changes, self.wants) => false,
            (Offer::Ready(_), Offer::Ready(_)) => self.offered == offered,
            (Offer::Wait, Offer::Wait) => true,
            (Offer::No(a), Offer::No(b)) => a == b,
            _ => false,
        };
        let same = same(&self.offer_out.borrow());
        if !same {
            self.offered = offered;
            self.offer_out.send_replace(Offered { offer, changes: self.changes, wants: self.wants });
        }
    }

    fn state(&mut self, now: Instant) -> State {
        let chosen = self.held.iter().find(|h| Some(h.generation) == self.chosen);
        let queued = self.dial.as_ref().is_some_and(|d| matches!(d.step, Step::Queued(_)));
        let phase = match chosen {
            _ if self.expired() => Phase::Expired,
            None if self.rest.idle => Phase::Idle,
            Some(held) if held.silence.is_some() => Phase::Silent,
            Some(_) => Phase::Up,
            None if self.dial.is_some() => Phase::Connecting,
            None if self.pace.refused(now) => Phase::Refused,
            None => Phase::Down,
        };
        let failure = self.failure.as_ref();
        let (code, reason) = match phase {
            Phase::Up => (None, None),
            Phase::Expired => (Some(gate::EXPIRED), self.settings.valid_until.map(gate::ended)),
            Phase::Silent => {
                let tried = failure.map(|f| format!("; a second connection failed: {}", f.text)).unwrap_or_default();
                let full = match self.full() && self.held.iter().any(|h| h.away.is_some()) {
                    true => format!("; {} connections with work wait for it, and no more is made", self.held.len()),
                    false => String::new(),
                };
                (Some("machine_silent"), Some(format!("the machine does not answer{tried}{full}")))
            }
            _ if queued => {
                let last = failure.map(|f| format!("; last problem: {}", f.text)).unwrap_or_default();
                (Some("dial_queued"), Some(format!("other machines of this home connect now{last}")))
            }
            Phase::Down if self.full() => {
                let text = format!("{} connections with the old settings still have work", self.held.len());
                (Some("sessions_full"), Some(text))
            }
            _ => (failure.map(|f| f.code), failure.map(|f| f.text.clone())),
        };
        let waits = !self.retiring
            && !self.over()
            && self.dial.is_none()
            && !matches!(phase, Phase::Up | Phase::Idle | Phase::Expired);
        let ms = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
        let (took, retry_at) = (chosen.map(|h| h.took).unwrap_or_default(), waits.then(|| self.pace.next()));
        let limit = self.settings.silent_given.then_some(self.settings.silent_limit);
        let state = State {
            phase,
            since: chosen.map(|h| h.since),
            silent_since: chosen.and_then(|h| h.silent_since),
            round_trip_ms: chosen.and_then(|h| h.round_trip).map(ms),
            drops: self.drops,
            failed_tries: self.failed_tries,
            waiting_reason: reason,
            reason_code: code,
            dial_exit_code: failure.and_then(|f| f.exit_code).filter(|_| phase != Phase::Up),
            hangs_since: None,
            retry_at: None,
            way: chosen.map_or(self.dial.as_ref().map_or(self.pace.way(), |d| d.way), |h| h.way),
            dial_ms: took.dial.map(ms),
            login_ms: took.login.map(ms),
            generation: self.chosen.unwrap_or(0),
            connections: self.held.len(),
            generations: self.held.iter().map(|h| h.generation).collect(),
            waits: self.held.iter().filter_map(|h| h.waits(limit)).collect(),
            ends: self.ends.clone(),
            ended: self.ended,
            retiring: self.retiring,
        };
        let hangs = self.hangs(now).filter(|_| phase != Phase::Up);
        State { retry_at: self.at(retry_at, now), hangs_since: hangs.and_then(|at| self.hung_at(at, now)), ..state }
    }

    /// The start of a dial on the wall clock, the same each time.
    fn hung_at(&mut self, began: Instant, now: Instant) -> Option<SystemTime> {
        if self.hung.is_none_or(|(of, _)| of != began) {
            self.hung = (self.settings.wall)().checked_sub(now - began).map(|at| (began, at));
        }
        self.hung.map(|(_, at)| at)
    }

    /// `next` on the wall clock, read once for each time that is planned, so
    /// that a state that stays the same wakes nobody.
    fn at(&mut self, next: Option<Instant>, now: Instant) -> Option<SystemTime> {
        let next = next?;
        match self.retry_at {
            Some((of, at)) if of == next => Some(at),
            _ => {
                let at = (self.settings.wall)() + next.saturating_duration_since(now);
                self.retry_at = Some((next, at));
                Some(at)
            }
        }
    }
}
