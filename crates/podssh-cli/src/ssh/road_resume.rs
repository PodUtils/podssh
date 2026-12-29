//! A resume's race (GitHub #390, T-1378): a session that one of its own
//! roads carried comes back on its own roads first. The last fallbacks of
//! Q65 and Q78 (the transit relay, the Piping Server road that nobody asked
//! for, croc and the roads of the pair's secret after it) join once no road
//! of its own answered for [`LAST_AFTER`] since the loss, so that a blink
//! moves no session onto a third party. The tunnels under a name of the
//! node's (Pinggy, Serveo, ssh-j, `ssh -R`, localtunnel, bore, a Bare node)
//! stay off: another process of the node may serve them, which does not know
//! the session, and its word would end it. The session's own roads go on
//! being tried beside them, as a sweep of third parties must not hold the
//! next try back, and start [`OWN_AHEAD`] before them, so that a road that
//! is back wins. A node that is off for hours is not dialed through them at
//! each attempt: the sweeps lie further and further apart ([`SWEEP_GAP`]).
//! A session that a last fallback carried keeps that road, behind its own
//! roads, which take the session back at the next resume. A far end on a
//! last fallback that does not take the session does not end it
//! (`road_judged.rs`): that road rests with the sweeps then. Each attempt of a
//! road has its own bound, so that a connect that hangs in a cut does not
//! hold the next attempt after the link is back. A race starts no last
//! fallback once they have had [`SWEEP`] in all, so that a node that no road
//! reaches is said to be so in about that time, not after each third party's
//! own wait. Apart from `roads.rs`, for the length of that file.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use podssh_relay::session::client;
use podssh_relay::session::race::{in_turn, Start, WonAt, HEAD_START};
use podssh_relay::session::resume::Next;
use podssh_ssh::Log;
use tokio::time::Instant;

use super::{Going, Kind, Road, Roads};
use crate::layered;
use crate::ssh::road_link::{lost_words, winner};

/// The bound of an own road's attempt in the first [`LAST_AFTER`] of a loss,
/// far under the 20 s of a first connect: the far end keeps the session, so
/// an attempt that hangs in a cut is dropped, and the next one starts once
/// the link may be back.
pub(super) const RESUME_ATTEMPT: Duration = Duration::from_secs(6);

/// The time in which the last fallbacks of one race may start, from the
/// start of the first: the road that runs at its end keeps its own bound.
pub(super) const SWEEP: Duration = Duration::from_secs(30);

/// How long after a loss the last fallbacks join: two attempts of
/// [`RESUME_ATTEMPT`] in a silent cut, the first of which can wait 1 s for
/// the word of the last leg.
pub(super) const LAST_AFTER: Duration = Duration::from_secs(12);

/// The bound of one last fallback at a resume: a login over the transit
/// relay took 5.5 to 7.9 s, more than [`RESUME_ATTEMPT`] at its slowest. It
/// is that of an own road too once a loss lasts: with 1.5 s of round trip, a
/// proxy, TLS and the upgrade take 6 s, and a road that never gets more time
/// would leave the session at a third party for good.
const LAST_ATTEMPT: Duration = Duration::from_secs(15);

/// The head start of the session's own roads before the last fallbacks: more
/// than each of them needs once its path is back.
const OWN_AHEAD: Duration = Duration::from_secs(2);

/// The first pause between two tries of the own roads beside the last
/// fallbacks; each next one is twice as long. A relay counts the requests of
/// an address, and many clients of one address lose their links together.
const OWN_PAUSE: Duration = Duration::from_secs(5);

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

/// A race's attempts, each with its start, and which road each is.
type Race<'r> = (Vec<(Start, Going<'r>)>, Vec<Kind>);

/// The winner of a [`Race`], how long it took, and the race's roads.
type Winner = (WonAt<Road>, Duration, Vec<Kind>);

/// The road that carries the session, and where a loss of it stands.
#[derive(Default)]
pub(super) struct Carried {
    /// The road that won the last race.
    won: Option<Kind>,
    /// The road that carries the session, or carried it until the loss.
    on: Option<Kind>,
    /// Whether `-v` said when the last fallbacks join a resume.
    said: bool,
    /// When the first last fallback of this race started.
    sweep: Option<Instant>,
    /// When the session lost its link, until a new one carries it.
    lost: Option<Instant>,
    /// The sweeps since the loss, and when the next one may start.
    sweeps: u32,
    next: Option<Instant>,
    /// The last fallbacks whose far end did not take the session in this
    /// loss, since when, and the line of the first one, not said yet.
    refused: Vec<Kind>,
    refused_since: Option<Instant>,
    refused_line: Option<String>,
}

