//! What the clients of a warm machine get: sessions, some open before they
//! are asked for ([`podssh_ssh::warm::sessions`]), and channels to other
//! hosts. The commands of `exec` and the SSH server on the local stream both
//! ask here ([`Upstream`]).
//!
//! The sessions belong to one connection ([`WarmConn`]). New work takes those
//! of the connection that the link gives, and waits where it gives none; what
//! got a session keeps its connection. Whoever waits for a session of a
//! connection that stopped to serve asks again at the next one, as nothing
//! was sent yet.

use std::convert::Infallible;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::Duration;

use futures_util::future::BoxFuture;
use podssh_ssh::russh;
use podssh_ssh::russh::client::Msg;
use podssh_ssh::russh::Channel;
use podssh_ssh::warm::hang_up::{hang_up, Runs};
use podssh_ssh::warm::listeners::At;
use podssh_ssh::warm::sessions::{NotOpened, Open, Russh, Sessions};
use podssh_ssh::warm::upstream::{self, Kind, Lease, Listening, Refused, Say, Sink, Upstream};
use podssh_ssh::{Connection, Log};
use tokio::time::Instant;

use super::gate::Gate;
use super::inner::{Far, Inners};
use super::link::ssh::{SshConn, SshDialer, Work};
use super::link::{self, Conn, DialFailed, Dialer, Link, Took};
use super::places::{Held, Stream};
use super::tunnels::side::Side;
use super::tunnels::Tunnels;

/// How often a client that waits at the server's limit hears why.
const SAY_EVERY: Duration = Duration::from_secs(5);
/// How often the sessions are counted again while a client waits.
const GROW_EVERY: Duration = Duration::from_millis(250);
/// How long the server may take to open a channel to another host.
const DIRECT_LIMIT: Duration = Duration::from_secs(60);
/// How long the link may take to see that a connection ended whose session
/// broke.
const MOVE_LIMIT: Duration = Duration::from_secs(2);

/// The destination's connection, for those that need no more than that.
#[derive(Clone)]
pub(super) struct Ssh(pub Arc<SshConn>);

impl Deref for Ssh {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        self.0.handle()
    }
}

/// A connection of the link with the sessions of its own.
pub(super) struct WarmConn {
    pub(super) ssh: Ssh,
    pub(super) sessions: Sessions<Russh<Ssh>>,
    /// A session of it was given out.
    worked: AtomicBool,
    /// More sessions of the same server, over connections inside this one.
    pub(super) inners: Inners,
    pub(super) side: Side,
}

impl WarmConn {
    /// Count one stream.
    pub(super) fn work(&self) -> Work {
        self.ssh.0.work()
    }
}

impl Conn for WarmConn {
    fn closed(&self) -> BoxFuture<'_, String> {
        self.ssh.0.closed()
    }

    fn probe(&self) -> BoxFuture<'_, Result<Duration, ()>> {
        self.ssh.0.probe()
    }

    fn last_heard(&self) -> Instant {
        self.ssh.0.last_heard()
    }

    /// The sessions given out and the streams; one that only waits open is
    /// no work, nor is one that asks for this process itself.
    fn busy(&self) -> usize {
        let given = self.inners.count(self.sessions.counts().held) + self.ssh.0.busy();
        given.saturating_sub(self.side.own())
    }

    fn worked(&self) -> bool {
        self.worked.load(Ordering::SeqCst)
    }

    fn awaited(&self) -> bool {
        self.busy() > 0 || self.side.listens()
    }

    fn end(&self) {
        self.inners.end();
        self.sessions.end("the connection ended");
        self.ssh.0.end();
    }

    fn took(&self) -> Took {
        self.ssh.0.took()
    }
}

/// The connections that live, for the counts of the status.
type Known = Arc<Mutex<Vec<Weak<WarmConn>>>>;

/// Dials with SSH, and opens sessions ahead on what it made.
pub(super) struct Warmer {
    pub ssh: SshDialer,
    pub ahead: usize,
    /// What was learned of the server's own address.
    pub far: Arc<Far>,
}

impl Dialer for Warmer {
    type Conn = WarmConn;

    fn dial(&self, way: usize) -> BoxFuture<'_, Result<WarmConn, DialFailed>> {
        Box::pin(async move {
            let ssh = Ssh(Arc::new(self.ssh.dial(way).await?));
            let (sessions, opener) = Sessions::new(Russh(ssh.clone()), self.ahead);
            tokio::spawn(opener);
            let inners = Inners::new(self.far.clone(), self.ahead);
            let side = Side::new(ssh.clone(), ssh.0.scope().listeners());
            Ok(WarmConn { ssh, sessions, worked: AtomicBool::new(false), inners, side })
        })
    }

    fn ways(&self) -> usize {
        self.ssh.ways()
    }

    fn keys(&self) -> u64 {
        self.ssh.keys()
    }
}

