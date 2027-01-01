//! The start of a node's roads (T-1377). A node is a rescue door: its roads
//! start together, the first one online readies it, and each other one is
//! tried again by itself. The node ends at its start only when the first
//! attempt of every road failed. After readiness, temporary loss costs its own
//! tries. A final refusal ends the affected runner.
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

// The waits between two attempts of a road.
#[path = "node_start_waits.rs"]
mod waits;
#[cfg(any(test, feature = "iroh"))]
pub(crate) use waits::refused_for_load;
pub(crate) use waits::{Overload, Pause, LOAD, STOOD};

use crate::exitmap::Fault;
use crate::node_health::{self, State, PAIR, TUNNEL};
use crate::node_record::Say;
use crate::relay_settings::Refusal;

/// The iroh road's endpoint takes its roots once, as it opens: a CA file that
/// cannot be read is a setting that it cannot use (78). The other roads read the
/// file at each dial, so one that comes later, as from a disk not mounted yet,
/// serves, and a start that no road carried ends with 69.
#[cfg(feature = "iroh")]
pub fn check_trust(trust: &podssh_ws::Trust) -> Result<(), Refusal> {
    podssh_ws::tls::roots_for(trust).map(drop).map_err(|e| Refusal::config(podssh_ws::text::said(&e)))
}

