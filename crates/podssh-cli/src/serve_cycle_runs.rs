//! The pair's road of `podssh serve NAME` across the cycles of a reload
//! (T-1076, `serve_cycle`): at a cycle the run of `reverse::run` is dropped,
//! as a lost socket would end it, and runs again on the new pair with the
//! same handler and its keeper. A stop is never a cycle's: it sends each
//! session's `close`, which ends it for good. The node's stop is made once,
//! before the first run, and each run hears it through one flag, so that a
//! stop or a handover that lands while a cycle moves the road is never lost.
//! A new pair that ends at once (refused, stopped, expired) sends the road
//! back to the pair before, once, with one line.

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_relay::pair::Pair;
use podssh_relay::reverse::{self, Exit, Handler, NodeConfig};
use tokio::sync::watch;

use crate::serve_cycle::{cycled, follow, next_pair, pair_road, Ends};

/// How soon after a cycle a run's end sends the road back to the pair
/// before: a new pair that its relay refuses ends within it.
pub(crate) const FALLBACK: Duration = Duration::from_secs(60);

/// Why a run on a new pair ended, in words; no pair's name.
pub(crate) fn exit_words(exit: &Exit) -> String {
    match exit {
        Exit::Stopped => "it was stopped".to_string(),
        Exit::NameInUse => "another node holds its name (409)".to_string(),
        Exit::PairStopped => "it was stopped on its relay".to_string(),
        Exit::PairExpired => "it expired".to_string(),
        Exit::Forbidden(_) => "its relay refused its token (403)".to_string(),
        Exit::Unusable(why) | Exit::NoReverseRoad(why) => why.clone(),
    }
}

/// Whether a run that ended with `exit`, `since` after the cycle that
/// started it (none: no cycle did), goes back to the pair before: an end
/// that nobody asked for, soon after the cycle.
pub(crate) fn falls_back(exit: &Exit, since: Option<Duration>, stopping: bool) -> bool {
    !stopping && !matches!(exit, Exit::Stopped) && since.is_some_and(|since| since < FALLBACK)
}

/// The road takes `next`: the pair before, which it returns, gives way, and
/// the renewal and the rotation follow the new one (`follow`).
pub(crate) fn take(now: &mut Pair, next: Pair) -> Pair {
    follow(&next);
    std::mem::replace(now, next)
}

/// The pair's road: `handler`'s sessions on the pair of `config` until the
/// stop of `until` ends it, as `reverse::run` serves them; at a cycle, the
/// run is dropped and runs again on the new pair.
pub(crate) async fn pair_runs<H, U, F>(config: &mut NodeConfig<'_>, handler: Arc<H>, until: U) -> Exit
where
    H: Handler,
    U: FnOnce() -> F,
    F: Future<Output = ()>,
{
    // A later reload says that the road ended, and cycles nothing on it.
    let _ends = Ends::pair();
    // One stop for every run, made once: its signal is never lost between two.
    let stop = until();
    tokio::pin!(stop);
    let (stopping, heard) = watch::channel(false);
    let mut before: Option<(Pair, Instant)> = None;
    loop {
        let mut cycle = pair_road(&config.pair);
        let mut own = heard.clone();
        let own = async move {
            let _ = own.wait_for(|stop| *stop).await;
        };
        let ended = {
            let mut run = Box::pin(reverse::run(config, handler.clone(), own));
            loop {
                tokio::select! {
                    // The stop first: a stop and a cycle at once is a stop.
                    biased;
                    () = &mut stop, if !*stopping.borrow() => {
                        let _ = stopping.send(true);
                    }
                    exit = &mut run => break Some(exit),
                    () = cycled(&mut cycle), if !*stopping.borrow() => break None,
                }
            }
        };
        match ended {
            // A cycle with no pair to take (a reload that read the same pair
            // again meanwhile) runs on the same pair.
            None => {
                if let Some(next) = next_pair() {
                    before = Some((take(&mut config.pair, next), Instant::now()));
                }
            }
            Some(exit) => {
                let since = before.as_ref().map(|(_, at)| at.elapsed());
                let back = before.take().filter(|_| falls_back(&exit, since, *stopping.borrow()));
                let Some((back, _)) = back else { return exit };
                if let Some(say) = config.say {
                    let no_road = matches!(exit, Exit::NoReverseRoad(_));
                    let words =
                        crate::relay_reverse_host::end_words(no_road, exit_words(&exit), &config.pair.relay.host);
                    say(format!(
                        "the pair's road: the new pair ended at once ({}); the road goes back to the pair before, at \
                         {}",
                        words, back.relay.host
                    ));
                }
                take(&mut config.pair, back);
            }
        }
    }
}
