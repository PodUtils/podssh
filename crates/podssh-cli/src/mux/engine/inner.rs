//! More sessions than the server takes on one connection (#457): further SSH
//! connections to the same server inside the first, with the same key and the
//! same pinned host key. They need no second way through a relay or a proxy.
//!
//! One is started a little before the sessions run out, and several at once
//! where many clients come together. The way in is a `direct-tcpip` channel
//! to the server's own address, which a session tells; where the server
//! forwards nothing, one session copies the bytes. After a busy time more
//! sessions stay open ahead as well. Two quiet minutes end all of this.

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use podssh_ssh::russh::client::Msg;
use podssh_ssh::russh::{self, Channel, ChannelMsg};
use podssh_ssh::warm::sessions::{NotOpened, Place, Russh, Sessions, AHEAD_MOST};
use podssh_ssh::Log;
use tokio::sync::watch;
use tokio::time::Instant;

use super::inner_way::{address_command, copy_command, server_address};
use super::link;
use super::pool::{Ssh, WarmConn};

/// Connections inside one at the most.
const MOST: usize = 4;
/// sshd's `MaxSessions` where nothing else is set, until a refusal shows it.
const PER_CONNECTION: usize = 10;
/// A further connection is started while this many sessions are still free.
const MARGIN: usize = 5;
/// After this long with no more than the usual demand all of it ends.
const QUIET: Duration = Duration::from_secs(120);
/// How long a further connection may take, and the pause after one that
/// failed.
const LOGIN_LIMIT: Duration = Duration::from_secs(60);
const PAUSE: Duration = Duration::from_secs(60);
/// The minutes after each further login in a row that the server refused:
/// the first connection can live on with a key that was taken back, and a
/// server bans the address that comes too often.
const REFUSED: [u64; 5] = [1, 2, 4, 8, 15];
/// How often a client looks again whose session waits for a login.
const LOOK: Duration = Duration::from_millis(100);
/// How long a command waits for a connection with no upload on it.
const ELSEWHERE: Duration = Duration::from_secs(1);

/// [`Far::forwards`], 0 until the first try.
const YES: u8 = 1;
const NO: u8 = 2;

/// What was learned of a machine, for each of its connections.
#[derive(Default)]
pub(super) struct Far {
    /// The server's own address. Who asks for it holds the lock meanwhile.
    address: tokio::sync::Mutex<Option<(IpAddr, u16)>>,
    /// The question for it had an answer, or none that helps.
    asked: AtomicBool,
    /// It was asked ahead of the first login: a login asks by itself.
    asking: AtomicBool,
    /// Whether the server forwards: with [`NO`] a session copies the bytes.
    forwards: AtomicU8,
    /// The failure that the log said last.
    said: Mutex<String>,
}

/// One connection inside another, and the session that carries it where the
/// server forwards nothing.
pub(super) struct Inner {
    ssh: Ssh,
    sessions: Sessions<Russh<Ssh>>,
    _carrier: Option<Carrier>,
}

/// The session that copies bytes: no work of a client. An inner connection
/// that it is of lives as long as it.
struct Carrier {
    _place: Place<Russh<Ssh>>,
    _inner: Option<Arc<Inner>>,
    count: Option<Arc<AtomicUsize>>,
}