impl Carried {
    /// When last fallbacks join an attempt that starts at `now`, and whether
    /// each of them does, or only the one that carries the session
    /// (`on_a_last`). `None`: none, as beside a link that still stands.
    fn joins(&self, now: Instant, on_a_last: bool) -> Option<(Instant, bool)> {
        if self.refused_since.is_some_and(|since| now >= since + REFUSED_MOST) {
            return None;
        }
        let sweep = self.lost.map(|lost| self.next.unwrap_or(lost + LAST_AFTER));
        let carrier = on_a_last && self.lost.is_none_or(|lost| now < lost + CARRIER_EACH);
        let carrier = carrier && self.refused.is_empty();
        match sweep {
            Some(at) if at <= now || !carrier => Some((at, true)),
            _ => carrier.then_some((now, false)),
        }
    }

    /// A sweep starts at `now`: the next one waits twice as long as this did.
    fn swept_at(&mut self, now: Instant) {
        let gap = SWEEP_GAP.saturating_mul(1 << self.sweeps.min(8)).min(SWEEP_GAP_MOST);
        self.next = Some(now + apart(gap, 0.25));
        self.sweeps += 1;
    }

    /// The far end on `kind` did not take the session, for `why`.
    fn refused_on(&mut self, kind: Kind, why: &str) {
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
    fn carried_on(&mut self, a_last: impl Fn(Kind) -> bool) -> Option<String> {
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
fn apart(wait: Duration, most: f64) -> Duration {
    wait.mul_f64(1.0 - most + 2.0 * most * rand::random::<f64>())
}

fn lock(carried: &Mutex<Carried>) -> MutexGuard<'_, Carried> {
    carried.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Kind {
    /// Whether this road is a last fallback of Q65 or Q78, a third party's
    /// that reaches a node no road of its own reaches; `asked` is whether
    /// the user asked for the Piping Server road.
    pub(super) fn a_last_fallback(self, asked_piping: bool) -> bool {
        use Kind::*;
        match self {
            Piping => !asked_piping,
            Transit | Pinggy | Serveo | SshJ | SshHttp(..) | SrvUs | LocalTunnel | Bore | Bare => true,
            kind => kind.of_the_pair_last(),
        }
    }

    /// Whether the node serves this last fallback beside its pair's road, by
    /// the pair's secret and with the same keeper, so that it knows the
    /// session of each other road.
    fn knows_the_session(self) -> bool {
        matches!(self, Kind::Transit | Kind::Piping) || self.of_the_pair_last()
    }
}

impl Roads<'_> {
    /// Whether `kind` is a last fallback in this run.
    fn a_last(&self, kind: Kind) -> bool {
        kind.a_last_fallback(self.piping.as_ref().is_some_and(|(_, asked)| *asked))
    }

    /// Whether a last fallback carried the session, so that the end of each
    /// road is judged with them.
    pub(super) fn carried_by_a_last_fallback(&self) -> bool {
        let on = lock(&self.carried).on;
        on.is_some_and(|kind| self.a_last(kind))
    }

    /// Whether a last fallback's far end did not take the session in this loss.
    pub(super) fn refused_on_a_last(&self) -> bool {
        !lock(&self.carried).refused.is_empty()
    }

    /// The winner of a race; that of a first connect carries the session.
    pub(super) fn winner(
        &self,
        won: WonAt<Road>,
        took: Duration,
        kinds: &[Kind],
        shown: &str,
        log: &Log,
    ) -> client::Rewound<Road> {
        let mut carried = lock(&self.carried);
        carried.won = kinds.get(won.at).copied();
        carried.on = carried.on.or(carried.won);
        drop(carried);
        winner(won, took, kinds, shown, log)
    }

    /// The attempts of a first connect: the race of `race`, each last
    /// fallback in the sweep of [`SWEEP`].
    pub(super) fn first(&self) -> (Vec<(Start, Going<'_>)>, Vec<Kind>) {
        let (list, kinds) = self.race(None);
        lock(&self.carried).sweep = None;
        let list = list.into_iter().zip(&kinds);
        let list = list.map(|((start, going), kind)| match self.a_last(*kind) {
            true => (start, swept(&self.carried, going)),
            false => (start, going),
        });
        (list.collect(), kinds)
    }

    /// The session's own roads. `late` in a loss, or beside a last fallback,
    /// each has more time, and they start one after another with no wait for
    /// a failure, as a kept ticket comes before a third party.
    fn own(&self, moving: bool, late: bool) -> Race<'_> {
        // The last leg's end tells whether a new one may work. One that has
        // not ended yet must not use up the head start.
        let previous = if moving { None } else { layered::lock(&self.legs).take() };
        let previous = previous.filter(|leg| !late || leg.is_finished());
        let (list, kinds) = self.race(previous);
        let own = list.into_iter().zip(kinds).filter(|(_, kind)| !self.a_last(*kind));
        own.map(|((start, going), kind)| {
            let start = if late { Start::After(HEAD_START) } else { start };
            ((start, bounded(going, own_bound(late))), kind)
        })
        .unzip()
    }

    /// The last fallbacks of a resume, in the order of [`turns`]; the one that
    /// carried the session (`on`) alone unless `each`, else each that knows it.
    /// A session that is `closing` takes a refusal as it is: the far end most
    /// often had the `CLOSE` and forgot the session, a clean end.
    fn last_ones(&self, on: Option<Kind>, each: bool, closing: bool) -> Race<'_> {
        let (list, kinds) = self.race(None);
        // The Piping Server road without its cue sends nothing: no fallback.
        let there = |kind: Kind| self.a_last(kind) && (kind != Kind::Piping || self.piping_on());
        let last = list.into_iter().zip(kinds);
        let joins = |kind: Kind| Some(kind) == on || (each && kind.knows_the_session());
        let last = last.filter(|(_, kind)| there(*kind) && joins(*kind)).collect();
        let (sweeps, refused) = {
            let carried = lock(&self.carried);
            (carried.sweeps, carried.refused.clone())
        };
        turns(last, on, sweeps, &refused)
            .into_iter()
            .map(|((start, going), kind)| {
                let going = bounded(going, LAST_ATTEMPT);
                let going = if closing { going } else { judged(&self.carried, kind, going) };
                ((start, swept(&self.carried, going)), kind)
            })
            .unzip()
    }

    /// A new link for the session: after a loss, or beside the link that
    /// still carries it (`moving`), where only its own roads and the road
    /// that carries it are tried. `closing`: the session's `CLOSE` is due.
    pub(super) async fn resume(
        &self,
        moving: bool,
        closing: bool,
        shown: &str,
        log: &Log,
    ) -> Next<client::Rewound<Road>> {
        let (own, last) = (|late| self.own(moving, late), |on, each| self.last_ones(on, each, closing));
        let say = |line: &str| log.verbose(&format!("{shown}: {line}"));
        let on_a_last = self.carried_by_a_last_fallback();
        match Box::pin(resumed(&self.carried, moving, on_a_last, own, last, say)).await {
            Ok((won, took, kinds)) => Next::Link(self.winner(won, took, &kinds, shown, log)),
            Err(lost) if self.ended_for_good().await => Next::Stop(lost),
            Err(lost) => Next::Retry(lost),
        }
    }

    /// The line of a last fallback whose far end did not take the session, once.
    pub(super) fn refused_line(&self) -> Option<String> {
        lock(&self.carried).refused_line.take()
    }

    /// The new link carries the session: a line when that changed its kind.
    pub(super) fn carried_on(&self) -> Option<String> {
        lock(&self.carried).carried_on(|kind| self.a_last(kind))
    }
}

/// The last fallbacks of a sweep in their order, after `sweeps` sweeps. Two
/// that stay silent use up a sweep, so the transit relay has a place in each
/// and the others take turns behind it; the first sweep starts with the road
/// that carried the session (`on`). A road of `refused` answers at once and
/// ends the sweep, so it has no place ahead.
fn turns<T>(last: Vec<(T, Kind)>, on: Option<Kind>, sweeps: u32, refused: &[Kind]) -> Vec<(T, Kind)> {
    let ahead = |kind: Kind| kind == Kind::Transit || (sweeps == 0 && Some(kind) == on);
    let ahead = |kind: Kind| ahead(kind) && !refused.contains(&kind);
    let (mut first, mut rest): (Vec<_>, Vec<_>) = last.into_iter().partition(|(_, kind)| ahead(*kind));
    first.sort_by_key(|(_, kind)| Some(*kind) != on);
    if !rest.is_empty() {
        let by = sweeps as usize % rest.len();
        rest.rotate_left(by);
    }
    first.extend(rest);
    first
}

/// The bound of an own road's attempt, `late` in a loss or not.
fn own_bound(late: bool) -> Duration {
    if late {
        LAST_ATTEMPT
    } else {
        RESUME_ATTEMPT
    }
}

/// The first road of `race` that answers; else each road's reason.
async fn raced((list, kinds): Race<'_>) -> Result<Winner, String> {
    match in_turn(list).await {
        Ok((won, took)) => Ok((won, took, kinds)),
        Err(lost) => Err(lost_words(&kinds, &lost)),
    }
}

/// One attempt of a resume on the roads that `own` and `last` give, with the
/// last fallbacks as [`Carried::joins`] lets them in.
async fn resumed<'r>(
    carried: &Mutex<Carried>,
    moving: bool,
    on_a_last: bool,
    own: impl Fn(bool) -> Race<'r>,
    last: impl FnOnce(Option<Kind>, bool) -> Race<'r>,
    say: impl Fn(&str),
) -> Result<Winner, String> {
    let now = Instant::now();
    let (on, joins, said, late) = {
        let mut carried = lock(carried);
        if !moving {
            carried.lost.get_or_insert(now);
        }
        carried.sweep = None;
        let late = carried.lost.is_some_and(|lost| now >= lost + LAST_AFTER);
        (carried.on, carried.joins(now, on_a_last), carried.said, late)
    };
    let Some((at, each)) = joins else { return raced(own(late)).await };
    let (list, kinds) = last(on, each);
    if kinds.is_empty() {
        return raced(own(late)).await;
    }
    if each && !said {
        lock(carried).said = true;
        say(&format!(
            "the session resumes on its own roads; the last fallbacks are tried beside them once none answered \
             for {} s",
            LAST_AFTER.as_secs()
        ));
    }
    let last = async {
        if each {
            lock(carried).swept_at(Instant::now());
            say("no road of the session's own answers: the last fallbacks are tried too");
        }
        raced((list, kinds)).await
    };
    // The road that carried the session waits for a whole try of the own ones,
    // so that one that is back takes the session, also a slow one.
    attempt(own, late, at, if each { OWN_AHEAD } else { RESUME_ATTEMPT }, last).await
}

