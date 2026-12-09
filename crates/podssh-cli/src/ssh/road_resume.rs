//! A resume's race (GitHub #390): a session that one of its own roads
//! carried comes back on its own roads alone. The last fallbacks of Q65 and
//! Q78 (the transit relay, the Piping Server road that nobody asked for,
//! Pinggy, croc and the roads of the pair's secret after it, Serveo, ssh-j,
//! the tunnels of `ssh -R`, localtunnel, bore, a Bare node) are there to
//! reach a node that no road of its own reaches; a live session that the
//! pair's road carried does not move onto them, as its node waits on its
//! own road and a sweep of third parties only holds the next try back. A
//! session that a last fallback carried keeps that road. Each attempt of a
//! resume has its own bound, so that a connect that hangs in a cut does not
//! hold the next attempt after the link is back. A race starts no last
//! fallback once they have had [`SWEEP`] in all, so that a node that no road
//! reaches is said to be so in about that time, not after each third party's
//! own wait. Apart from `roads.rs`, for the length of that file.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use podssh_relay::session::client;
use podssh_relay::session::race::{Start, WonAt};
use podssh_ssh::Log;
use tokio::task::JoinHandle;

use super::{Going, Kind, LegOutcome, Road, Roads};
use crate::ssh::road_link::winner;

/// The bound of one attempt of a resume, far under the 20 s of a first
/// connect: the far end keeps the session, so an attempt that hangs in a
/// cut is dropped, and the next one starts once the link may be back.
pub(super) const RESUME_ATTEMPT: Duration = Duration::from_secs(6);

/// The time in which the last fallbacks of one race may start, from the
/// start of the first: the road that runs at its end keeps its own bound.
pub(super) const SWEEP: Duration = Duration::from_secs(30);

/// The road that carried the session last, and whether `-v` said that the
/// last fallbacks stay off at a resume.
#[derive(Default)]
pub(super) struct Carried {
    kind: Option<Kind>,
    said: bool,
    /// When the first last fallback of this race started.
    sweep: Option<tokio::time::Instant>,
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
}

/// Which places of a race a resume keeps: each road of the session's own,
/// and a last fallback only when it is the road that carried the session.
pub(super) fn kept_at_resume(kinds: &[Kind], carried: Option<Kind>, asked_piping: bool) -> Vec<bool> {
    kinds.iter().map(|kind| !kind.a_last_fallback(asked_piping) || Some(*kind) == carried).collect()
}

