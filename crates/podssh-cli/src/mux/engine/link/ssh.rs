//! The connection of a link over SSH, on any road of `podssh ssh`.
//!
//! The link decides when a connection ends, so russh's own keepalive is off:
//! it would end one that is only silent, with the work on it. Each connection
//! has a record of its own ([`Scope`]), as two of them to one destination
//! live side by side: the server's last words, the forwards of `-R` and how
//! far the login got are never the other one's.

mod carrier;
mod failed;
mod wire;

#[cfg(all(test, unix))]
mod tests;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use podssh_ssh::outcome::Scope;
use podssh_ssh::{Connection, Log, LogLevel, Options, RelayStatus};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::Instant;

use self::wire::{Cut, Wire};
use super::{Away, BoxFuture, Conn, DialFailed, Dialer, Took};
use crate::ssh::dial_program::{self, Said};
use crate::ssh::resolve::{Resolved, Transport};
use crate::ssh::transport::{DirectProxy, Reached};
use crate::ssh::{node_roads, transport, window};

/// How long the goodbye to the server may take before the transport is cut.
const GOODBYE: Duration = Duration::from_millis(500);
/// How often a connection whose last hop can end alone is looked at.
const LOOK: Duration = Duration::from_secs(1);
/// How long the end's own words may come after the stream's end.
const WORDS: Duration = Duration::from_millis(50);
/// The same for the road that gave up a session: it ends the stream first,
/// then says why.
const ROAD_WORDS: Duration = Duration::from_secs(1);
/// russh's loop that waits this long for a reader here reads nothing of its
/// stream: that is this side's silence, not the machine's.
const HELD: Duration = Duration::from_millis(500);
/// A way through a dial program ends with its program. While that lives, a
/// command on a silent connection waits this long for it beside another that
/// answers: a line can stand still for minutes and go on.
const PATIENCE: Duration = Duration::from_secs(300);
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

    fn is_empty(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Dials one machine: each way is a command line of `ssh`, resolved.
pub(crate) struct SshDialer {
    pub(in crate::mux) wait_for_node: bool,
    ways: Vec<Resolved>,
    /// A login worked: from then on nobody may be there to answer a question.
    known: AtomicBool,
    /// The first try was made: what a later one says, and its program, is
    /// shown only where it is news.
    tried: AtomicBool,
    /// The last failure that the log said, so that a machine that is away for
    /// a day is one line.
    said: Mutex<String>,
}

impl SshDialer {
    /// `ways`, the first one first; there is one at least. The questions of a
    /// login (a password, a new host key) are asked until one worked, where
    /// the options of the way allow it; what was answered is remembered.
    pub(crate) fn new(mut ways: Vec<Resolved>) -> SshDialer {
        for way in &mut ways {
            let options = &mut way.options;
            options.remembered.get_or_insert_with(Default::default);
            options.keepalive_interval = None;
            for hop in &mut options.jump_options {
                hop.keepalive_interval = None;
            }
        }
        SshDialer {
            wait_for_node: false,
            ways,
            known: AtomicBool::new(false),
            tried: AtomicBool::new(false),
            said: Mutex::default(),
        }
    }

    /// The same, for an owner that opens a session as soon as a login worked,
    /// where `follows`: the open then goes with the login.
    pub(crate) fn with_session(mut self, follows: bool) -> SshDialer {
        self.ways.iter_mut().for_each(|way| way.options.session_follows = follows);
        self
    }
}

/// The log that the options of `resolved` name.
fn log_of(resolved: &Resolved) -> Log {
    let level = resolved.options.log_level;
    match &resolved.log_file {
        // The caller checked the file; if it went since, stderr takes the lines.
        Some(path) => Log::to_file(level, path).unwrap_or_else(|_| Log::new(level)),
        None => Log::new(level),
    }
}

/// The log of a try and of its connection, which `lines` hears too. The
/// first try speaks at once, as a person may wait for it. A later one says
/// nothing before `open`: the same failure again is no news.
fn log_for(resolved: &Resolved, first: bool, lines: &Lines, open: &Arc<AtomicBool>) -> Arc<Log> {
    let (lines, open, inner) = (lines.clone(), open.clone(), log_of(resolved));
    if first {
        return Arc::new(inner.heard_by(move |level, line| lines.hear(level, line)));
    }
    Arc::new(Log::new(LogLevel::Quiet).heard_by(move |level, line| {
        lines.hear(level, line);
        if !open.load(Ordering::SeqCst) {
            return;
        }
        match level {
            LogLevel::Quiet | LogLevel::Fatal | LogLevel::Error => inner.error(line),
            LogLevel::Info => inner.info(line),
            LogLevel::Verbose => inner.verbose(line),
            _ => inner.debug(line),
        }
    }))
}

impl Dialer for SshDialer {
    type Conn = SshConn;

    fn dial(&self, way: usize) -> BoxFuture<'_, Result<SshConn, DialFailed>> {
        let scope = Scope::new();
        Box::pin(scope.clone().run(self.try_(way, scope)))
    }

    fn ways(&self) -> usize {
        self.ways.len()
    }

    /// The time and the size of each key and certificate file, of each hop.
    fn keys(&self) -> u64 {
        let mut hash = DefaultHasher::new();
        for options in self.ways.iter().flat_map(|way| way.options.jump_options.iter().chain([&way.options])) {
            for file in options.identity_files.iter().chain(&options.certificate_files) {
                let meta = std::fs::metadata(file).ok();
                meta.map(|meta| (meta.len(), meta.modified().ok())).hash(&mut hash);
            }
        }
        hash.finish()
    }
}