/// The race of `own(late)` alone until `at`; from then on a fresh race of
/// `own(true)`, again and again, and `last` beside it `ahead` later,
/// or as soon as `own` failed. It ends with the first road that answers, or
/// when `last` ends.
async fn attempt<'r>(
    own: impl Fn(bool) -> Race<'r>,
    late: bool,
    at: Instant,
    ahead: Duration,
    last: impl Future<Output = Result<Winner, String>>,
) -> Result<Winner, String> {
    if at > Instant::now() {
        // A road that is silent is cut off here: a try that hangs since
        // before the link came back would lose to a last fallback.
        if let Ok(done) = tokio::time::timeout_at(at, raced(own(late))).await {
            return done;
        }
    }
    let (failed, why) = (tokio::sync::Notify::new(), Mutex::new(String::new()));
    let own = async {
        let mut pause = OWN_PAUSE;
        loop {
            match raced(own(true)).await {
                Ok(won) => return won,
                Err(lost) => *why.lock().unwrap_or_else(PoisonError::into_inner) = lost,
            }
            failed.notify_one();
            tokio::time::sleep(apart(pause, 0.5)).await;
            pause *= 2;
        }
    };
    let last = async {
        let _ = tokio::time::timeout(ahead, failed.notified()).await;
        last.await
    };
    let lost = tokio::select! {
        biased;
        won = own => return Ok(won),
        done = last => match done {
            Ok(won) => return Ok(won),
            Err(lost) => lost,
        },
    };
    let own = why.into_inner().unwrap_or_else(PoisonError::into_inner);
    Err(if own.is_empty() { lost } else { format!("{own}; {lost}") })
}