#[derive(Default)]
struct Road {
    up: bool,
    /// Its last line `online ...`: another one while it stands is a move.
    line: String,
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

/// The last fallbacks beside a pair (T-436, T-694). They stand only while a
/// client's session comes over them, so neither `podssh status` nor the line
/// `ready:` has them as roads that are down.
const FALLBACKS: [&str; 2] = ["transit", "croc"];

#[derive(Clone)]
pub(crate) struct Start {
    roads: Arc<Mutex<Roads>>,
    /// An upgrade in place: this start holds the sessions of a node that ran,
    /// which no outage of its roads ended, so none ends it here either.
    goes_on: bool,
    pair_delay: watch::Sender<Duration>,
    primary: watch::Sender<(bool, bool)>,
    /// Whether a road stands now, for the waits of the others.
    standing: watch::Sender<bool>,
    end: watch::Sender<Option<(i32, String)>>,
    say: Say,
}

impl Start {
    /// The roads of `asked` that this node has.
    pub fn new(say: Say, asked: &[(&'static str, bool)]) -> Self {
        let mut each = BTreeMap::new();
        for &(name, _) in asked.iter().filter(|(_, has)| *has) {
            if !FALLBACKS.contains(&name) {
                node_health::tell(name, State::Connecting, None);
            }
            each.insert(name, Road::default());
        }
        let primary = watch::channel((!each.contains_key(PAIR), !each.contains_key(node_health::DERP))).0;
        let roads = Arc::new(Mutex::new(Roads { each, ready: false }));
        let goes_on = crate::node_upgrade::goes_on();
        let (pair_delay, end, standing) =
            (watch::channel(Duration::ZERO).0, watch::channel(None).0, watch::channel(false).0);
        Self { roads, goes_on, primary, pair_delay, standing, end, say }
    }

    /// A road came or went: a fallback, whose end nothing tells, counts for none.
    fn moved(&self, roads: &Roads) {
        let stands = roads.each.iter().any(|(name, road)| road.up && !FALLBACKS.contains(name));
        self.standing.send_if_modified(|now| std::mem::replace(now, stands) != stands);
    }

    fn tried(&self, name: &str) {
        self.primary.send_if_modified(|(pair, derp)| {
            let flag = match name {
                PAIR => pair,
                node_health::DERP => derp,
                _ => return false,
            };
            !std::mem::replace(flag, true)
        });
    }

    /// Both primary roads had their first opportunity, in either order.
    pub async fn after_primary(&self) {
        let mut seen = self.primary.subscribe();
        let _ = seen.wait_for(|state| *state == (true, true)).await;
    }

    pub fn fallback_session(&self, name: &'static str) {
        self.change(name, true, &format!("online: a session over {name}"));
    }

    /// A room without a session has had its chance to ready the node.
    pub fn fallback_limit(&self) {
        let mut roads = self.roads();
        if roads.ready {
            return;
        }
        for name in FALLBACKS {
            if let Some(road) = roads.each.get_mut(name) {
                road.failed = Some(Fault::RelayUnreachable.code());
                road.why = Some("no fallback session".into());
            }
        }
        self.settle(&roads);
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
        if road.ended {
            return;
        }
        if road.up {
            // A road that moved with no loss between says where it stands now.
            // Of a tunnel's two connections, one stands: no change of the road.
            if name != TUNNEL && std::mem::replace(&mut road.line, line.to_string()) != line {
                (self.say)(line.to_string());
            }
            return;
        }
        self.tried(name);
        *road = Road { up: true, line: line.to_string(), failed: road.failed, ..Road::default() };
        self.moved(&roads);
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
        let told = std::mem::replace(&mut road.told, true);
        self.moved(&roads);
        if told && !stood {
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
        let (start, overload) = (self.clone(), Overload::default());
        let lines: Say = Arc::new(move |line: String| {
            // A reload's own word of the road, no try's: always said.
            if line.starts_with("the pair's road: ") {
                return (start.say)(line);
            }
            let online = line.starts_with("online");
            // The runner's own tries go on at their pace, as before T-1377: a
            // host whose network comes late, or a relay that starts again, has
            // its road back within them. Only a relay that refuses for load is
            // left alone for longer; that future is held at its retry sleep, so
            // that the pair and its renewal stay as they are.
            let unreached = line.starts_with("the node could not connect to the relay (");
            if unreached || line.starts_with("the relay still holds ") {
                start.tried(PAIR);
            }
            if overload.rests(&line) {
                start.pair_delay.send_replace(LOAD);
            }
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
            let began = tokio::time::Instant::now();
            let run = crate::serve_cycle::pair_runs(config, handler.clone(), until);
            let exit = self.pace_pair(run, until()).await;
            if !self.pair_waits(label, &exit) {
                return exit;
            }
            if began.elapsed() >= STOOD {
                pause = Pause::default(); // it held the name meanwhile
            }
            // A reload finds the road here too, and its new pair serves at once.
            let mut cycle = crate::serve_cycle::pair_road(&config.pair);
            tokio::select! {
                () = self.wait(&mut pause, Duration::from_secs(30)) => {}
                () = crate::serve_cycle::cycled(&mut cycle) => {
                    if let Some(next) = crate::serve_cycle::next_pair() {
                        crate::serve_cycle_runs::take(&mut config.pair, next);
                    }
                    pause = Pause::default();
                }
                () = until() => return Exit::Stopped,
            }
        }
    }

    /// Keep the pair runner across its retry wait. Its own stop still runs
    /// immediately and closes any sessions that it holds.
    async fn pace_pair<T>(
        &self,
        run: impl std::future::Future<Output = T>,
        stop: impl std::future::Future<Output = ()>,
    ) -> T {
        tokio::pin!(run, stop);
        let mut delays = self.pair_delay.subscribe();
        loop {
            tokio::select! {
                biased;
                _ = delays.changed() => {
                    let minimum = *delays.borrow_and_update();
                    // Never longer than twice that, however long it lasts: the
                    // pair is many a node's one road back.
                    let mut pause = Pause::default();
                    // A reload's new pair may be at another relay: `run` takes it at once.
                    let mut cycle = crate::serve_cycle::pair_cycles();
                    tokio::select! {
                        () = pause.wait_at_least(minimum) => {}
                        () = crate::serve_cycle::cycled(&mut cycle) => {}
                        () = &mut stop => return run.await,
                    }
                }
                exit = &mut run => return exit,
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
            *road =
                Road { why: Some(why.clone()), told: true, failed: Some(fault.code()), ended: true, ..Road::default() };
        }
        self.moved(&roads);
        if !self.settle(&roads) {
            (self.say)(format!("the pair's road ended: {why}; the other roads go on"));
        }
    }

    /// Dial `road` until it stands. From then on the road's own loop makes
    /// its connections again.
    pub async fn acquire<T, F>(&self, road: &'static str, mut dial: impl FnMut() -> F) -> T
    where
        F: std::future::Future<Output = Result<T, (Refusal, Duration)>>,
    {
        let mut pause = Pause::default();
        loop {
            match dial().await {
                Ok(connected) => return connected,
                Err((e, minimum)) => {
                    self.failed(road, e.code, &e.message);
                    self.wait(&mut pause, minimum).await;
                }
            }
        }
    }

    /// One whole attempt of the road `name` failed with `code`.
    pub fn failed(&self, name: &'static str, code: i32, why: &str) {
        self.tried(name);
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
        if roads.ready || self.goes_on || roads.each.values().any(|road| road.failed.is_none()) {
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
        let roads = self.roads();
        if roads.ready || self.goes_on {
            drop(roads);
            self.failed(name, refusal.code, &refusal.message);
        } else {
            self.end.send_replace(Some((refusal.code, refusal.message)));
        }
    }

    /// A final edge refusal ends this runner. With only the tunnel, the
    /// roads join normally and serve returns its usual stopped code (0).
    pub fn tunnel_ended(&self, why: &str) {
        node_health::tell(TUNNEL, State::Ended, Some(why));
        let mut roads = self.roads();
        if let Some(road) = roads.each.get_mut(TUNNEL) {
            *road = Road {
                ended: true,
                why: Some(why.into()),
                failed: Some(Fault::RelayUnreachable.code()),
                ..Road::default()
            };
        }
        self.moved(&roads);
        (self.say)(format!("the tunnel's road ended: {why}"));
        if roads.each.len() > 1 {
            self.settle(&roads);
        }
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

    /// The refusal of a start whose roads each ended for good. They end in the
    /// poll that finds it, before [`Start::refusal`] is asked again.
    pub fn ended(&self) -> Result<(), Refusal> {
        match self.end.borrow().clone() {
            Some((code, message)) => Err(Refusal { code, message }),
            None => Ok(()),
        }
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
                    self.tried(PAIR);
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
    let shown = each.iter_mut().filter(|(name, road)| road.up || !FALLBACKS.contains(name));
    let words = shown.map(|(name, road)| match (road.up, road.ended, &road.why) {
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

#[cfg(test)]
#[path = "node_start_tests.rs"]
mod tests;