impl Roads<'_> {
    /// Whether the user asked for the Piping Server road.
    fn asked_piping(&self) -> bool {
        self.piping.as_ref().is_some_and(|(_, asked)| *asked)
    }

    /// Whether a last fallback carried the session, so that a resume races
    /// the last fallbacks and the end of each road is judged with them.
    pub(super) fn carried_by_a_last_fallback(&self) -> bool {
        let asked = self.asked_piping();
        lock(&self.carried).kind.is_some_and(|kind| kind.a_last_fallback(asked))
    }

    /// The winner of a race, kept as the road that carries the session.
    pub(super) fn winner(
        &self,
        won: WonAt<Road>,
        took: Duration,
        kinds: &[Kind],
        shown: &str,
        log: &Log,
    ) -> client::Rewound<Road> {
        lock(&self.carried).kind = kinds.get(won.at).copied();
        winner(won, took, kinds, shown, log)
    }

    /// The attempts of a first connect: the race of `race`, each last
    /// fallback in the sweep of [`SWEEP`].
    pub(super) fn first(&self) -> (Vec<(Start, Going<'_>)>, Vec<Kind>) {
        let (list, kinds) = self.race(None);
        lock(&self.carried).sweep = None;
        let asked = self.asked_piping();
        let list = list.into_iter().zip(&kinds);
        let list = list.map(|((start, going), kind)| match kind.a_last_fallback(asked) {
            true => (start, swept(&self.carried, going)),
            false => (start, going),
        });
        (list.collect(), kinds)
    }

    /// The attempts of a resume: the race of `race`, with the last
    /// fallbacks out unless one of them carried the session, and each
    /// attempt in [`RESUME_ATTEMPT`].
    pub(super) fn resumed(
        &self,
        previous: Option<JoinHandle<LegOutcome>>,
        shown: &str,
        log: &Log,
    ) -> (Vec<(Start, Going<'_>)>, Vec<Kind>) {
        let (list, kinds) = self.race(previous);
        lock(&self.carried).sweep = None;
        let carried = lock(&self.carried).kind;
        let keep = kept_at_resume(&kinds, carried, self.asked_piping());
        let left_out = keep.iter().any(|kept| !kept);
        let mut said = lock(&self.carried);
        if left_out && !said.said {
            said.said = true;
            log.verbose(&format!(
                "{shown}: the session resumes on its own roads; the last fallbacks stay off for it, as they \
                 only reach a node that no road of its own reaches"
            ));
        }
        drop(said);
        let (mut kept, mut which) = (Vec::new(), Vec::new());
        for (((start, going), kind), keep) in list.into_iter().zip(kinds).zip(keep) {
            if keep {
                kept.push((start, bounded(going)));
                which.push(kind);
            }
        }
        (kept, which)
    }
}

/// `going`, a last fallback, when it starts within [`SWEEP`] of the first
/// last fallback of the race; else a true line, and nothing sent.
fn swept<'r>(carried: &'r Mutex<Carried>, going: Going<'r>) -> Going<'r> {
    Box::pin(async move {
        let now = tokio::time::Instant::now();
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

/// `going` in [`RESUME_ATTEMPT`], with a true line when it ran out.
fn bounded(going: Going<'_>) -> Going<'_> {
    Box::pin(async move {
        match tokio::time::timeout(RESUME_ATTEMPT, going).await {
            Ok(link) => link,
            Err(_) => Err(format!(
                "no answer in {} s, the bound of one attempt of a resume; the next attempt follows",
                RESUME_ATTEMPT.as_secs()
            )),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule for each road: a resume keeps the session's own roads, and a
    /// last fallback only where it carried the session (GitHub #390).
    #[test]
    fn a_resume_keeps_its_own_roads_and_a_last_fallback_only_where_it_carried_the_session() {
        use Kind::*;
        // (road, a last fallback with the Piping Server road not asked for)
        let table = [
            (Iroh, false),
            (Pair, false),
            (Derp, false),
            (OpenTunnel, false),
            (Member, false),
            (Frp, false),
            (Tunnel, false),
            (Gsr, false),
            (Record("the iroh road of its record"), false),
            (Transit, true),
            (Piping, true),
            (Pinggy, true),
            (Croc, true),
            (ZeroTier, true),
            (Tox, true),
            (Ygg, true),
            (HyperDht, true),
            (Syncthing, true),
            (Onion, true),
            (Smee, true),
            (FileHost, true),
            (Serveo, true),
            (SshJ, true),
            (SshHttp(false, "localhost-run"), true),
            (SrvUs, true),
            (LocalTunnel, true),
            (Bore, true),
            (Bare, true),
        ];
        let kinds: Vec<Kind> = table.iter().map(|(kind, _)| *kind).collect();
        for (kind, last) in table {
            assert_eq!(kind.a_last_fallback(false), last, "{}", kind.name());
        }
        // The pair's road carried it: no last fallback at the resume.
        let kept = kept_at_resume(&kinds, Some(Pair), false);
        for ((kind, last), kept) in table.iter().zip(&kept) {
            assert_eq!(*kept, !last, "{} after the pair's road", kind.name());
        }
        // croc's relay carried it: croc stays, and no other last fallback.
        let kept = kept_at_resume(&kinds, Some(Croc), false);
        for ((kind, last), kept) in table.iter().zip(&kept) {
            assert_eq!(*kept, !last || *kind == Croc, "{} after croc's relay", kind.name());
        }
        // The Piping Server road that the user asked for is the session's own.
        assert!(!Piping.a_last_fallback(true));
        assert_eq!(kept_at_resume(&[Pair, Piping], Some(Pair), true), [true, true]);
    }

    /// An attempt that hangs ends at the bound with a line that says so; one
    /// that answers keeps its answer.
    #[tokio::test(start_paused = true)]
    async fn an_attempt_of_a_resume_ends_at_its_bound() {
        let hung: Going<'static> = Box::pin(std::future::pending());
        let why = bounded(hung).await.err().unwrap_or_default();
        assert!(why.contains("no answer in 6 s"), "{why}");
        let failed: Going<'static> = Box::pin(async { Err("refused".to_string()) });
        assert_eq!(bounded(failed).await.err().as_deref(), Some("refused"));
    }

    /// The last fallbacks of a race start within the sweep's 30 s of the
    /// first; one that would start after it sends nothing and says why.
    #[tokio::test(start_paused = true)]
    async fn no_last_fallback_starts_after_the_sweep_s_30_s() {
        let carried = Mutex::new(Carried::default());
        let slow: Going<'_> = Box::pin(async {
            tokio::time::sleep(Duration::from_secs(29)).await;
            Err("the first's own end".to_string())
        });
        assert_eq!(swept(&carried, slow).await.err().as_deref(), Some("the first's own end"));
        let second: Going<'_> = Box::pin(async { Err("the second ran".to_string()) });
        assert_eq!(swept(&carried, second).await.err().as_deref(), Some("the second ran"), "at 29 s");
        tokio::time::sleep(Duration::from_secs(1)).await;
        let late: Going<'_> = Box::pin(async { Err("the late one ran".to_string()) });
        let why = swept(&carried, late).await.err().unwrap_or_default();
        assert!(why.starts_with("not tried: the last fallbacks had their 30 s"), "{why}");
    }
}
