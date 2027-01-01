//! The links of the pair's road and of the Piping Server road, each a place
//! of `super`'s race, the race's words of its fallbacks that nobody asked
//! for, and whether any road can link again. Apart from `roads.rs`, for the
//! length of that file.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use podssh_relay::reverse::{legs, OperatorConfig, Outcome as LegOutcome};
use podssh_relay::session::race::{Start, HEAD_START};
use tokio::task::JoinHandle;

use super::{Going, Kind, Road, Roads, PIPE};
use crate::layered;
use crate::ssh::road_link::Unasked;

/// How long a new leg waits to hear why the last one ended: little, as it
/// comes out of the time of an attempt. A pair that ended for good refuses
/// the new leg too.
const LAST_LEG: Duration = Duration::from_secs(1);

impl Roads<'_> {
    /// Close each road's dialer that keeps a connection between links.
    pub(super) async fn close(&self) {
        if let Some(search) = &self.cold_derp {
            search.close().await;
        }
        if let Some((dialer, _)) = &self.derp {
            dialer.close().await;
        }
        if let Some((dialer, _)) = &self.piping {
            dialer.close().await;
        }
        if let Some(iroh) = &self.iroh {
            iroh.close().await;
        }
        if let Some(record) = &self.record {
            record.close().await;
        }
    }

    /// The Piping Server road's place in the race, when it has a dialer.
    pub(super) fn push_piping<'r>(&'r self, list: &mut Vec<(Start, Going<'r>)>, kinds: &mut Vec<Kind>) {
        if let Some((dialer, asked)) = &self.piping {
            // Unasked, the fallback: only when each road before it failed.
            let start = if *asked { Start::After(HEAD_START) } else { Start::WhenAllFailed };
            list.push((start, Box::pin(piping_link(dialer, *asked, &self.refused))));
            kinds.push(Kind::Piping);
        }
    }

    /// The roads that race as fallbacks which nobody asked for, for `-v`.
    pub(super) fn unasked(&self) -> Unasked {
        let unasked = |asked: Option<&bool>| asked == Some(&false);
        Unasked {
            derp: unasked(self.derp.as_ref().map(|(_, asked)| asked)),
            opentunnel: unasked(self.opentunnel.as_ref().map(|(_, asked)| asked)),
            piping: unasked(self.piping.as_ref().map(|(_, asked)| asked)),
            pinggy: self.pinggy.as_ref().and_then(|pinggy| pinggy.unasked()),
        }
    }

    /// Whether no road can give a link again: the pair's ended for good or
    /// is not there, the iroh road's node refused this client or it is not
    /// there, and there is no DERP road, Piping Server road that the user
    /// asked for, tunnel of the net (T-1113) or shared secret, whose node may
    /// come back. The last fallbacks count only where one of them carried
    /// the session, as a resume waits for them only then (GitHub #390), and
    /// where that one has not refused it: its word stands once no own road is left.
    pub(super) async fn ended_for_good(&self) -> bool {
        let others = self.opentunnel.is_some() || self.record.is_some() || self.member.is_some() || self.frp.is_some();
        let others = others || self.tunnel.is_some() || self.last.gsr();
        let last = self.pinggy.is_some() || self.last.any() || self.croc.is_some() || self.piping_on();
        let last = last || self.transit.is_some();
        let last = last && self.carried_by_a_last_fallback() && !self.refused_on_its_road();
        let piping_asked = self.piping.as_ref().is_some_and(|(_, asked)| *asked);
        if self.derp.is_some() || others || last || piping_asked {
            return false;
        }
        let pair_done = self.pair.is_none() || self.pair_final.load(Ordering::SeqCst);
        let iroh_done = match &self.iroh {
            Some(iroh) => iroh.refused().await,
            None => true,
        };
        pair_done && iroh_done
    }

    /// Whether the Piping Server road may be tried: asked, or cued.
    pub(super) fn piping_on(&self) -> bool {
        self.piping.as_ref().is_some_and(|(_, asked)| *asked || self.refused.load(Ordering::SeqCst))
    }
}

/// Why no new leg can work, when the last one says so within [`LAST_LEG`].
async fn last_leg_stops(previous: Option<JoinHandle<LegOutcome>>) -> Option<String> {
    let outcome = tokio::time::timeout(LAST_LEG, previous?).await.ok()?.ok()?;
    layered::stops(&outcome)
}

/// A new leg of the pair's road, unless the last one ended with a close
/// that a new leg would only get again.
pub(super) async fn pair_link(
    config: &OperatorConfig<'_>,
    roads: &Roads<'_>,
    previous: Option<JoinHandle<LegOutcome>>,
) -> Result<Road, String> {
    if let Some(stop) = last_leg_stops(previous).await {
        roads.pair_final.store(true, Ordering::SeqCst);
        return Err(stop);
    }
    if roads.pair_final.load(Ordering::SeqCst) {
        return Err("the pair's road ended for good".to_string());
    }
    let (link, leg_end) = tokio::io::duplex(PIPE);
    match legs::start(config, leg_end).await {
        Ok(handle) => {
            crate::ssh::transport::carriage::leg(&handle);
            *layered::lock(&roads.legs) = Some(handle);
            Ok(Road::Pair(link))
        }
        Err(e) => {
            // A proxy's refusal of the upgrade is the Piping Server road's
            // cue, and no word of the relay's on the pair.
            if roads.piping.is_some() && podssh_relay::piping::probe::upgrade_refused(&e) {
                roads.refused.store(true, Ordering::SeqCst);
            } else if layered::is_final(&e) {
                roads.pair_final.store(true, Ordering::SeqCst);
            }
            Err(crate::pairs::connect_refusal(&e, roads.label).message)
        }
    }
}

/// A link of the Piping Server road: asked, or once a road found the
/// upgrade refused.
pub(super) async fn piping_link(
    dialer: &podssh_relay::piping::Dialer,
    asked: bool,
    refused: &AtomicBool,
) -> Result<Road, String> {
    if !asked && !refused.load(Ordering::SeqCst) {
        let why = "no road found the WebSocket upgrade refused, and PODSSH_PIPING did not ask";
        // `ping` says a road not tried with no time, by this head (T-1124).
        return Err(format!("{}{why}", super::probe::NOT_TRIED));
    }
    dialer.link().await.map(Road::Piping)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A leg that does not end takes 1 s of an attempt, not most of it; one
    /// that ended with the pair's end is heard.
    #[tokio::test(start_paused = true)]
    async fn the_last_leg_s_end_takes_at_most_1_s_of_an_attempt() {
        let begun = tokio::time::Instant::now();
        assert_eq!(last_leg_stops(Some(tokio::spawn(std::future::pending()))).await, None);
        assert_eq!(begun.elapsed(), LAST_LEG);
        let over = LegOutcome::Ended { code: 1001, reason: "pair expired".to_string() };
        assert!(last_leg_stops(Some(tokio::spawn(async { over }))).await.is_some());
    }
}
