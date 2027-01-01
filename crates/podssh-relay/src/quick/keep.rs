//! The node's connections to the quick tunnel's edge, kept (T-400, T-402): a
//! race of the roads that the node gives for each connection
//! ([`super::roads`]), the line of each registration, and a new race after
//! each loss, its wait doubled from 1 s to 30 s, or the edge's own after a
//! refusal for now. A second connection, of the index 1, starts once the
//! first registered, the road that won first at the head of its race. On the
//! edge's GOAWAY a connection's next race starts at once, under the other
//! index of its pair (0 and 2, 1 and 3), while the old connection keeps its
//! visitors for the drain. A refusal for good of the first connection, and a
//! first race in which no road reached the edge, end the node; the second
//! connection's end is its own. At the stop, each connection unregisters.
//! A leg whose budget is spent (the relay's, T-1158) is replaced as after a
//! GOAWAY, and the node ends it once its drain is over, as the edge does not.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::Instant;

use super::origin::Visit;
use super::register::Connector;
use super::roads::{self, Failed, Road, Serving, Spend};
use super::serve::{Ended, Step, CLOSE_GRACE, DRAIN, UNREGISTER_WAIT};

/// The waits between races after a loss: doubled from the first, to the
/// most.
pub const RETRY_FIRST: Duration = Duration::from_secs(1);
pub const RETRY_MOST: Duration = Duration::from_secs(30);
/// The longest wait that the edge's refusal for now gets: the tunnel can be a
/// node's one door, and a wait of a day, or a wrong one, would shut it.
pub const REFUSED_MOST: Duration = Duration::from_secs(300);
/// How long the first connection's races may fail with no registration, also
/// where a road reached the edge, before the node ends: its name would not
/// work (T-1159).
pub const FIRST_BOUND: Duration = Duration::from_secs(25);
/// How long the end, or the next race of its index, waits for a connection
/// that drains to unregister and close: the unregistration's wait, the
/// close's grace, and a second.
const END_WAIT: Duration = Duration::from_secs(UNREGISTER_WAIT.as_secs() + CLOSE_GRACE.as_secs() + 1);

/// What one race asks of the node's roads: the index of the connection, and
/// the road that won the last race, to start with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub conn_index: u8,
    pub first: Option<&'static str>,
}

/// The node's roads for a race, made for each race, as the edge's regions
/// are asked for again each time.
pub type Roads = Arc<dyn Fn(Plan) -> Made + Send + Sync>;
/// The making of a race's roads.
pub type Made = Pin<Box<dyn Future<Output = Vec<Road>> + Send>>;
/// Where the node's lines go.
pub type Say = Arc<dyn Fn(String) + Send + Sync>;

/// What the node gives to keep its connections.
pub struct Keep<V> {
    pub connector: Arc<Connector>,
    pub visit: V,
    pub roads: Roads,
    pub say: Say,
    /// Called once, after the line of the first registration: a detached
    /// node goes on then.
    pub ready: Box<dyn FnOnce() + Send>,
    /// How many connections the node keeps at once: 1, or 2 (T-402).
    pub connections: u8,
}

/// Why the node ends with no stop asked.
#[derive(Debug)]
pub enum Gone {
    /// No road registered: none reached the edge, or the bound passed; what each said.
    Unreached(String),
    /// The edge refused the tunnel's connection for good: its line.
    Refused(String),
}

/// What the connections of one node share.
struct Shared<V> {
    connector: Arc<Connector>,
    visit: V,
    roads: Roads,
    say: Say,
    ready: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// The road that won the latest race of any connection: each next race
    /// starts with it, and the second connection waits for it.
    won: watch::Sender<Option<&'static str>>,
}

impl<V> Shared<V> {
    /// A line of the connection `conn_index`; the first's lines name none.
    fn tell(&self, conn_index: u8, line: String) {
        match conn_index {
            0 => (self.say)(line),
            n => (self.say)(format!("connection {n}: {line}")),
        }
    }
}

/// " (podssh speaks ...)" after an end that a change of cloudflared would
/// give (T-339).
fn speaks(e: &Ended) -> String {
    match e.may_be_the_protocol() {
        true => format!(" (podssh speaks {})", super::speaks()),
        false => String::new(),
    }
}