impl Drop for Carrier {
    fn drop(&mut self) {
        if let Some(count) = &self.count {
            count.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// A session of an inner connection, given out: work of the outer one. The
/// inner connection lives as long as it.
pub(super) struct Used {
    inner: Arc<Inner>,
    count: Arc<AtomicUsize>,
}

impl Drop for Used {
    fn drop(&mut self) {
        self.count.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct List {
    up: Vec<Arc<Inner>>,
    /// Logins under way.
    growing: usize,
    not_before: Option<Instant>,
    /// Logins that the server refused in a row.
    refused: usize,
    /// Sessions open ahead on each connection, raised by the demand.
    raised: usize,
    /// The last demand above the usual, while something waits to be undone.
    busy: Option<Instant>,
    over: bool,
}

/// The connections inside one.
pub(super) struct Inners {
    far: Arc<Far>,
    ahead: usize,
    list: Mutex<List>,
    /// Told when the list has one more.
    grown: watch::Sender<()>,
    /// Sessions given out by inner connections, and those that carry one.
    used: Arc<AtomicUsize>,
    carriers: Arc<AtomicUsize>,
}

impl Inners {
    pub(super) fn new(far: Arc<Far>, ahead: usize) -> Inners {
        let (list, grown) = (Mutex::default(), watch::channel(()).0);
        Inners { far, ahead, list, grown, used: Arc::default(), carriers: Arc::default() }
    }

    fn lock(&self) -> MutexGuard<'_, List> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn up(&self) -> Vec<Arc<Inner>> {
        self.lock().up.clone()
    }

    /// The sessions that clients have, with `outer` given out by the outer
    /// connection.
    pub(super) fn count(&self, outer: usize) -> usize {
        outer.saturating_sub(self.carriers.load(Ordering::SeqCst)) + self.used.load(Ordering::SeqCst)
    }

    /// The outer connection ended, and each inner one with it.
    pub(super) fn end(&self) {
        let up = {
            let mut list = self.lock();
            list.over = true;
            std::mem::take(&mut list.up)
        };
        up.iter().for_each(|inner| inner.sessions.end("the connection ended"));
    }

    /// The sessions of the outer connection, of `most`, that no client gets:
    /// one for the question of the address, and one for each login under way
    /// where the server forwards nothing. A burst of long commands would
    /// leave none, and all others would wait for their end.
    fn kept(&self, most: usize) -> usize {
        let growing = self.lock().growing;
        let kept = match self.far.forwards.load(Ordering::SeqCst) {
            NO => growing,
            YES if self.far.asked.load(Ordering::SeqCst) => 0,
            _ => usize::from(growing > 0 || !self.far.asked.load(Ordering::SeqCst)),
        };
        kept.min(most.saturating_sub(1))
    }

    /// No new work for `inner`; it ends with the last of what it has.
    fn leave(&self, inner: &Ssh) {
        self.lock().up.retain(|i| !Arc::ptr_eq(&i.ssh.0, &inner.0));
    }

    pub(super) fn takes(&self, used: &Used) -> bool {
        !used.inner.ssh.is_closed() && self.lock().up.iter().any(|inner| Arc::ptr_eq(inner, &used.inner))
    }

    fn of(&self, inner: Arc<Inner>) -> Used {
        self.used.fetch_add(1, Ordering::SeqCst);
        Used { inner, count: self.used.clone() }
    }
}

/// How many inner connections `demand` sessions need, where the server takes
/// `most` on each.
fn wanted(demand: usize, most: usize) -> usize {
    let most = most.max(1);
    // With few sessions a margin of five would start one for each command.
    let margin = MARGIN.min(most / 2);
    (demand + margin).saturating_sub(most).div_ceil(most).min(MOST)
}

type Got = (Channel<Msg>, Place<Russh<Ssh>>, Option<Used>);
/// The sessions of a connection, and that one where it is an inner one.
type Way<'a> = (&'a Sessions<Russh<Ssh>>, Option<&'a Arc<Inner>>);

impl WarmConn {
    /// Close the sessions that wait open, and open no more; those that were
    /// given out live on.
    pub(super) fn leave_ahead(&self) {
        const WHY: &str = "the mux takes no command any more";
        self.sessions.end(WHY);
        // An inner login already under way must not replenish the pool.
        let mut list = self.inners.lock();
        list.over = true;
        let up = list.up.clone();
        drop(list);
        up.iter().for_each(|inner| inner.sessions.end(WHY));
    }

    /// A session of the outer or of an inner connection: an open one at once,
    /// else the first that opens.
    pub(super) async fn session(&self) -> Result<Got, NotOpened> {
        let mut patient = true;
        loop {
            let mut grown = self.inners.grown.subscribe();
            let inners = self.inners.up();
            let outer = self.has_room().then_some((&self.sessions, None));
            let all = outer.into_iter().chain(inners.iter().map(|i| (&i.sessions, Some(i))));
            let mut ways: Vec<Way> = all.collect();
            // Beside an upload only where none is, while there is room.
            let bulk = self.bulk(&inners);
            let light = |inner: Option<&Arc<Inner>>| {
                !bulk[inner.map_or(0, |i| 1 + inners.iter().position(|other| Arc::ptr_eq(other, i)).unwrap_or(0))]
            };
            let free = |sessions: &Sessions<Russh<Ssh>>| {
                let counts = sessions.counts();
                counts.held + counts.waiting < counts.most.unwrap_or(PER_CONNECTION)
            };
            let chosen = patient && bulk.contains(&true) && ways.iter().any(|(s, i)| light(*i) && free(s));
            if chosen {
                ways.retain(|(sessions, inner)| light(*inner) && free(sessions));
            }
            for (sessions, inner) in &ways {
                if let Some((channel, place)) = sessions.spare() {
                    return Ok((channel, place, inner.map(|i| self.inners.of(i.clone()))));
                }
            }
            if ways.is_empty() {
                // Each end of a login tells it, and so does the first answer
                // about the forwards.
                let _ = tokio::time::timeout(LOOK, grown.changed()).await;
                continue;
            }
            let asked = ways.into_iter().map(|(s, inner)| Box::pin(async move { (s.get().await, inner) }));
            tokio::select! {
                biased;
                ((got, inner), ..) = futures_util::future::select_all(asked) => match (got, inner) {
                    (Ok((channel, place)), inner) => {
                        return Ok((channel, place, inner.map(|i| self.inners.of(i.clone()))));
                    }
                    (Err(e), None) => return Err(e),
                    (Err(_), Some(inner)) => self.inners.leave(&inner.ssh),
                },
                _ = grown.changed() => {}
                // One that stands still keeps nobody from the others.
                () = tokio::time::sleep(ELSEWHERE), if chosen => patient = false,
            }
        }
    }

    /// Whether a client may take one more session of the outer connection.
    fn has_room(&self) -> bool {
        let counts = self.sessions.counts();
        let most = counts.most.unwrap_or(PER_CONNECTION);
        let kept = self.inners.kept(most);
        kept == 0 || counts.held + counts.waiting < most - kept
    }

    /// `waiting` clients want a session now: start what they need.
    pub(super) fn demand(self: &Arc<Self>, waiting: usize, log: &Arc<Log>) {
        let counts = self.sessions.counts();
        let demand = self.inners.count(counts.held) + waiting;
        // Asked before the sessions run out, as the answer takes one.
        if demand > 1 && !self.inners.far.asking.swap(true, Ordering::SeqCst) {
            let conn = self.clone();
            tokio::spawn(async move {
                let _ = tokio::time::timeout(LOGIN_LIMIT, conn.address()).await;
            });
        }
        let bulk = self.beside_bulk();
        if demand <= self.inners.ahead.max(1) && bulk == 0 {
            return;
        }
        let (start, raised) = {
            let mut list = self.inners.lock();
            if list.over {
                return;
            }
            let now = Instant::now();
            let open = list.not_before.is_none_or(|at| at <= now);
            let have = list.up.len() + list.growing;
            let start = wanted(demand + bulk, counts.most.unwrap_or(PER_CONNECTION)).saturating_sub(have);
            // After a refusal one asks for all.
            let most = if list.refused > 0 { 1usize.saturating_sub(list.growing) } else { MOST };
            let start = if open { start.min(most) } else { 0 };
            list.growing += start;
            // With --ahead 0 nothing is opened that nobody asked for.
            let each = demand.div_ceil(1 + have + start).min(AHEAD_MOST);
            let raise = self.inners.ahead > 0 && each > list.raised.max(self.inners.ahead);
            if raise {
                list.raised = each;
            }
            if list.busy.replace(now).is_none() {
                tokio::spawn(calm(Arc::downgrade(self)));
            }
            (start, raise.then_some((each, list.up.clone())))
        };
        if let Some((each, inners)) = raised {
            self.sessions.set_ahead(each);
            inners.iter().for_each(|inner| inner.sessions.set_ahead(each));
        }
        for _ in 0..start {
            tokio::spawn(grow(self.clone(), log.clone()));
        }
    }

    /// The server's own address, asked once.
    async fn address(&self) -> Result<(IpAddr, u16), String> {
        let mut known = self.inners.far.address.lock().await;
        if let Some(address) = *known {
            return Ok(address);
        }
        let asked = self.ask_address().await;
        self.inners.far.asked.store(true, Ordering::SeqCst);
        self.inners.grown.send_replace(());
        let address = asked?;
        *known = Some(address);
        Ok(address)
    }

    async fn ask_address(&self) -> Result<(IpAddr, u16), String> {
        let (mut channel, _place) = self.sessions.get_first().await.map_err(|e| format!("no session: {e:?}"))?;
        channel.exec(true, address_command(self.windows)).await.map_err(|e| podssh_ssh::run::describe(&e))?;
        let mut said = Vec::new();
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::Data { data } if said.len() < 4096 => said.extend_from_slice(&data),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        server_address(&String::from_utf8_lossy(&said)).ok_or_else(|| "the server names no address of its own".into())
    }

    /// A session that carries a connection, before each client that waits: of
    /// the outer connection, or of an inner one where that is sooner.
    async fn carrier(&self) -> Result<(Channel<Msg>, Carrier), String> {
        let (got, inner) = loop {
            // One more inner connection is one more place to ask.
            let mut grown = self.inners.grown.subscribe();
            let inners = self.inners.up();
            let asked = std::iter::once((&self.sessions, None)).chain(inners.iter().map(|i| (&i.sessions, Some(i))));
            let asked = asked.map(|(sessions, inner)| Box::pin(async move { (sessions.get_first().await, inner) }));
            tokio::select! {
                biased;
                ((got, inner), ..) = futures_util::future::select_all(asked) => break (got, inner.cloned()),
                _ = grown.changed() => {}
            }
        };
        let (channel, place) = got.map_err(|e| format!("no session: {e:?}"))?;
        // One of the outer connection is no client's, and not counted as one.
        let count = inner.is_none().then(|| self.inners.carriers.clone());
        if let Some(count) = &count {
            count.fetch_add(1, Ordering::SeqCst);
        }
        Ok((channel, Carrier { _place: place, _inner: inner, count }))
    }

    /// One more connection to the server, over this one; `refused` is set
    /// where the server took no login.
    async fn inside(&self, refused: &AtomicBool) -> Result<Inner, String> {
        let far = &self.inners.far;
        let (ip, port) = self.address().await?;
        let mut carrier = None;
        if far.forwards.load(Ordering::SeqCst) != NO {
            let opening = self.ssh.channel_open_direct_tcpip(ip.to_string(), u32::from(port), "127.0.0.1", 0);
            match opening.await {
                Ok(channel) => {
                    far.forwards.store(YES, Ordering::SeqCst);
                    carrier = Some((channel, None));
                }
                Err(russh::Error::ChannelOpenFailure(_)) => far.forwards.store(NO, Ordering::SeqCst),
                Err(e) => return Err(podssh_ssh::run::describe(&e)),
            }
            self.inners.grown.send_replace(());
        }
        let (channel, held) = match carrier {
            Some(opened) => opened,
            None => {
                let (channel, held) = self.carrier().await?;
                channel.exec(true, copy_command(ip, port)?).await.map_err(|e| podssh_ssh::run::describe(&e))?;
                (channel, Some(held))
            }
        };
        let ssh = match self.ssh.0.inside(channel.into_stream()).await {
            Ok(ssh) => Ssh(Arc::new(ssh)),
            Err(e) => {
                // The machine may have another address by now.
                *far.address.lock().await = None;
                refused.store(e.kind == link::Kind::Refused, Ordering::SeqCst);
                return Err(e.text);
            }
        };
        if self.windows {
            ssh.0.measure_uploads();
        }
        let ahead = self.inners.lock().raised.max(self.inners.ahead);
        let (sessions, opener) = Sessions::new(Russh(ssh.clone()), ahead);
        tokio::spawn(opener);
        Ok(Inner { ssh, sessions, _carrier: held })
    }
}

/// Tells those that wait that a login ended, when it drops.
struct Told<'a>(&'a watch::Sender<()>);

impl Drop for Told<'_> {
    fn drop(&mut self) {
        self.0.send_replace(());
    }
}

/// Make one more connection inside `conn`, and watch it.
async fn grow(conn: Arc<WarmConn>, log: Arc<Log>) {
    let refused = AtomicBool::new(false);
    let made = tokio::time::timeout(LOGIN_LIMIT, conn.inside(&refused)).await;
    let told = Told(&conn.inners.grown);
    let made = made.unwrap_or_else(|_| Err(format!("it took longer than {} s", LOGIN_LIMIT.as_secs())));
    let ssh = {
        let mut list = conn.inners.lock();
        list.growing -= 1;
        match made {
            Ok(_) if list.over => return,
            Ok(inner) => {
                let ssh = inner.ssh.clone();
                list.refused = 0;
                list.up.push(Arc::new(inner));
                ssh
            }
            Err(why) => {
                let pause = if refused.load(Ordering::SeqCst) {
                    let minutes = REFUSED[list.refused.min(REFUSED.len() - 1)];
                    list.refused += 1;
                    PAUSE * u32::try_from(minutes).unwrap_or(1)
                } else {
                    PAUSE
                };
                list.not_before = Some(Instant::now() + pause);
                let mut said = conn.inners.far.said.lock().unwrap_or_else(PoisonError::into_inner);
                if !list.over && *said != why {
                    log.info(&format!("mux: no further connection for more sessions: {why}"));
                    *said = why;
                }
                return;
            }
        }
    };
    let outer = Arc::downgrade(&conn);
    drop(told);
    drop(conn);
    let gone = Arc::downgrade(&ssh.0);
    drop(ssh);
    watch_inner(outer, gone).await;
}

#[path = "inner_bulk.rs"]
pub(super) mod bulk;

#[path = "inner_watch.rs"]
mod watch_over;
use watch_over::{calm, watch_inner};

#[cfg(test)]
mod tests {
    use super::*;

    /// Enough connections a little before the sessions run out, never more
    /// than the most, and none for one command where the server takes few.
    #[test]
    fn the_demand_says_how_many_connections_are_wanted() {
        #[rustfmt::skip]
        let rows = [
            (1, 10, 0), (5, 10, 0), (6, 10, 1), (15, 10, 1), (16, 10, 2), (28, 10, 3), (40, 10, 4), (400, 10, 4),
            (1, 1, 0), (2, 1, 1), (3, 3, 1), (8, 3, 2), (2, 3, 0), (3, 0, 2),
        ];
        for (demand, most, want) in rows {
            assert_eq!(wanted(demand, most), want, "{demand} sessions, {most} on each");
        }
    }
}