impl SshDialer {
    async fn try_(&self, way: usize, scope: Scope) -> Result<SshConn, DialFailed> {
        let mut resolved = self.ways[way].clone();
        let known = self.known.load(Ordering::SeqCst);
        if known {
            resolved.options.set_batch_mode();
        }
        let lines = Lines::default();
        let first = !self.tried.swap(true, Ordering::SeqCst);
        let open = Arc::new(AtomicBool::new(false));
        let log = log_for(&resolved, first, &lines, &open);
        let program = Said::new(first);
        match dial(&resolved, scope, &log, lines, (&program, known), first && self.wait_for_node).await {
            Ok(conn) => {
                program.show();
                self.known.store(true, Ordering::SeqCst);
                open.store(true, Ordering::SeqCst);
                self.said.lock().unwrap_or_else(PoisonError::into_inner).clear();
                Ok(conn)
            }
            Err((failed, unsaid)) => {
                let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
                if *said != failed.text {
                    program.show();
                }
                if first {
                    unsaid.iter().for_each(|line| log.error(line));
                } else if *said != failed.text {
                    log_of(&resolved).error(&failed.text);
                }
                said.clone_from(&failed.text);
                Err(failed)
            }
        }
    }
}

/// A failure, and its lines that no log has said yet, whole.
type Failed = (DialFailed, Vec<String>);

/// The road, then the login of each hop, as `job::far::connect` makes them,
/// with the kind of each failure kept.
async fn dial(
    resolved: &Resolved,
    scope: Scope,
    log: &Arc<Log>,
    lines: Lines,
    (said, known): (&Said, bool),
    wait_for_node: bool,
) -> Result<SshConn, Failed> {
    let started = Instant::now();
    let (mut lease, mut said, mut login) = (None, said.clone(), None);
    let reached = match &resolved.transport {
        Transport::Exec(program) if program.carrier => {
            let opened = carrier::open(program, &resolved.options, log, &lines, &said, known).await?;
            (lease, said, login) = (Some(opened.lease), opened.said, opened._login);
            opened.reached
        }
        Transport::Exec(program) => dial_program::dial(program, said.clone())
            .await
            .map(|dialed| Reached::plain(dialed.stream))
            .map_err(|failed| (failed::program(&failed, known), vec![failed.line()]))?,
        _ => (if wait_for_node {
            node_roads::login(resolved, log).await
        } else {
            node_roads::reach_any(resolved, log).await
        })
        .map_err(|not| {
            let unsaid = not.lines.clone();
            (failed::road(not, lines.take()), unsaid)
        })?,
    };
    let dialed = started.elapsed();
    let mut options = window::on(&resolved.options, window::road(&resolved.transport, &reached));
    if lease.is_some() {
        options.jump.remove(0);
        options.jump_options.remove(0);
    }
    options.direct_road |= reached.direct;
    options.load = podssh_ssh::pace::Load::Shared;
    let first = options.jump.first().unwrap_or(&options.destination);
    let target = podssh_ws::dial::authority(&first.host, first.port);
    let ends = Ends { relay: reached.relay, proxy: reached.direct_proxy, program: said, target };
    let link = reached.layer.as_ref().map(transport::Carriage::link);
    let wire = Wire::new();
    // A login that is given up leaves nothing behind that waits for a
    // silent server.
    let cut = Cut(wire.clone(), reached.layer);
    let hops = podssh_ssh::run::connect_hops(wire.watch(reached.stream), &options, log).await.map_err(|e| {
        let unsaid = vec![podssh_ws::text::said(&e)];
        (failed::login(e, &ends, lines.take()), unsaid)
    })?;
    drop(login);
    lines.take();
    let inside = inside_options(&options);
    let took = Took { dial: Some(dialed), login: Some(started.elapsed() - dialed) };
    Ok(SshConn {
        carried: lease.is_some(),
        lease: Mutex::new(lease),
        hops: Arc::new(hops),
        cut: Mutex::new(Some(cut)),
        wire,
        scope,
        lines,
        ends,
        took,
        work: Arc::default(),
        inside,
        link,
    })
}

