//! The connection of a link over SSH, on any road of `podssh ssh`.
//!
//! The link decides when a connection ends, so russh's own keepalive is off:
//! it would end one that is only silent, with the work on it. Each connection
//! has a record of its own ([`Scope`]), as two of them to one destination
//! live side by side: the server's last words, the forwards of `-R` and how
//! far the login got are never the other one's.

mod failed;
mod wire;

#[cfg(all(test, unix))]
mod tests;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use podssh_ssh::outcome::Scope;
use podssh_ssh::{Connection, Log, LogLevel, RelayStatus};
use tokio::time::Instant;

use self::wire::{Cut, Wire};
use super::{BoxFuture, Conn, DialFailed, Dialer, Link, Took};
use crate::ssh::resolve::Resolved;
use crate::ssh::transport::DirectProxy;
use crate::ssh::{node_roads, route_watch, transport, window};

/// How long the goodbye to the server may take before the transport is cut.
const GOODBYE: Duration = Duration::from_millis(500);
/// How often a connection whose last hop can end alone is looked at.
const LOOK: Duration = Duration::from_secs(1);
/// How long the end's own words may come after the stream's end.
const WORDS: Duration = Duration::from_millis(250);
/// russh's loop that waits this long for a reader here reads nothing of its
/// stream: that is this side's silence, not the machine's.
const HELD: Duration = Duration::from_millis(500);
/// The lines of a dial that are kept, the last ones.
const LINES: usize = 8;

/// The error lines of a dial or of a road, for the cause of its failure.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Lines {
    fn hear(&self, level: LogLevel, line: &str) {
        if level <= LogLevel::Error {
            let mut lines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if lines.len() == LINES {
                lines.remove(0);
            }
            lines.push(line.to_string());
        }
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Dials one machine: each way is a command line of `ssh`, resolved.
pub(crate) struct SshDialer {
    ways: Vec<Resolved>,
}

impl SshDialer {
    /// `ways`, the first one first; there is one at least. No question is
    /// asked, as nobody is there to answer.
    pub(crate) fn new(mut ways: Vec<Resolved>) -> SshDialer {
        for way in &mut ways {
            let options = &mut way.options;
            options.set_batch_mode();
            options.remembered.get_or_insert_with(Default::default);
            options.keepalive_interval = None;
            for hop in &mut options.jump_options {
                hop.keepalive_interval = None;
            }
        }
        SshDialer { ways }
    }
}

/// Tell `link` of each change of this host's default route, for as long as
/// this runs. Where the routes cannot be read (Windows, macOS) it does
/// nothing, and the next question of the link finds a dead connection.
pub(crate) async fn follow_routes<D: Dialer>(link: &Link<D>) {
    loop {
        route_watch::Watch::start().await.changed().await;
        link.woke();
    }
}

/// The log of a dial and of its connection, which `lines` hears too.
fn log_of(resolved: &Resolved, lines: &Lines) -> Arc<Log> {
    let level = resolved.options.log_level;
    let log = match &resolved.log_file {
        // The caller checked the file; if it went since, stderr takes the lines.
        Some(path) => Log::to_file(level, path).unwrap_or_else(|_| Log::new(level)),
        None => Log::new(level),
    };
    let lines = lines.clone();
    Arc::new(log.heard_by(move |level, line| lines.hear(level, line)))
}

impl Dialer for SshDialer {
    type Conn = SshConn;

    fn dial(&self, way: usize) -> BoxFuture<'_, Result<SshConn, DialFailed>> {
        let scope = Scope::new();
        Box::pin(scope.clone().run(dial(&self.ways[way], scope)))
    }

    fn ways(&self) -> usize {
        self.ways.len()
    }
}

/// The road, then the login of each hop, as `job::far::connect` makes them,
/// with the kind of each failure kept.
async fn dial(resolved: &Resolved, scope: Scope) -> Result<SshConn, DialFailed> {
    let lines = Lines::default();
    let log = log_of(resolved, &lines);
    let started = Instant::now();
    let reached = node_roads::reach_any(resolved, &log).await.map_err(|not| failed::road(not, lines.take()))?;
    let dialed = started.elapsed();
    let mut options = window::on(&resolved.options, window::road(&resolved.transport, &reached));
    options.direct_road |= reached.direct;
    let first = options.jump.first().unwrap_or(&options.destination);
    let target = podssh_ws::dial::authority(&first.host, first.port);
    let ends = Ends { relay: reached.relay, proxy: reached.direct_proxy, target };
    transport::keep(reached.layer);
    let wire = Wire::new();
    // A login that is given up leaves nothing behind that waits for a
    // silent server.
    let cut = Cut(wire.clone());
    let hops = podssh_ssh::run::connect_hops(wire.watch(reached.stream), &options, &log)
        .await
        .map_err(|e| failed::login(e, &ends, lines.take()))?;
    lines.take();
    let took = Took { dial: Some(dialed), login: Some(started.elapsed() - dialed) };
    Ok(SshConn {
        hops: Arc::new(hops),
        cut: Mutex::new(Some(cut)),
        wire,
        scope,
        lines,
        ends,
        took,
        work: Arc::default(),
    })
}