/// The line of each road that failed.
fn lost(failed: &[(&'static str, Failed)]) -> String {
    let each = failed.iter().map(|(road, why)| match why {
        Failed::Ended(e) => format!("{road}: {e}{}", speaks(e)),
        Failed::Dial(why) => format!("{road}: {why}"),
    });
    let each: Vec<String> = each.collect();
    match each.is_empty() {
        true => "no road to the edge".to_string(),
        false => each.join("; "),
    }
}

/// The end of `ended`, a connection's or a road's: the node's end for a
/// refusal for good; else the line of the wait, which a refusal for now
/// sets to the edge's.
fn after(ended: &Ended, wait: &mut Duration) -> Result<String, Gone> {
    match ended {
        Ended::Refused { cause, retry: false, .. } => {
            Err(Gone::Refused(format!("the edge refused the tunnel's connection: {cause}{}", speaks(ended))))
        }
        Ended::Refused { cause, after, .. } => {
            // The edge's own time, to a bound; one of none, or a short one,
            // never makes the tries faster than the node's own backoff.
            *wait = (*after).min(REFUSED_MOST).max(*wait);
            let secs = wait.as_secs();
            Ok(format!("the edge refused the connection for now ({cause}){}; trying again in {secs} s", speaks(ended)))
        }
        e => Ok(format!("{e}{}; connecting again in {} s", speaks(e), wait.as_secs())),
    }
}

/// Wait `wait`, unless the end comes first, and double it for the next time.
async fn pause(wait: &mut Duration, end: &mut watch::Receiver<bool>) {
    tokio::select! {
        () = tokio::time::sleep(*wait) => {}
        _ = end.wait_for(|end| *end) => {}
    }
    *wait = wait.saturating_mul(2).min(RETRY_MOST);
}

/// How a connection that registered went.
enum Served {
    /// The edge sent GOAWAY: the connection drains in its task.
    GoingAway,
    /// Its leg's budget is spent: it drains, and the node ends it after.
    Spent(Spend),
    /// It ended, at the end asked for or before it.
    Ended(Result<(), Ended>),
}

/// A connection that drains while the next one serves, under its index:
/// after the edge's GOAWAY, whose close ends it, or after its leg spent its
/// budget, which the node ends at `until` (T-1158).
struct Draining {
    serving: Serving,
    index: u8,
    until: Option<Instant>,
}

/// Until `serving` ends, the edge sends its GOAWAY or its leg's budget is
/// spent, its lines said; the drain of `draining` is ended at its deadline
/// meanwhile.
async fn served<V>(
    shared: &Shared<V>,
    serving: &mut Serving,
    conn_index: u8,
    draining: &mut Option<Draining>,
) -> Served {
    let mut open = true;
    loop {
        let until = draining.as_ref().and_then(|old| old.until);
        tokio::select! {
            // A GOAWAY and the close that follows it at once: the GOAWAY.
            biased;
            step = serving.steps.recv(), if open => match step {
                Some(Step::GoingAway) => return Served::GoingAway,
                Some(Step::Unregistered) => shared.tell(conn_index, "unregistered".into()),
                Some(_) => {}
                None => open = false,
            },
            spend = roads::spent(&mut serving.spent) => return Served::Spent(spend),
            ended = roads::ended(&mut serving.served) => return Served::Ended(ended),
            () = sleep_until(until), if until.is_some() => {
                if let Some(old) = draining.take() {
                    let (index, road) = (old.index, old.serving.road);
                    end_drain(old).await;
                    shared.tell(index, format!("the drain of its connection over {road} is over: closed"));
                }
            }
        }
    }
}

/// `next` drains in the place of the connection that drained before it,
/// which ends first: it holds the index that comes next.
async fn drain_next(draining: &mut Option<Draining>, next: Draining) {
    if let Some(older) = draining.replace(next) {
        end_drain(older).await;
    }
}

/// The end of a connection that drains: its unregistration, then its close.
async fn end_drain(mut old: Draining) {
    old.serving.stop();
    let _ = tokio::time::timeout(END_WAIT, old.serving.finished()).await;
}

/// Until `deadline`; for ever with none.
async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// The other index of the pair of `conn_index`: 0 and 2, 1 and 3, as the
/// edge took four connections of one quick tunnel (cfrs #54).
fn paired(conn_index: u8) -> u8 {
    conn_index ^ 2
}

/// One connection, the index `base` and its pair's, kept until `end`.
async fn connection<V>(shared: &Shared<V>, base: u8, mut end: watch::Receiver<bool>) -> Result<(), Gone>
where
    V: Visit + Clone + Send + 'static,
{
    let (mut wait, mut reached, mut index) = (RETRY_FIRST, false, base);
    // A node with no registration yet has no name to keep: the bound ends it.
    let (mut registered, opened) = (false, Instant::now());
    // The connection that drains after a GOAWAY or a spent budget, while the
    // next one serves.
    let mut draining: Option<Draining> = None;
    let kept = loop {
        if *end.borrow() {
            break Ok(());
        }
        let (began, plan) = (Instant::now(), Plan { conn_index: index, first: *shared.won.borrow() });
        let (made, ours, visitor, all) =
            ((*shared.roads)(plan), shared.connector.clone(), shared.visit.clone(), end.clone());
        // The race is timed from its roads' start, apart from the finding
        // of the edge before it, which only the first connection pays.
        let race = async move {
            let roads = made.await;
            let raced = Instant::now();
            (roads::race(roads, ours, index, visitor, all).await, raced)
        };
        let (race, raced) = tokio::select! {
            race = race => race,
            _ = end.wait_for(|end| *end) => break Ok(()),
        };
        // Each connection that registered too is let go.
        for dismissed in &race.dismissed {
            dismissed.stop();
        }
        let Some(mut serving) = race.kept else {
            // A road that connected reached the edge, though it registered
            // nothing: the node goes on, as the edge is there.
            reached |= race.failed.iter().any(|(_, why)| matches!(why, Failed::Ended(_)));
            let refused = race.failed.iter().find_map(|(_, why)| match why {
                Failed::Ended(e @ Ended::Refused { .. }) => Some(e),
                _ => None,
            });
            let line = match refused.map(|refused| after(refused, &mut wait)) {
                Some(Ok(line)) => line,
                Some(Err(gone)) => break Err(gone),
                None if base == 0 && !registered && (!reached || opened.elapsed() >= FIRST_BOUND) => {
                    break Err(Gone::Unreached(lost(&race.failed)))
                }
                None => format!("{}; trying again in {} s", lost(&race.failed), wait.as_secs()),
            };
            shared.tell(index, line);
            pause(&mut wait, &mut end).await;
            continue;
        };
        (reached, registered, wait) = (true, true, RETRY_FIRST);
        shared.won.send_replace(Some(serving.road));
        for (road, why) in &race.failed {
            shared.tell(index, format!("{road} gave way: {why}"));
        }
        for road in &race.silent {
            shared.tell(index, format!("{road} gave way: it had not registered when {} did", serving.road));
        }
        let (took, road, location) = (raced.elapsed().as_secs_f64(), serving.road, &serving.location);
        let found = raced.duration_since(began).as_secs_f64();
        let line = format!("registered at Cloudflare's {location}, over {road} (its race took {took:.1} s, after {found:.1} s to find the edge)");
        shared.tell(index, line);
        let ready = shared.ready.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(ready) = ready {
            ready();
        }
        let ended = match served(shared, &mut serving, index, &mut draining).await {
            Served::GoingAway => {
                let drain = DRAIN.as_secs();
                let line = format!("the edge sent GOAWAY: a new connection now; its visitors stay up to {drain} s");
                shared.tell(index, line);
                // The edge closes it at its drain's end.
                drain_next(&mut draining, Draining { serving, index, until: None }).await;
                index = paired(index);
                continue;
            }
            Served::Spent(spend) => {
                let drain = spend.drain.as_secs();
                shared.tell(index, format!("{}: a new connection now; its visitors stay up to {drain} s", spend.why));
                // The edge sent no GOAWAY, so the node ends it at its drain's end.
                let until = Some(Instant::now() + spend.drain);
                drain_next(&mut draining, Draining { serving, index, until }).await;
                index = paired(index);
                continue;
            }
            Served::Ended(ended) => ended,
        };
        let line = match ended.map_err(|e| after(&e, &mut wait)) {
            Ok(()) => break Ok(()),
            Err(Ok(line)) => line,
            Err(Err(gone)) => break Err(gone),
        };
        shared.tell(index, line);
        pause(&mut wait, &mut end).await;
    };
    // The connection that drains ends with the others: `end` asked for it,
    // or this asks.
    if let Some(old) = draining {
        end_drain(old).await;
    }
    kept
}

/// Keep the node's connections to the edge until `stop`, or until the node
/// must end.
pub async fn keep<V>(keep: Keep<V>, stop: watch::Receiver<bool>) -> Result<(), Gone>
where
    V: Visit + Clone + Send + 'static,
{
    let Keep { connector, visit, roads, say, ready, connections } = keep;
    let won = watch::channel(None).0;
    let shared = Shared { connector, visit, roads, say, ready: Mutex::new(Some(ready)), won };
    // Each connection's end: the stop, or the node's end that the first
    // connection's end is. A stop whose sender is gone is a stop.
    let (ending, end) = watch::channel(false);
    let ending = Arc::new(ending);
    tokio::spawn({
        let (ending, mut stop) = (ending.clone(), stop);
        async move {
            let _ = stop.wait_for(|stop| *stop).await;
            ending.send_replace(true);
        }
    });
    let first = async {
        let kept = connection(&shared, 0, end.clone()).await;
        ending.send_replace(true);
        kept
    };
    let second = async {
        let (mut won, mut until) = (shared.won.subscribe(), end.clone());
        if connections < 2 {
            return;
        }
        tokio::select! {
            _ = won.wait_for(|road| road.is_some()) => {}
            _ = until.wait_for(|end| *end) => return,
        }
        // The second connection's end leaves the first serving.
        if let Err(Gone::Refused(line) | Gone::Unreached(line)) = connection(&shared, 1, end.clone()).await {
            shared.tell(1, format!("{line}; the node keeps one connection"));
        }
    };
    let (kept, ()) = tokio::join!(first, second);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_s_wait_is_kept_to_a_bound_and_never_under_the_node_s_own() {
        for (asked, own, kept) in [(0, 4, 4), (60, 1, 60), (300, 30, 300), (86_400, 1, 300)] {
            let after_it = Duration::from_secs(asked);
            let refused = Ended::Refused { cause: "busy".into(), retry: true, after: after_it };
            let mut wait = Duration::from_secs(own);
            let line = after(&refused, &mut wait).unwrap();
            assert_eq!(wait, Duration::from_secs(kept));
            assert!(line.ends_with(&format!("; trying again in {kept} s")), "{line}");
        }
    }
}
