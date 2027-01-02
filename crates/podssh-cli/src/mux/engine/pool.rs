//! What the clients of a warm machine get: sessions, some open before they
//! are asked for ([`podssh_ssh::warm::sessions`]), and channels to other
//! hosts. The commands of `exec` and the SSH server on the local stream both
//! ask here ([`upstream::Upstream`]).
//!
//! The sessions belong to one connection ([`WarmConn`]). New work takes those
//! of the connection that the link gives, and waits where it gives none; what
//! got a session keeps its connection. Whoever waits for a session of a
//! connection that stopped to serve asks again at the next one, as nothing
//! was sent yet.

pub(super) mod answered;
mod streams;

use std::convert::Infallible;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::Duration;

use futures_util::future::BoxFuture;
use podssh_ssh::russh;
use podssh_ssh::russh::client::Msg;
use podssh_ssh::warm::hang_up::{hang_up, Runs};
use podssh_ssh::warm::sessions::{NotOpened, Open, Russh, Sessions};
use podssh_ssh::warm::upstream::{self, Kind, Lease, Refused, Say};
use podssh_ssh::{Connection, Log};
use tokio::time::Instant;

use self::answered::Commands;
use super::gate::Gate;
use super::inner::bulk::{beside, is_windows};
use super::inner::{Far, Inners};
use super::link::ssh::{SshConn, SshDialer, Work};
use super::link::{self, Away, Conn, DialFailed, Dialer, Link, Took, Toward};
use super::places::{Held, Stream};
use super::sent::Sent;
use super::tunnels::side::Side;
use super::tunnels::Tunnels;

/// How often a client that waits at the server's limit hears why.
const SAY_EVERY: Duration = Duration::from_secs(5);
/// How often the sessions are counted again while a client waits.
const GROW_EVERY: Duration = Duration::from_millis(250);
/// How long the link may take to see that a connection ended whose session
/// broke.
const MOVE_LIMIT: Duration = Duration::from_secs(2);
/// How long the clients that wait may take to hear that nothing goes out.
const GIVEN_UP: Duration = Duration::from_secs(1);
/// How often shutdown looks for waiters that have left.
const LOOK: Duration = Duration::from_millis(5);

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
    commands: Commands,
    /// More sessions of the same server, over connections inside this one.
    pub(super) inners: Inners,
    pub(super) side: Side,
    /// The server is Windows' own.
    pub(super) windows: bool,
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

    fn resumes(&self) -> bool {
        self.ssh.0.resumes()
    }

    fn away(&self) -> Option<Away> {
        self.ssh.0.away()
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

    fn dial(&self, way: usize, answer: Option<Duration>) -> BoxFuture<'_, Result<WarmConn, DialFailed>> {
        Box::pin(async move {
            let ssh = Ssh(Arc::new(self.ssh.dial(way, answer).await?));
            let (sessions, opener) = Sessions::new(Russh(ssh.clone()), self.ahead);
            tokio::spawn(opener);
            let inners = Inners::new(self.far.clone(), self.ahead);
            let side = Side::new(ssh.clone(), ssh.0.scope().listeners());
            let (worked, commands, windows) = (AtomicBool::new(false), Commands::default(), is_windows(&ssh.0));
            if windows {
                ssh.0.measure_uploads();
            }
            Ok(WarmConn { ssh, sessions, worked, commands, inners, side, windows })
        })
    }

    fn ways(&self) -> usize {
        self.ssh.ways()
    }

    fn keys(&self) -> u64 {
        self.ssh.keys()
    }

    fn toward(&self, way: usize) -> Toward {
        self.ssh.toward(way)
    }
}

