//! The start of a node's roads (T-1377). A node is a rescue door: its roads
//! start together, the first one online readies it, and each other one is
//! tried again by itself. The node ends at its start only when the first
//! attempt of every road failed. Once a road stood, no road ends the node:
//! a road that is away for a day costs its own tries and no line.
//!
//! The lines: `ready:` once, with each road; `online ...` as the road itself
//! says it; one line at a road's loss, and one at the first failure of a road
//! that does not stand yet. The tries after it say nothing: `podssh status`
//! has the last reason.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use podssh_relay::reverse::{Exit, Handler, NodeConfig};
use tokio::sync::watch;

use crate::exitmap::Fault;
use crate::node_health::{self, State, PAIR, TUNNEL};
use crate::node_record::Say;
use crate::relay_settings::Refusal;

/// A bad CA file is a setting. Retrying the server sweep cannot repair it.
pub fn check_trust(trust: &podssh_ws::Trust) -> Result<(), Refusal> {
    podssh_ws::tls::roots_for(trust).map(drop).map_err(|e| Refusal::config(podssh_ws::text::said(&e)))
}

#[derive(Default)]
struct Road {
    up: bool,
    /// Why it does not stand, as its last try said.
    why: Option<String>,
    /// This outage was said: its next tries are silent.
    told: bool,
    /// The code of its last failed attempt, once its first one failed.
    failed: Option<i32>,
    /// It ended for good, and nothing tries it again.
    ended: bool,
}

struct Roads {
    each: BTreeMap<&'static str, Road>,
    /// One road stood: from here on no road ends the node.
    ready: bool,
}

#[derive(Clone)]
pub(crate) struct Start {
    roads: Arc<Mutex<Roads>>,
    end: watch::Sender<Option<(i32, String)>>,
    say: Say,
}