/// `going`, a last fallback, when it starts within [`SWEEP`] of the first
/// last fallback of the race; else a true line, and nothing sent.
fn swept<'r>(carried: &'r Mutex<Carried>, going: Going<'r>) -> Going<'r> {
    Box::pin(async move {
        let now = Instant::now();
        let first = *lock(carried).sweep.get_or_insert(now);
        if now.duration_since(first) >= SWEEP {
            return Err(format!(
                "not tried: the last fallbacks had their {} s, and none reached the node",
                SWEEP.as_secs()
            ));
        }
        going.await
    })
}

/// The link of `going`, a last fallback of `kind`, whose far end cannot end
/// the session: `carried` keeps its refusal.
fn judged<'r>(carried: &Arc<Mutex<Carried>>, kind: Kind, going: Going<'r>) -> Going<'r> {
    let carried = carried.clone();
    Box::pin(async move {
        let road = going.await?;
        Ok(road.judged(Box::new(move |why| lock(&carried).refused_on(kind, why))))
    })
}

/// `going` within `bound`, with a true line when it ran out.
fn bounded(going: Going<'_>, bound: Duration) -> Going<'_> {
    Box::pin(async move {
        match tokio::time::timeout(bound, going).await {
            Ok(link) => link,
            Err(_) => Err(format!(
                "no answer in {} s, the bound of one attempt of a resume; the next attempt follows",
                bound.as_secs()
            )),
        }
    })
}

#[cfg(test)]
#[path = "road_resume_tests.rs"]
mod tests;
