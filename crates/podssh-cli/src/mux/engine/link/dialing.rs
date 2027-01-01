//! The one dial of a link: its place, its try and its end.

use std::time::Duration;

use tokio::time::Instant;

use super::actor::Actor;
use super::held::Held;
use super::pace::End;
use super::{BoxFuture, Conn, DialFailed, Dialer, Kind, Settings, Ticket, Took, NO_ANSWER};

/// The code of a login that the SSH server did not take.
pub(super) const LOGIN_REFUSED: &str = "login_refused";
/// After this the start of a dial is over: the program of the way runs, and
/// waits for its network. Measured: an SSH server answers after 2.4 to 2.6 s
/// over such a program.
const STARTED: Duration = Duration::from_secs(1);
/// A dial that runs for so long hangs, as far as the others are concerned: the
/// slowest good ones took about as much.
pub(super) const HANGS: Duration = Duration::from_secs(10);

/// What a dial is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wish {
    /// A connection for new work.
    Serve,
    /// The first way again, while a fallback serves.
    Back,
}

/// The one dial: first the place to dial in, then the try itself. The link's
/// task polls it, so a dial that is dropped has ended before another starts.
pub(super) struct Dial<C> {
    pub wish: Wish,
    pub way: usize,
    pub step: Step<C>,
}

pub(super) enum Step<C> {
    Queued(BoxFuture<'static, Ticket>),
    Runs { since: Instant, try_: BoxFuture<'static, Result<C, DialFailed>> },
}

pub(super) enum Stepped<C> {
    Slot(Ticket),
    Done { since: Instant, result: Result<C, DialFailed> },
}

impl<C> Dial<C> {
    /// When it counts as one that hangs.
    pub(super) fn hangs_at(&self) -> Option<Instant> {
        match self.step {
            Step::Queued(_) => None,
            Step::Runs { since, .. } => Some(since + HANGS),
        }
    }
}

impl<D: Dialer> Actor<D> {
    /// The next step of the dial; never, with none.
    pub(super) async fn dialing(dial: &mut Option<Dial<D::Conn>>) -> Stepped<D::Conn> {
        match dial {
            None => std::future::pending().await,
            Some(Dial { step: Step::Queued(slot), .. }) => Stepped::Slot(slot.await),
            Some(Dial { step: Step::Runs { since, try_ }, .. }) => {
                let result = try_.await;
                Stepped::Done { since: *since, result }
            }
        }
    }

    pub(super) fn stepped(&mut self, stepped: Stepped<D::Conn>) {
        let now = Instant::now();
        let Some(Dial { wish, way, .. }) = self.dial.take() else { return };
        match stepped {
            Stepped::Slot(ticket) => {
                let try_ = self.try_(way, ticket);
                self.dial = Some(Dial { wish, way, step: Step::Runs { since: now, try_ } });
            }
            Stepped::Done { since, result: Ok(conn) } => self.connected(conn, way, now - since),
            Stepped::Done { result: Err(_), .. } if wish == Wish::Back => self.pace.back_failed(now),
            Stepped::Done { result: Err(failed), .. } => {
                self.failed_tries += 1;
                let end = match (failed.kind, failed.code) {
                    (Kind::Refused, LOGIN_REFUSED) => End::Login,
                    (Kind::Refused, _) => End::Refused,
                    _ => End::Failed,
                };
                let silent = failed.code == NO_ANSWER;
                self.unanswered = if silent { self.unanswered + 1 } else { 0 };
                self.pace.dial_failed(end, silent, now);
                if end == End::Login {
                    self.keys = self.dialer.keys();
                }
                self.failure = Some(failed);
            }
        }
    }

    /// The try over `way`, within the limit; its place is given back at its
    /// end.
    fn try_(&self, way: usize, ticket: Ticket) -> BoxFuture<'static, Result<D::Conn, DialFailed>> {
        let (dialer, limit, answer) = (self.dialer.clone(), self.settings.dial_limit, self.answer_limit());
        Box::pin(async move {
            let mut ticket = ticket;
            let dialed = placed(dialer.dial(way, answer), &mut ticket);
            let result = if limit.is_zero() {
                dialed.await
            } else {
                tokio::time::timeout(limit, dialed).await.unwrap_or_else(|_| {
                    Err(DialFailed {
                        code: NO_ANSWER,
                        kind: Kind::Retry,
                        text: format!("no connection within {} s", limit.as_secs()),
                        exit_code: None,
                    })
                })
            };
            ticket.ended(result.is_ok());
            result
        })
    }

    fn connected(&mut self, conn: D::Conn, way: usize, whole: Duration) {
        let now = Instant::now();
        self.generation += 1;
        if self.held.iter().any(|h| !h.stale) {
            self.replaced = Some(now);
        }
        let took = conn.took();
        let took = Took { dial: took.dial.or(Some(whole)), login: took.login };
        self.unanswered = 0;
        let since = (self.settings.wall)();
        self.held.push(Held::new(conn, self.generation, way, took, since, self.events.clone()));
        self.pace.connected(way, now);
        self.failed_tries = 0;
        self.failure = None;
    }

    pub(super) fn start(&mut self, wish: Wish) {
        let way = if wish == Wish::Back { 0 } else { self.pace.way() };
        let (slots, toward, hurry) = (self.slots.clone(), self.dialer.toward(way), self.hurry.clone());
        let slot = Box::pin(async move { slots.take(toward, hurry).await });
        self.dial = Some(Dial { wish, way, step: Step::Queued(slot) });
    }

    /// How long the next dial may have no answer. A way that is only slow, as
    /// a program that makes its machine first, is given more each time.
    fn answer_limit(&self) -> Option<Duration> {
        let Settings { answer_limit: first, answer_given, dial_limit, .. } = self.settings;
        let doubled = if answer_given { first } else { first * (1 << self.unanswered.min(10)) };
        let most = if dial_limit.is_zero() { doubled } else { doubled.min(dial_limit.mul_f64(0.98)) };
        (!first.is_zero()).then_some(most)
    }

    /// Since when the dial runs, where it hangs by now.
    pub(super) fn hangs(&self, now: Instant) -> Option<Instant> {
        let dial = self.dial.as_ref()?;
        let Step::Runs { since, .. } = dial.step else { return None };
        (now >= since + HANGS).then_some(since)
    }
}

/// `dialed`, and its place told when its start is over, and when it hangs.
async fn placed<T>(dialed: impl Future<Output = T>, ticket: &mut Ticket) -> T {
    tokio::pin!(dialed);
    if let Ok(done) = tokio::time::timeout(STARTED, &mut dialed).await {
        return done;
    }
    ticket.started();
    if let Ok(done) = tokio::time::timeout(HANGS - STARTED, &mut dialed).await {
        return done;
    }
    ticket.hangs();
    dialed.await
}