impl Start {
    /// The roads of `asked` that this node has.
    pub fn new(say: Say, asked: &[(&'static str, bool)]) -> Self {
        let mut each = BTreeMap::new();
        for &(name, _) in asked.iter().filter(|(_, has)| *has) {
            node_health::tell(name, State::Connecting, None);
            each.insert(name, Road::default());
        }
        let roads = Arc::new(Mutex::new(Roads { each, ready: false }));
        Self { roads, end: watch::channel(None).0, say }
    }

    fn roads(&self) -> MutexGuard<'_, Roads> {
        // A thread that panicked with the lock leaves the facts as they were.
        self.roads.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The road `name` stands now, or does not, as `line` says. Its own line
    /// `online ...` stays whole: a detached start and the scripts of users
    /// wait for it.
    pub fn change(&self, name: &'static str, up: bool, line: &str) {
        match up {
            true => self.stands(name, line),
            false => self.away(name, line),
        }
    }

    fn stands(&self, name: &'static str, line: &str) {
        let mut roads = self.roads();
        let Some(road) = roads.each.get_mut(name) else { return };
        if road.ended || road.up {
            return;
        }
        *road = Road { up: true, failed: road.failed, ..Road::default() };
        if !roads.ready {
            roads.ready = true;
            // A retry can succeed in the same join! poll as the last
            // failure. No refusal is final until the caller observes it.
            self.end.send_replace(None);
            (self.say)(format!("ready: {}", snapshot(&mut roads.each)));
        }
        (self.say)(line.to_string());
        // A tunnel prints its URL in the registration callback just
        // after this line. Detaching here would hide it from the parent.
        if name != TUNNEL {
            crate::detach::ready("node");
        }
    }

    fn away(&self, name: &'static str, line: &str) {
        let mut roads = self.roads();
        let Some(road) = roads.each.get_mut(name).filter(|road| !road.ended) else { return };
        road.why = Some(line.to_string());
        let stood = std::mem::take(&mut road.up);
        if std::mem::replace(&mut road.told, true) && !stood {
            return;
        }
        (self.say)(match stood {
            true => format!("{name} lost: {line}"),
            false => format!("{name} does not stand yet: {line}"),
        });
    }

    /// The sink of the pair's road's lines. A second `online` with no loss
    /// between is a reload's cycle onto another pair, and is said.
    pub fn pair_lines(&self, label: &str, node: bool) -> Say {
        let start = self.clone();
        let lines: Say = Arc::new(move |line: String| {
            let online = line.starts_with("online");
            if online && start.roads().each.get(PAIR).is_some_and(|road| road.up) {
                return (start.say)(line);
            }
            start.change(PAIR, online, &line);
        });
        match node {
            // The age of the relay's hold comes once a minute, by its own rule (T-1154).
            true => node_health::pair_say_to(label, lines, self.say.clone()),
            false => lines,
        }
    }

    /// A reload can replace the pair within a run. Keep its handler and
    /// keeper across a relay's conflict window as well.
    pub async fn pair<H: Handler>(
        &self,
        label: &str,
        config: &mut NodeConfig<'_>,
        handler: Arc<H>,
        stopped: watch::Receiver<bool>,
    ) -> Exit {
        let until = || {
            let mut rx = stopped.clone();
            async move {
                let _ = rx.wait_for(|stop| *stop).await;
            }
        };
        let mut pause = Pause::default();
        loop {
            let exit = Box::pin(crate::serve_cycle::pair_runs(config, handler.clone(), until)).await;
            if !self.pair_waits(label, &exit) {
                return exit;
            }
            tokio::select! {
                () = pause.wait() => {}
                () = until() => return Exit::Stopped,
            }
        }
    }

    /// Whether the pair's road is tried again after `exit`. A `409` passes:
    /// another node's socket goes, or the relay lets go of this node's lost
    /// one. Each other end is final (a pair that was stopped, expired or
    /// refused, or a setting), and a new socket would hear the same.
    pub fn pair_waits(&self, label: &str, exit: &Exit) -> bool {
        if !matches!(exit, Exit::NameInUse) {
            return false;
        }
        if let Some((fault, why)) = crate::node::ended(label, Exit::NameInUse) {
            self.failed(PAIR, fault.code(), &why);
        }
        true
    }

    /// The pair's road ended for good: said once, and no more dials of it.
    pub fn pair_ended(&self, label: &str, exit: Exit) {
        let Some((fault, why)) = crate::node::ended(label, exit) else { return };
        node_health::tell(PAIR, State::Ended, Some(&why));
        let mut roads = self.roads();
        if let Some(road) = roads.each.get_mut(PAIR) {
            *road = Road { why: Some(why.clone()), told: true, failed: Some(fault.code()), ended: true, up: false };
        }
        if !self.settle(&roads) {
            (self.say)(format!("the pair's road ended: {why}; the other roads go on"));
        }
    }

    /// Dial `road` until it stands. From then on the road's own loop makes
    /// its connections again.
    pub async fn acquire<T, F>(&self, road: &'static str, mut dial: impl FnMut() -> F) -> T
    where
        F: std::future::Future<Output = Result<T, Refusal>>,
    {
        let mut pause = Pause::default();
        loop {
            match dial().await {
                Ok(connected) => return connected,
                Err(e) => self.failed(road, e.code, &e.message),
            }
            pause.wait().await;
        }
    }

    /// One whole attempt of the road `name` failed with `code`.
    pub fn failed(&self, name: &'static str, code: i32, why: &str) {
        let ends = {
            let mut roads = self.roads();
            let Some(road) = roads.each.get_mut(name).filter(|road| !road.ended) else { return };
            (road.failed, road.why) = (Some(code), Some(why.to_string()));
            self.settle(&roads)
        };
        node_health::tell(name, State::Connecting, Some(why));
        if !ends {
            self.away(name, why);
        }
    }

    /// The end of a node of which no road stood and each first attempt
    /// failed. Its code is one that a supervisor starts again where one road
    /// is only unreachable now: a refused pair beside a silent DERP server is
    /// no reason to stay down.
    fn settle(&self, roads: &Roads) -> bool {
        if roads.ready || roads.each.values().any(|road| road.failed.is_none()) {
            return false;
        }
        let mut codes = roads.each.values().filter_map(|road| road.failed);
        let code = if roads.each.len() > 1 {
            Fault::RelayUnreachable.code()
        } else {
            codes.next().unwrap_or_else(|| Fault::RelayUnreachable.code())
        };
        let why = roads.each.iter().map(|(name, r)| format!("{name}: {}", r.why.as_deref().unwrap_or("no answer")));
        let why = format!("no road came online: {}", why.collect::<Vec<_>>().join("; "));
        self.end.send_replace(Some((code, why)));
        true
    }

    /// A setting that `name` cannot use, found as it starts: the node ends
    /// with it, but never once another road serves.
    #[cfg(feature = "iroh")]
    pub fn invalid(&self, name: &'static str, refusal: Refusal) {
        if self.roads().ready {
            return self.failed(name, refusal.code, &refusal.message);
        }
        self.end.send_replace(Some((refusal.code, refusal.message)));
    }

    /// A temporary edge refusal can keep the tunnel's internal retry loop
    /// running forever. Give it its registration budget before settling a
    /// start. The loop stays alive beside any road that already serves.
    pub fn tunnel_limit(&self) {
        let roads = self.roads();
        if roads.ready {
            return;
        }
        let Some(road) = roads.each.get(TUNNEL) else { return };
        let why = road.why.clone().unwrap_or_else(|| "the edge did not register the tunnel in time".into());
        drop(roads);
        self.failed(TUNNEL, Fault::RelayUnreachable.code(), &why);
    }

    /// Why the pair's road has no socket at the limit of its first attempt;
    /// none where that no longer counts.
    fn pair_is_late(&self) -> Option<String> {
        let roads = self.roads();
        let road = roads.each.get(PAIR).filter(|road| !roads.ready && road.failed.is_none())?;
        let limit = crate::pairs::REQUEST_LIMIT.as_secs();
        Some(road.why.clone().unwrap_or_else(|| format!("no socket of the relay within {limit} s")))
    }

    /// Resolves with the end of a node that no road readied; never, once one
    /// did. The pair's loop dials for ever and gives no end of an attempt:
    /// its first one is over at its socket's limit.
    pub async fn refusal(&self) -> Refusal {
        let mut end = self.end.subscribe();
        let limit = tokio::time::sleep(crate::pairs::REQUEST_LIMIT);
        tokio::pin!(limit);
        let mut waits = self.roads().each.contains_key(PAIR);
        loop {
            if let Some((code, message)) = end.borrow_and_update().clone() {
                return Refusal { code, message };
            }
            tokio::select! {
                _ = end.changed() => {}
                () = &mut limit, if waits => {
                    waits = false;
                    if let Some(why) = self.pair_is_late() {
                        self.failed(PAIR, Fault::RelayUnreachable.code(), &why);
                    }
                }
            }
        }
    }
}

/// Each road and how it stands; the reasons shown count as said.
fn snapshot(each: &mut BTreeMap<&'static str, Road>) -> String {
    let words = each.iter_mut().map(|(name, road)| match (road.up, road.ended, &road.why) {
        (true, ..) => format!("{name} online"),
        (_, true, why) => format!("{name} ended ({})", why.as_deref().unwrap_or("no reason")),
        (_, _, Some(why)) => {
            road.told = true;
            format!("{name} connecting ({why})")
        }
        _ => format!("{name} connecting (first attempt in progress)"),
    });
    words.collect::<Vec<_>>().join(", ")
}

/// The wait between two attempts of a road that does not stand: 2 s, as a
/// short cut is the common one, then twice as long each time, to 5 minutes.
pub(crate) struct Pause(Duration);

impl Default for Pause {
    fn default() -> Self {
        Self(Duration::from_secs(2))
    }
}

impl Pause {
    pub async fn wait(&mut self) {
        tokio::time::sleep(self.0).await;
        self.0 = (self.0 * 2).min(Duration::from_secs(300));
    }
}

#[cfg(test)]
#[path = "node_start_tests.rs"]
mod tests;