pub(super) struct Pool {
    pub link: Arc<Link<Warmer>>,
    /// Refuses new work while the lock file is there.
    pub(super) gate: Arc<Gate>,
    known: Known,
    /// Clients that wait for a session.
    waiting: AtomicUsize,
    host: String,
    log: Arc<Log>,
    /// What went out, and the door in front of it.
    pub(super) sent: Arc<Sent>,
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
    pub(super) fn new(link: Link<Warmer>, host: &str, sent: Arc<Sent>, log: &Arc<Log>) -> Pool {
        let (known, waiting, tunnels) = (Known::default(), AtomicUsize::new(0), OnceLock::new());
        Pool {
            link: Arc::new(link),
            gate: Arc::new(Gate::for_owner(sent.retiring.clone(), sent.retired.clone())),
            known,
            waiting,
            host: host.to_string(),
            sent,
            log: log.clone(),
            tunnels,
        }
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

    /// Take no command and no stream any more, close the sessions that wait
    /// open, and give up each client that waits for one: nothing of it was
    /// sent. What runs goes on.
    pub(super) async fn shut(&self) {
        self.sent.shut();
        self.live().iter().for_each(|conn| conn.leave_ahead());
        let given_up = async {
            while self.waiting.load(Ordering::SeqCst) > 0 {
                tokio::time::sleep(LOOK).await;
            }
        };
        let _ = tokio::time::timeout(GIVEN_UP, given_up).await;
    }

    /// The connection for new work: none while the machine is locked, which
    /// ends the wait too, and no wish for a dial goes out then.
    pub(super) async fn current(&self, deadline: Option<Instant>, say: Say) -> Result<Arc<WarmConn>, Refused> {
        self.gate.check_async().await?;
        let conn = tokio::select! {
            biased;
            () = self.sent.until_shut() => return Err(self.ended()),
            why = self.gate.shuts() => return Err(why),
            got = self.connected(deadline, say) => got?,
        };
        self.gate.check_async().await.map(|()| conn)
    }

    /// The connection, locked or not: for what is no new work, such as the end
    /// of a tunnel.
    pub(super) async fn connected(&self, deadline: Option<Instant>, say: Say) -> Result<Arc<WarmConn>, Refused> {
        let conn = self.link.current(deadline, say).await.map_err(refusal)?;
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if !known.iter().any(|k| k.as_ptr() == Arc::as_ptr(&conn)) {
            known.retain(|k| k.strong_count() > 0);
            known.push(Arc::downgrade(&conn));
            if conn.windows {
                tokio::spawn(beside(Arc::downgrade(&conn), self.log.clone()));
            }
        }
        drop(known);
        Ok(conn)
    }

    /// Why nothing goes out any more.
    fn ended(&self) -> Refused {
        let text = format!("the mux of {} takes no command any more; nothing was sent", self.host);
        Refused::new("not_running", Kind::Refused, text)
    }

    /// A session for the command `id` that is not sent yet, waited for until
    /// `deadline`; `say` hears why it waits. Taking the lease admits the command.
    pub(super) async fn lease(
        &self,
        id: Option<String>,
        deadline: Option<Instant>,
        say: Say,
    ) -> Result<Lease, Refused> {
        self.gate.check_async().await?;
        tokio::select! {
            biased;
            () = self.sent.until_shut() => Err(self.ended()),
            why = self.gate.shuts() => Err(why),
            lease = self.leased(id, deadline, say) => lease,
        }
    }

    async fn leased(&self, id: Option<String>, deadline: Option<Instant>, say: Say) -> Result<Lease, Refused> {
        // Getting a connection can finish before a session on it opens.
        let _using = self.link.using();
        let _waits = Counted::in_(&self.waiting);
        let asked = Instant::now();
        loop {
            let conn = self.connected(deadline, say.clone()).await?;
            // Before it takes one: a client that finds a session open is
            // demand as well.
            conn.demand(self.waiting.load(Ordering::SeqCst), &self.log);
            let (command, alone) = conn.commands.enter();
            if !alone || conn.busy() > 0 {
                // A ping on this connection cannot be satisfied by output
                // from a different channel. No session is held while waiting.
                tokio::select! {
                    biased;
                    reply = conn.answer() => if reply.is_err() {
                        self.left(&conn, "the connection ended before the answer".into()).await?;
                        continue;
                    },
                    () = self.link.moved(&conn) => continue,
                    never = self.say_why(&conn, asked, &say) => match never {},
                    () = until(deadline) => {
                        let text = format!("{} has not answered before the command", self.host);
                        return Err(Refused::new("machine_silent", Kind::Retry, text));
                    }
                }
            }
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
                        let mut id = id;
                        // Before it goes out, and beside all that it waits for.
                        let written = self.sent.records.as_ref().map(|records| {
                            records.put(id.get_or_insert_with(|| format!("{:016x}", rand::random::<u64>())))
                        });
                        let held = Held {
                            written,
                            pending: None,
                            deadline,
                            _command: command,
                            _place: place,
                            _inner: inner,
                            conn,
                            gate: self.gate.clone(),
                            sent: self.sent.clone(),
                            id,
                            link: Arc::downgrade(&self.link),
                            receipt: None,
                        };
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

pub(super) async fn until(at: Option<Instant>) {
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
        if hang_up(&writer, &mut reader, runs).await {
            place.over();
        }
        drop(place);
    });
}
