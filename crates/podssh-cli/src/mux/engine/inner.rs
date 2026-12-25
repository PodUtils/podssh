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
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use podssh_ssh::russh::client::Msg;
use podssh_ssh::russh::{self, Channel, ChannelMsg};
use podssh_ssh::warm::sessions::{NotOpened, Place, Russh, Sessions, AHEAD_MOST};
use podssh_ssh::Log;
use tokio::sync::watch;
use tokio::time::Instant;

use super::link::ssh::SshConn;
use super::link::Conn;
use super::pool::{Ssh, WarmConn};
use crate::cp::byexec;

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
/// How often an inner connection is asked, and how long it may take: the
/// server's process of one can stand still alone.
const ASK_EVERY: Duration = Duration::from_secs(10);
const ASK_LIMIT: Duration = Duration::from_secs(5);

/// What the session that copies bytes runs: the host, the port, the host as
/// socat writes it, and the program of python.
const COPY: &str = "if command -v socat >/dev/null 2>&1; then exec socat - \"TCP:$3:$2\"; fi; \
                    if command -v python3 >/dev/null 2>&1; then exec python3 -c \"$4\" \"$1\" \"$2\"; fi; \
                    if command -v nc >/dev/null 2>&1; then exec nc \"$1\" \"$2\"; fi; \
                    exec bash -c \"exec 3<>/dev/tcp/$1/$2; cat <&3 & exec cat >&3\"";
/// In one line, as a login shell may take no line break in a word.
const PYTHON: &str = r#"exec("import socket,sys,os,threading\ns=socket.create_connection((sys.argv[1],int(sys.argv[2])))\ndef up():\n while 1:\n  d=os.read(0,65536)\n  if not d: break\n  s.sendall(d)\n s.shutdown(1)\nthreading.Thread(target=up,daemon=True).start()\nwhile 1:\n d=s.recv(65536)\n if not d: break\n sys.stdout.buffer.write(d)\n sys.stdout.buffer.flush()\n")"#;