pub(super) struct Pool {
    pub link: Link<Warmer>,
    /// Refuses new work while the lock file is there.
    pub(super) gate: Arc<Gate>,
    known: Known,
    /// Clients that wait for a session.
    waiting: AtomicUsize,
    host: String,
    log: Arc<Log>,
    /// The far listeners of the clients are kept with the standing tunnels.
    tunnels: OnceLock<Weak<Tunnels>>,
}

/// One more in a count until it drops.
struct Counted<'a>(&'a AtomicUsize);

impl<'a> Counted<'a> {
    fn in_(count: &'a AtomicUsize) -> Counted<'a> {
        count.fetch_add(1, Ordering::SeqCst);
        Counted(count)
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Pool {
    pub(super) fn new(link: Link<Warmer>, host: &str, log: &Arc<Log>) -> Pool {
        let (known, waiting, tunnels) = (Known::default(), AtomicUsize::new(0), OnceLock::new());
        Pool { link, gate: Arc::default(), known, waiting, host: host.to_string(), log: log.clone(), tunnels }
    }

    /// The machine's name.
    pub(super) fn host(&self) -> &str {
        &self.host
    }

    pub(super) fn listens_with(&self, tunnels: &Arc<Tunnels>) {
        let _ = self.tunnels.set(Arc::downgrade(tunnels));
    }

    /// The sessions in use on each connection, and the clients that wait.
    pub(super) fn counts(&self) -> (usize, usize) {
        let open = self.live().iter().map(|conn| conn.inners.count(conn.sessions.counts().held)).sum();
        (open, self.waiting.load(Ordering::SeqCst))
    }

    /// The connections inside those of the link.
    pub(super) fn inner_connections(&self) -> usize {
        self.live().iter().map(|conn| conn.inners.up().len()).sum()
    }

    /// Commands and streams on each connection, and the clients that wait.
    /// These first: one that gets its session meanwhile counts twice, and
    /// never not at all.
    pub(super) fn busy(&self) -> usize {
        let waiting = self.waiting.load(Ordering::SeqCst);
        waiting + self.live().iter().map(|conn| conn.busy()).sum::<usize>()
    }

    fn live(&self) -> Vec<Arc<WarmConn>> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.retain(|conn| conn.strong_count() > 0);
        known.iter().filter_map(Weak::upgrade).collect()
    }

    /// Wait until there is a connection; a refusal is one of a dial after
    /// this call.
    pub(super) async fn fresh(&self, deadline: Option<Instant>, say: Say) -> Result<(), Refused> {
        self.link.fresh(deadline, say).await.map(drop).map_err(refusal)
    }

    /// The connection for new work: none while the machine is locked, which
    /// ends the wait too, and no wish for a dial goes out then.
    pub(super) async fn current(&self, deadline: Option<Instant>, say: Say) -> Result<Arc<WarmConn>, Refused> {
        let conn = tokio::select! {
            biased;
            why = self.gate.shuts() => return Err(why),
            got = self.connected(deadline, say) => got?,
        };
        self.gate.check().map(|()| conn)
    }

    /// The connection, locked or not: for what is no new work, such as the end
    /// of a tunnel.
    pub(super) async fn connected(&self, deadline: Option<Instant>, say: Say) -> Result<Arc<WarmConn>, Refused> {
        let conn = self.link.current(deadline, say).await.map_err(refusal)?;
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if !known.iter().any(|k| k.as_ptr() == Arc::as_ptr(&conn)) {
            known.retain(|k| k.strong_count() > 0);
            known.push(Arc::downgrade(&conn));
        }
        drop(known);
        Ok(conn)
    }

    /// A session for a command that is not sent yet, waited for until
    /// `deadline`, or until the machine is locked; `say` hears why it waits.
    /// Its place says once more whether the command may go.
    pub(super) async fn lease(&self, deadline: Option<Instant>, say: Say) -> Result<Lease, Refused> {
        tokio::select! {
            biased;
            why = self.gate.shuts() => Err(why),
            got = self.leased(deadline, say) => got,
        }
    }

    async fn leased(&self, deadline: Option<Instant>, say: Say) -> Result<Lease, Refused> {
        let _waits = Counted::in_(&self.waiting);
        let asked = Instant::now();
        loop {
            let conn = self.connected(deadline, say.clone()).await?;
            // Before it takes one: a client that finds a session open is
            // demand as well.
            conn.demand(self.waiting.load(Ordering::SeqCst), &self.log);
            let got = tokio::select! {
                biased;
                got = conn.session() => got,
                () = self.link.moved(&conn) => continue,
                never = self.say_why(&conn, asked, &say) => match never {},
                never = self.grow(&conn) => match never {},
                () = until(deadline) => {
                    let text = format!("no session within {} s: {}", asked.elapsed().as_secs(), self.why_waiting(&conn));
                    return Err(Refused::new("sessions_full", Kind::Retry, text));
                }
            };
            match got {
                Ok((channel, place, inner)) => {
                    // An answer can be late since the wait began: the session
                    // is kept until it comes, or many clients would each open
                    // one more on a server that is only slow.
                    let still = match self.link.takes(&conn) {
                        true => Ok(true),
                        false => self.connected(deadline, say.clone()).await.map(|now| Arc::ptr_eq(&now, &conn)),
                    };
                    if let Ok(true) = still {
                        conn.worked.store(true, Ordering::SeqCst);
                        let held = Held { _place: place, _inner: inner, conn, gate: self.gate.clone() };
                        return Ok(Lease::new(channel, held));
                    }
                    Russh::<Ssh>::close(channel);
                    still?;
                }
                Err(NotOpened::Refused(why)) => {
                    let text = format!("the server opened no session: open failed: {why}");
                    return Err(Refused::new("session_refused", Kind::Refused, text));
                }
                // It broke, and the link sees it in a moment.
                Err(NotOpened::Ended(why)) => self.left(&conn, why).await?,
            }
        }
    }

    /// Until the link gives `conn` to nobody any more; `why` where it still
    /// does after its time.
    async fn left(&self, conn: &Arc<WarmConn>, why: String) -> Result<(), Refused> {
        let moved = tokio::time::timeout(MOVE_LIMIT, self.link.moved(conn)).await;
        moved.map_err(|_| Refused::new("connection_lost", Kind::Retry, why))
    }

    /// Sees that `conn` has sessions enough for the clients that wait, now
    /// and as they wait: the server's limit shows itself late. Never ends.
    async fn grow(&self, conn: &Arc<WarmConn>) -> Infallible {
        loop {
            conn.demand(self.waiting.load(Ordering::SeqCst), &self.log);
            tokio::time::sleep(GROW_EVERY).await;
        }
    }

    /// Says every few seconds why the server gives no session; never ends.
    async fn say_why(&self, conn: &WarmConn, asked: Instant, say: &Say) -> Infallible {
        loop {
            tokio::time::sleep(SAY_EVERY).await;
            say(&format!("waiting for {}, {} s: {}", self.host, asked.elapsed().as_secs(), self.why_waiting(conn)));
        }
    }

    fn why_waiting(&self, conn: &WarmConn) -> String {
        match conn.sessions.counts().most {
            Some(most) => {
                let all = conn.inners.count(conn.sessions.counts().held);
                format!("all {all} sessions of the server are in use (MaxSessions {most})")
            }
            None => "the server has not opened the session yet".into(),
        }
    }
}

/// A refusal of the link in the words of an [`Upstream`].
fn refusal(why: link::Refused) -> Refused {
    let kind = match why.kind {
        link::Kind::Retry => Kind::Retry,
        link::Kind::Refused => Kind::Refused,
    };
    Refused::new(why.code, kind, why.text)
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// The word of the JSON contract for `kind`.
pub(super) fn word(kind: Kind) -> &'static str {
    match kind {
        Kind::Retry => "retry",
        Kind::Refused => "refused",
        Kind::Usage => "usage",
    }
}

impl Upstream for Pool {
    fn session(&self, say: Say) -> BoxFuture<'_, Result<Lease, Refused>> {
        Box::pin(self.lease(None, say))
    }

    fn direct(&self, to: (String, u32), from: (String, u32)) -> BoxFuture<'_, Result<Lease, Refused>> {
        let shown = podssh_ws::dial::authority(&to.0, to.1 as u16);
        Box::pin(async move {
            let opened = self
                .stream(shown.clone(), |ssh| {
                    let (to, from) = (to.clone(), from.clone());
                    Box::pin(async move { ssh.channel_open_direct_tcpip(to.0, to.1, from.0, from.1).await })
                })
                .await;
            let here = to.0 == "localhost" || to.0 == "::1" || to.0.starts_with("127.");
            match (opened, self.tunnels.get().and_then(Weak::upgrade)) {
                (Err(refused), Some(tunnels)) if refused.code == "forward_refused" && here => {
                    self.by_helper(&tunnels, shown, to, from).await
                }
                (opened, _) => opened,
            }
        })
    }