/// What a road says of its end beside the SSH client's words.
struct Ends {
    relay: Option<RelayStatus>,
    proxy: Option<DirectProxy>,
    target: String,
}

/// One connection, each of its hops logged in.
pub(crate) struct SshConn {
    /// The destination's is the last.
    hops: Arc<Vec<Connection>>,
    /// Dropped with the connection, or with its goodbye: the transport ends
    /// then in any case.
    cut: Mutex<Option<Cut>>,
    wire: Arc<Wire>,
    scope: Scope,
    lines: Lines,
    ends: Ends,
    took: Took,
    work: Arc<AtomicUsize>,
}

/// Work that runs on a connection, until it is dropped.
pub(crate) struct Work(Arc<AtomicUsize>);

impl Drop for Work {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl SshConn {
    /// The destination's connection, for channels.
    pub(crate) fn handle(&self) -> &Connection {
        self.hops.last().expect("a connection has its destination")
    }

    /// Each hop, the destination's last; there is one at least.
    pub(crate) fn hops(&self) -> Arc<Vec<Connection>> {
        self.hops.clone()
    }

    /// The record of this connection. What runs on it runs in this scope, so
    /// that it finds the forwards of `-R` and the server's words of its own
    /// connection.
    pub(crate) fn scope(&self) -> &Scope {
        &self.scope
    }

    /// Count one command or stream, from before its channel is opened.
    pub(crate) fn work(&self) -> Work {
        self.work.fetch_add(1, Ordering::SeqCst);
        Work(self.work.clone())
    }

    /// Why the connection ended: the server's words, then the relay's, then
    /// a line of the road, then what the client saw.
    async fn why(&self) -> String {
        // russh tells its handler a moment after it let the stream go.
        let words = async {
            while !podssh_ssh::handler::cause_kept() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let words = async {
            let _ = tokio::time::timeout(WORDS, words).await;
            (podssh_ssh::handler::take_last_disconnect(), podssh_ssh::handler::take_last_error())
        };
        let (said, broke) = self.scope.run(words).await;
        failed::ended(said, broke, &self.ends, self.lines.take())
    }
}

impl Conn for SshConn {
    fn closed(&self) -> BoxFuture<'_, String> {
        Box::pin(async {
            // A hop's connection stays when the destination's ends alone.
            while !self.handle().is_closed() {
                let _ = tokio::time::timeout(LOOK, self.wire.ended()).await;
                if self.wire.has_ended() {
                    break;
                }
            }
            self.why().await
        })
    }

    fn probe(&self) -> BoxFuture<'_, Result<Duration, ()>> {
        Box::pin(async {
            let started = Instant::now();
            // It is Ok also when the session ended before the answer.
            let sent = self.handle().send_ping().await;
            (sent.is_ok() && !self.handle().is_closed()).then(|| started.elapsed()).ok_or(())
        })
    }

    fn last_heard(&self) -> Instant {
        let step = self.handle().step().now();
        match step.is_some_and(|s| s.channel.is_some() && s.since.elapsed() >= HELD) {
            true => Instant::now(),
            false => self.wire.last_heard(),
        }
    }

    fn busy(&self) -> usize {
        self.work.load(Ordering::SeqCst)
    }

    fn end(&self) {
        let Some(cut) = self.cut.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
        let (hops, wire) = (self.hops.clone(), self.wire.clone());
        let goodbye = async move {
            let _ = tokio::time::timeout(GOODBYE, podssh_ssh::run::disconnect_all(&hops)).await;
            let _ = tokio::time::timeout(GOODBYE, wire.ended()).await;
            drop(cut);
        };
        // With no runtime there is no goodbye, and its drop cuts.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(goodbye);
        }
    }

    fn took(&self) -> Took {
        self.took
    }
}