/// What was learned of a machine, for each of its connections.
#[derive(Default)]
pub(super) struct Far {
    /// The server's own address. Who asks for it holds the lock meanwhile.
    address: tokio::sync::Mutex<Option<(IpAddr, u16)>>,
    /// The server forwards nothing: a session copies the bytes.
    copies: AtomicBool,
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

/// The session of the outer connection that copies bytes: no work of a
/// client.
struct Carrier {
    _place: Place<Russh<Ssh>>,
    count: Arc<AtomicUsize>,
}

impl Drop for Carrier {
    fn drop(&mut self) {
        self.count.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A session of an inner connection, given out: work of the outer one. The
/// inner connection lives as long as it.
pub(super) struct Used {
    _inner: Arc<Inner>,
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

    /// No new work for `inner`; it ends with the last of what it has.
    fn leave(&self, inner: &Ssh) {
        self.lock().up.retain(|i| !Arc::ptr_eq(&i.ssh.0, &inner.0));
    }

    fn of(&self, inner: Arc<Inner>) -> Used {
        self.used.fetch_add(1, Ordering::SeqCst);
        Used { _inner: inner, count: self.used.clone() }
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

impl WarmConn {
    /// A session of the outer or of an inner connection: an open one at once,
    /// else the first that opens.
    pub(super) async fn session(&self) -> Result<Got, NotOpened> {
        loop {
            let mut grown = self.inners.grown.subscribe();
            let inners = self.inners.up();
            if let Some((channel, place)) = self.sessions.spare() {
                return Ok((channel, place, None));
            }
            for inner in &inners {
                if let Some((channel, place)) = inner.sessions.spare() {
                    return Ok((channel, place, Some(self.inners.of(inner.clone()))));
                }
            }
            let asked = std::iter::once((&self.sessions, None)).chain(inners.iter().map(|i| (&i.sessions, Some(i))));
            let asked = asked.map(|(sessions, inner)| Box::pin(async move { (sessions.get().await, inner) }));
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
            }
        }
    }

    /// `waiting` clients want a session now: start what they need.
    pub(super) fn demand(self: &Arc<Self>, waiting: usize, log: &Arc<Log>) {
        let counts = self.sessions.counts();
        let demand = self.inners.count(counts.held) + waiting;
        // Asked before the sessions run out, as the answer takes one.
        if demand > 1 {
            let conn = self.clone();
            if let Ok(address) = self.inners.far.address.try_lock() {
                if address.is_none() {
                    drop(address);
                    tokio::spawn(async move {
                        let _ = tokio::time::timeout(LOGIN_LIMIT, conn.address()).await;
                    });
                }
            }
        }
        if demand <= self.inners.ahead.max(1) {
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
            let start = wanted(demand, counts.most.unwrap_or(PER_CONNECTION)).saturating_sub(have);
            let start = if open { start } else { 0 };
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
        let (mut channel, _place) = self.sessions.get().await.map_err(|e| format!("no session: {e:?}"))?;
        channel.exec(true, "echo $SSH_CONNECTION").await.map_err(|e| podssh_ssh::run::describe(&e))?;
        let mut said = Vec::new();
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::Data { data } if said.len() < 4096 => said.extend_from_slice(&data),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        let address = server_address(&String::from_utf8_lossy(&said)).ok_or("the server names no address of its own")?;
        *known = Some(address);
        Ok(address)
    }

    /// One more connection to the server, over this one.
    async fn inside(&self) -> Result<Inner, String> {
        let far = &self.inners.far;
        let (ip, port) = self.address().await?;
        let mut carrier = None;
        if !far.copies.load(Ordering::SeqCst) {
            let opening = self.ssh.channel_open_direct_tcpip(ip.to_string(), u32::from(port), "127.0.0.1", 0);
            match opening.await {
                Ok(channel) => carrier = Some((channel, None)),
                Err(russh::Error::ChannelOpenFailure(_)) => far.copies.store(true, Ordering::SeqCst),
                Err(e) => return Err(podssh_ssh::run::describe(&e)),
            }
        }
        let (channel, held) = match carrier {
            Some(opened) => opened,
            None => {
                let (channel, place) = self.sessions.get().await.map_err(|e| format!("no session: {e:?}"))?;
                self.inners.carriers.fetch_add(1, Ordering::SeqCst);
                let held = Carrier { _place: place, count: self.inners.carriers.clone() };
                channel.exec(true, copy_command(ip, port)?).await.map_err(|e| podssh_ssh::run::describe(&e))?;
                (channel, Some(held))
            }
        };
        let ssh = match self.ssh.0.inside(channel.into_stream()).await {
            Ok(ssh) => Ssh(Arc::new(ssh)),
            Err(e) => {
                // The machine may have another address by now.
                *far.address.lock().await = None;
                return Err(e.text);
            }
        };
        let ahead = self.inners.lock().raised.max(self.inners.ahead);
        let (sessions, opener) = Sessions::new(Russh(ssh.clone()), ahead);
        tokio::spawn(opener);
        Ok(Inner { ssh, sessions, _carrier: held })
    }
}

/// The third and fourth word of `$SSH_CONNECTION`, in the last line that has
/// them: a login script may print more.
fn server_address(said: &str) -> Option<(IpAddr, u16)> {
    said.lines().rev().find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [_, _, ip, port] = words[..] else { return None };
        Some((ip.split('%').next()?.parse().ok()?, port.parse().ok()?))
    })
}

fn copy_command(ip: IpAddr, port: u16) -> Result<String, String> {
    let (host, port) = (ip.to_string(), port.to_string());
    let bracketed = if ip.is_ipv6() { format!("[{host}]") } else { host.clone() };
    byexec::command(COPY, &[&host, &port, &bracketed, PYTHON])
}

/// Make one more connection inside `conn`, and watch it.
async fn grow(conn: Arc<WarmConn>, log: Arc<Log>) {
    let made = tokio::time::timeout(LOGIN_LIMIT, conn.inside()).await;
    let made = made.unwrap_or_else(|_| Err(format!("it took longer than {} s", LOGIN_LIMIT.as_secs())));
    let ssh = {
        let mut list = conn.inners.lock();
        list.growing -= 1;
        match made {
            Ok(_) if list.over => return,
            Ok(inner) => {
                let ssh = inner.ssh.clone();
                list.up.push(Arc::new(inner));
                ssh
            }
            Err(why) => {
                list.not_before = Some(Instant::now() + PAUSE);
                let mut said = conn.inners.far.said.lock().unwrap_or_else(PoisonError::into_inner);
                if !list.over && *said != why {
                    log.info(&format!("mux: no further connection for more sessions: {why}"));
                    *said = why;
                }
                return;
            }
        }
    };
    conn.inners.grown.send_replace(());
    let outer = Arc::downgrade(&conn);
    drop(conn);
    let gone = Arc::downgrade(&ssh.0);
    drop(ssh);
    watch_inner(outer, gone).await;
}

/// Until the inner connection ends, or answers no more: no new work then.
async fn watch_inner(outer: Weak<WarmConn>, inner: Weak<SshConn>) {
    loop {
        let Some(ssh) = inner.upgrade() else { return };
        let answers = tokio::select! {
            _ = ssh.closed() => false,
            answer = tokio::time::timeout(ASK_LIMIT, ssh.probe()) => matches!(answer, Ok(Ok(_))),
        };
        if !answers {
            if let Some(outer) = outer.upgrade() {
                outer.inners.leave(&Ssh(ssh));
            }
            return;
        }
        drop(ssh);
        tokio::time::sleep(ASK_EVERY).await;
    }
}

/// After the busy time: the usual number of sessions ahead, and no inner
/// connection that nobody uses.
async fn calm(conn: Weak<WarmConn>) {
    loop {
        let at = {
            let Some(conn) = conn.upgrade() else { return };
            let at = conn.inners.lock().busy.map(|at| at + QUIET);
            at.unwrap_or_else(Instant::now)
        };
        tokio::time::sleep_until(at).await;
        let Some(conn) = conn.upgrade() else { return };
        let ended = {
            let mut list = conn.inners.lock();
            if list.over {
                return;
            }
            if list.busy.is_some_and(|busy| Instant::now() < busy + QUIET) {
                continue;
            }
            let (ended, up) = std::mem::take(&mut list.up)
                .into_iter()
                .partition::<Vec<_>, _>(|inner| inner.sessions.end_unused("it was quiet for long"));
            list.raised = 0;
            // One with a command stays for one more quiet time.
            list.busy = (!up.is_empty()).then(Instant::now);
            list.up = up;
            let last = list.busy.is_none();
            (ended, last, list.up.clone())
        };
        let (ended, last, up) = ended;
        ended.iter().for_each(|inner| inner.ssh.0.end());
        conn.sessions.set_ahead(conn.inners.ahead);
        up.iter().for_each(|inner| inner.sessions.set_ahead(conn.inners.ahead));
        if last {
            return;
        }
    }
}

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

    #[test]
    fn the_address_is_read_from_the_last_line_that_has_one() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        assert_eq!(server_address("10.0.0.9 5022 10.0.0.1 22\n"), Some((ip("10.0.0.1"), 22)));
        assert_eq!(server_address("Welcome to this host now\nfe80::2%eth0 50 fe80::1%eth0 2222\r\n"), Some((ip("fe80::1"), 2222)));
        for none in ["", "\n", "This account is closed", "10.0.0.9 5022 10.0.0.1", "a b c d"] {
            assert_eq!(server_address(none), None, "{none:?}");
        }
    }

    #[test]
    fn the_command_that_copies_has_no_line_break_and_names_both_forms() {
        let command = copy_command("::1".parse().unwrap(), 2222).unwrap();
        assert!(!command.contains('\n') && command.contains("'::1' '2222' '[::1]'"), "{command}");
    }
}