    fn direct_path(&self, path: String) -> BoxFuture<'_, Result<Lease, Refused>> {
        let shown = podssh_ws::text::one_line(&path);
        Box::pin(self.stream(shown, move |ssh| {
            let path = path.clone();
            Box::pin(async move { ssh.channel_open_direct_streamlocal(path).await })
        }))
    }

    fn listen(&self, address: String, port: u32, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        Box::pin(self.lent(At::Port(address, port), sink))
    }

    fn listen_path(&self, path: String, sink: Sink) -> BoxFuture<'_, Result<Listening, Refused>> {
        Box::pin(self.lent(At::Path(path), sink))
    }
}

type Opening = BoxFuture<'static, Result<Channel<Msg>, russh::Error>>;

impl Pool {
    async fn lent(&self, at: At, sink: Sink) -> Result<Listening, Refused> {
        self.log.verbose(&format!("mux: a client asked the far side to listen on {at}"));
        self.gate.check()?;
        match self.tunnels.get().and_then(Weak::upgrade) {
            Some(tunnels) => tunnels.lend(at, sink).await,
            None => Err(Refused::new("not_running", Kind::Retry, "the mux is ending")),
        }
    }

    /// A stream to the machine's own loopback through the helper, where the
    /// server forbids each.
    async fn by_helper(
        &self,
        tunnels: &Tunnels,
        shown: String,
        to: (String, u32),
        from: (String, u32),
    ) -> Result<Lease, Refused> {
        let conn = self.current(None, Arc::new(|_| {})).await?;
        let place = Stream { _work: conn.work(), conn: conn.clone(), gate: self.gate.clone() };
        let helper = conn.side.helper(tunnels.marks()).await?;
        self.gate.check()?;
        let opening = helper.handle().channel_open_direct_tcpip(to.0.as_str(), to.1, from.0.as_str(), from.1);
        let (opened, said) = podssh_ssh::refusal::open(opening).await;
        opened.map(|channel| Lease::new(channel, place)).map_err(|e| {
            let text = format!("{shown}: {}", podssh_ssh::refusal::describe(&e, said.as_deref()));
            let open = if let russh::Error::ChannelOpenFailure(reason) = e { Some(reason) } else { None };
            Refused { open, ..Refused::new("forward_target_down", Kind::Retry, text) }
        })
    }