/// The options of a login to the same server over a channel of this
/// connection: the same user, keys and pinned host key, and nothing that was
/// asked for this connection alone.
fn inside_options(options: &Options) -> Options {
    let mut inside = options.clone();
    inside.jump.clear();
    inside.jump_options.clear();
    inside.remote_forwards.clear();
    inside.local_forwards.clear();
    inside.destination.tls = false;
    inside.road = None;
    inside.set_batch_mode();
    inside
}

/// What a road says of its end beside the SSH client's words.
struct Ends {
    relay: Option<RelayStatus>,
    proxy: Option<DirectProxy>,
    /// What the program of the way says; nothing on another road.
    program: Said,
    target: String,
}

/// One connection, each of its hops logged in.
pub(crate) struct SshConn {
    /// The first hop has a login of its own, over a dial program.
    carried: bool,
    /// Its place there, given back with the goodbye.
    lease: Mutex<Option<Arc<carrier::Slot>>>,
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
    inside: Options,
    /// What the road says of its link, where it carries a session that
    /// outlives one.
    link: Option<LinkOf>,
}

type LinkOf = Arc<transport::carriage::Link>;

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

    /// The record of this connection. What runs on it runs in this scope, so
    /// that it finds the forwards of `-R` and the server's words of its own
    /// connection.
    pub(crate) fn scope(&self) -> &Scope {
        &self.scope
    }

    /// Log in to the same server once more over `stream`, a way to it through
    /// this connection. No log says a failure.
    pub(crate) async fn inside<S>(&self, stream: S) -> Result<SshConn, DialFailed>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let scope = Scope::new();
        let (lines, options) = (Lines::default(), &self.inside);
        let heard = lines.clone();
        let log = Arc::new(Log::new(LogLevel::Quiet).heard_by(move |level, line| heard.hear(level, line)));
        let (program, target) = (Said::new(false), self.ends.target.clone());
        let ends = Ends { relay: None, proxy: None, program, target };
        let wire = Wire::new();
        let cut = Cut(wire.clone(), None);
        let hops = scope.run(podssh_ssh::run::connect_hops(wire.watch(stream), options, &log)).await;
        let hops = hops.map_err(|e| failed::login(e, &ends, lines.take()))?;
        Ok(SshConn {
            carried: false,
            lease: Mutex::new(None),
            hops: Arc::new(hops),
            cut: Mutex::new(Some(cut)),
            wire,
            scope,
            lines,
            ends,
            took: Took::default(),
            work: Arc::default(),
            inside: options.clone(),
            // It goes over the outer one, which knows.
            link: None,
        })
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
        if said.is_none() && self.away().is_some() {
            let road = async {
                while self.lines.is_empty() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            };
            let _ = tokio::time::timeout(ROAD_WORDS, road).await;
        }
        failed::ended(said, broke, &self.ends, self.lines.take())
    }
}

impl Conn for SshConn {
    fn closed(&self) -> BoxFuture<'_, String> {
        Box::pin(async {
            if self.hops.len() == 1 {
                self.wire.ended().await;
            }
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

    fn resumes(&self) -> bool {
        self.link.as_ref().is_some_and(|link| link.resumes())
    }

    fn patience(&self) -> Duration {
        if self.carried {
            PATIENCE
        } else {
            Duration::ZERO
        }
    }

    fn away(&self) -> Option<Away> {
        self.link.as_ref().and_then(|link| link.away())
    }

    fn end(&self) {
        let Some(cut) = self.cut.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
        let (hops, wire) = (self.hops.clone(), self.wire.clone());
        let lease = self.lease.lock().unwrap_or_else(PoisonError::into_inner).take();
        let goodbye = async move {
            let _ = tokio::time::timeout(GOODBYE, podssh_ssh::run::disconnect_all(&hops)).await;
            let _ = tokio::time::timeout(GOODBYE, wire.ended()).await;
            drop((cut, lease));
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