    /// A stream to `shown`, which `open` opens on the connection that serves:
    /// on the next one where that broke before the server answered.
    async fn stream(&self, shown: String, open: impl Fn(Ssh) -> Opening + Send + Sync) -> Result<Lease, Refused> {
        loop {
            let conn = self.current(None, Arc::new(|_| {})).await?;
            let place = Stream { _work: conn.work(), conn: conn.clone(), gate: self.gate.clone() };
            let opened = tokio::time::timeout(DIRECT_LIMIT, podssh_ssh::refusal::open(open(conn.ssh.clone()))).await;
            let (e, said) = match opened {
                Ok((Ok(channel), _)) => return Ok(Lease::new(channel, place)),
                Ok((Err(e), said)) => (e, said),
                Err(_) => {
                    let text = format!("{shown}: no answer from the server within {} s", DIRECT_LIMIT.as_secs());
                    return Err(Refused::new("forward_target_down", Kind::Retry, text));
                }
            };
            let text = format!("{shown}: {}", podssh_ssh::refusal::describe(&e, said.as_deref()));
            let russh::Error::ChannelOpenFailure(reason) = e else {
                self.left(&conn, text).await?;
                continue;
            };
            let (code, kind) = match reason {
                russh::ChannelOpenFailure::AdministrativelyProhibited => ("forward_refused", Kind::Refused),
                _ => ("forward_target_down", Kind::Retry),
            };
            return Err(Refused { open: Some(reason), ..Refused::new(code, kind, text) });
        }
    }
}

/// Give up a session whose client went: what `runs` on it ends, then its
/// place is free. A command that heeds no signal still counts at the server,
/// which refuses the next one then: that one is asked again.
pub(super) fn leave(
    writer: russh::ChannelWriteHalf<Msg>,
    mut reader: russh::ChannelReadHalf,
    place: Box<dyn upstream::Place>,
    runs: Runs,
) {
    tokio::spawn(async move {
        hang_up(&writer, &mut reader, runs).await;
        drop(place);
    });
}
