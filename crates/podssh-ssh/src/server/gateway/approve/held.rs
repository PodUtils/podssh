//! The sessions of a login that waits for its operator (T-1087). The login
//! was let in with no upstream; each session channel opens here, and its
//! pty and env requests are held and answered yes. At its first `shell`,
//! `exec` or `subsystem`, a task of its own says the URL on its stderr and
//! waits for the connection's one waiter, which asks the service and, on a
//! grant, logs in upstream once for each channel. Then the channel's twin
//! opens upstream, the held requests go there in their order, the start
//! request last, and the pump carries the channel as for any other login;
//! the client's bytes read while it waited go first. A refusal, or the end
//! of the channel's hold, says why, gives exit status 255 and closes.
//!
//! While it waits, the task reads the client's channel beside each write,
//! as each pump does (T-923): its data and EOF are kept for the upstream,
//! within the window that the client was given, and a window change moves
//! the pty that is replayed.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::server::{Handle, Msg};
use russh::{client, Channel, ChannelMsg, ChannelReadHalf, ChannelWriteHalf, Pty};
use tokio::sync::watch;
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::service::{self, Refusal, Waited};
use super::{Approval, Decision};
use crate::server::audit::Decisions;
use crate::server::gateway::handler::Up;
use crate::server::gateway::{pump, upstream};
use crate::server::live::Conn;
use crate::server::Settings;

/// The longest that a channel's twin may take to open, and a request's
/// reply.
const OPEN_LIMIT: Duration = Duration::from_secs(20);

/// The most bytes of the client kept while it waits: more than the window
/// that it was given.
const EARLY_MOST: usize = 1 << 20;

/// A pty request, held.
#[derive(Debug, Clone)]
pub struct PtyAsk {
    pub term: String,
    pub size: (u32, u32, u32, u32),
    pub modes: Vec<(Pty, u32)>,
}

/// The request that starts a session.
#[derive(Debug, Clone)]
pub enum Begin {
    Shell,
    Exec(Vec<u8>),
    Subsystem(String),
}

impl Begin {
    pub(crate) fn word(&self) -> &'static str {
        match self {
            Begin::Shell => "shell",
            Begin::Exec(_) => "exec",
            Begin::Subsystem(_) => "subsystem",
        }
    }
}

/// A session channel of a pending login, before and after its start.
#[derive(Default)]
pub struct Held {
    /// The channel, until its start takes it.
    pub channel: Option<Channel<Msg>>,
    pub pty: Option<PtyAsk>,
    pub env: Vec<(String, String)>,
    pub task: Option<AbortHandle>,
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Where the connection's approval is.
#[derive(Clone)]
pub enum Phase {
    /// No one waits.
    Idle,
    Waiting,
    /// Granted, and logged in upstream.
    Ready(Up),
    /// A refusal for this wait; a later start asks again.
    Ended(Refusal),
    /// A refusal for the connection: denied, unknown or expired.
    Over(Refusal),
}

/// What a pending login waits on, shared by its channels.
pub struct Shared {
    pub phase: watch::Sender<Phase>,
    until: Mutex<Instant>,
    /// The waiter, and the watch of the upstream's end, ended with the
    /// connection.
    pub tasks: Mutex<Vec<AbortHandle>>,
}

impl Default for Shared {
    fn default() -> Shared {
        Shared { phase: watch::channel(Phase::Idle).0, until: Mutex::new(Instant::now()), tasks: Mutex::default() }
    }
}

impl Shared {
    fn until(&self) -> Instant {
        *self.until.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The upstream, once granted.
    pub fn ready(&self) -> Option<Up> {
        match &*self.phase.borrow() {
            Phase::Ready(up) => Some(up.clone()),
            _ => None,
        }
    }

    fn keep(&self, task: AbortHandle) {
        self.tasks.lock().unwrap_or_else(|p| p.into_inner()).push(task);
    }

    /// End each task of the connection.
    pub fn end(&self) {
        for task in self.tasks.lock().unwrap_or_else(|p| p.into_inner()).drain(..) {
            task.abort();
        }
    }
}

/// A pending login's request, and who waits.
#[derive(Clone)]
pub struct Waiter {
    pub approval: Arc<Approval>,
    pub shared: Arc<Shared>,
    pub request: String,
    pub user: String,
    /// The key's fingerprint, or `none`.
    pub who: String,
    pub target: Option<String>,
    pub conn: Conn,
    pub settings: Arc<Settings>,
    pub decisions: Decisions,
}

impl Waiter {
    /// Wait until `until` at least: the waiter starts where none runs, and
    /// one that runs waits that long.
    pub fn begin(&self, until: Instant) {
        {
            let mut at = self.shared.until.lock().unwrap_or_else(|p| p.into_inner());
            *at = (*at).max(until);
        }
        let idle = matches!(*self.shared.phase.borrow(), Phase::Idle | Phase::Ended(_));
        if idle {
            self.shared.phase.send_replace(Phase::Waiting);
            let task = tokio::spawn(self.clone().run());
            self.shared.keep(task.abort_handle());
        }
    }

    async fn run(self) {
        let shared = self.shared.clone();
        let until = move || shared.until();
        let said = |line: String| self.settings.say(&format!("key {}: {line}", self.who));
        let phase = match service::wait(&*self.approval.service, &self.request, &until).await {
            Ok(Waited::Decided(Decision::Granted(grant))) => match grant.route(&self.approval) {
                Ok(route) => {
                    let route = Arc::new(route);
                    match upstream::log_in(&route, &self.user, &self.who).await {
                        Ok(up) => {
                            said(format!("approved: logged in to {} at {}:{}", route.pattern, route.host, route.port));
                            self.decisions
                                .line("approved", &[("key", Some(&self.who)), ("target", Some(&route.pattern))]);
                            let (conn, mut gone) = (self.conn.clone(), up.gone);
                            let watch = tokio::spawn(async move {
                                while gone.changed().await.is_ok() {}
                                let _ = conn.end("podssh serve: the upstream closed the connection".into());
                            });
                            self.shared.keep(watch.abort_handle());
                            Phase::Ready(Up { handle: Arc::new(up.handle), route, back: up.back })
                        }
                        Err(why) => {
                            said(format!("approved, and the upstream refused: {why}"));
                            self.decisions.line("failed", &[("key", Some(&self.who)), ("why", Some(&why))]);
                            Phase::Ended(Refusal::Upstream)
                        }
                    }
                }
                Err(why) => {
                    said(format!("approved, and refused: {why}"));
                    self.decisions.line("refused", &[("key", Some(&self.who)), ("why", Some(&why))]);
                    Phase::Over(Refusal::Unknown("the machine's address is not one that this gateway reaches".into()))
                }
            },
            Ok(Waited::Decided(decided)) => {
                let refusal = Refusal::of(&decided).unwrap_or(Refusal::Failed);
                said(format!("the approval service said {}", decided.word()));
                self.decisions.line(decided.word(), &[("key", Some(&self.who)), ("target", self.target.as_deref())]);
                Phase::Over(refusal)
            }
            Ok(Waited::Held) => Phase::Ended(Refusal::Held(Duration::ZERO)),
            Err(why) => {
                said(format!("the approval service failed: {why}"));
                self.decisions.line("failed", &[("key", Some(&self.who)), ("why", Some(&why))]);
                Phase::Ended(Refusal::Failed)
            }
        };
        self.shared.phase.send_replace(phase);
    }
}

/// One channel's start while its login waits.
pub struct Start {
    pub down: Channel<Msg>,
    pub handle: Handle,
    pub pty: Option<PtyAsk>,
    pub env: Vec<(String, String)>,
    pub begin: Begin,
    pub hold: Duration,
    /// The lines that say the URL; none once the login was approved.
    pub message: Vec<String>,
    pub label: String,
    pub phase: watch::Receiver<Phase>,
}

/// The client's messages read while the channel waits.
pub(crate) struct Early {
    pub(crate) msgs: Vec<ChannelMsg>,
    bytes: usize,
    pub(crate) pty: Option<PtyAsk>,
}

impl Early {
    pub(crate) fn new(pty: Option<PtyAsk>) -> Early {
        Early { msgs: Vec::new(), bytes: 0, pty }
    }

    fn room(&self) -> bool {
        self.bytes < EARLY_MOST
    }

    /// Keep `msg`; false once the client closed the channel.
    pub(crate) fn take(&mut self, msg: Option<ChannelMsg>) -> bool {
        match msg {
            None | Some(ChannelMsg::Close) => return false,
            Some(ChannelMsg::Data { data }) => {
                self.bytes += data.len();
                self.msgs.push(ChannelMsg::Data { data });
            }
            Some(msg @ (ChannelMsg::Eof | ChannelMsg::Signal { .. } | ChannelMsg::Break { .. })) => self.msgs.push(msg),
            Some(ChannelMsg::WindowChange { col_width, row_height, pix_width, pix_height }) => {
                if let Some(pty) = self.pty.as_mut() {
                    pty.size = (col_width, row_height, pix_width, pix_height);
                }
            }
            Some(_) => {}
        }
        true
    }
}

/// `op`, a write to the client's channel, while its messages are read into
/// `early`; None once the client closed it.
pub(crate) async fn beside<F: std::future::Future>(
    op: F,
    read: &mut ChannelReadHalf,
    early: &mut Early,
) -> Option<F::Output> {
    tokio::pin!(op);
    loop {
        tokio::select! {
            biased;
            out = &mut op => return Some(out),
            msg = read.wait(), if early.room() => if !early.take(msg) { return None },
        }
    }
}

/// The client's channel, split: its messages, and its writes.
struct Down {
    read: ChannelReadHalf,
    write: ChannelWriteHalf<Msg>,
    early: Early,
    end: &'static str,
}

impl Down {
    /// Say `text` on the channel's stderr; None once the client closed it.
    async fn say(&mut self, text: String) -> Option<()> {
        beside(self.write.extended_data_bytes(1, text.into_bytes()), &mut self.read, &mut self.early).await?.ok()
    }

    /// Say `line`, then exit status 255, EOF and close.
    async fn close_with(&mut self, line: &str) -> Option<()> {
        self.say(format!("{line}{}", self.end)).await?;
        beside(self.write.exit_status(255), &mut self.read, &mut self.early).await?.ok()?;
        beside(self.write.eof(), &mut self.read, &mut self.early).await?.ok()?;
        beside(self.write.close(), &mut self.read, &mut self.early).await?.ok()
    }

    /// Say why the channel waited in vain, and close it. The waiter's own
    /// end of a hold names this channel's hold.
    async fn refuse(&mut self, label: &str, why: Refusal, hold: Duration) {
        let why = match why {
            Refusal::Held(_) => Refusal::Held(hold),
            other => other,
        };
        let _ = self.close_with(&service::refused(label, &why)).await;
    }
}

/// Run one channel's start: the URL, the wait, then the upstream or the
/// refusal.
pub async fn run(start: Start) {
    let Start { down, handle, pty, env, begin, hold, message, label, mut phase } = start;
    let end = if pty.is_some() { "\r\n" } else { "\n" };
    let (read, write) = down.split();
    let mut down = Down { read, write, early: Early::new(pty), end };
    if !message.is_empty() {
        let text: String = message.iter().map(|line| format!("{line}{end}")).collect();
        if down.say(text).await.is_none() {
            return;
        }
    }
    let deadline = Instant::now() + hold;
    let up = loop {
        let now = phase.borrow_and_update().clone();
        match now {
            Phase::Ready(up) => break up,
            Phase::Over(why) | Phase::Ended(why) => return down.refuse(&label, why, hold).await,
            Phase::Idle | Phase::Waiting => {}
        }
        tokio::select! {
            changed = phase.changed() => if changed.is_err() { return },
            () = tokio::time::sleep_until(deadline) => return down.refuse(&label, Refusal::Held(hold), hold).await,
            msg = down.read.wait(), if down.early.room() => if !down.early.take(msg) { return },
        }
    };
    let mut twin = match tokio::time::timeout(OPEN_LIMIT, up.handle.channel_open_session()).await {
        Ok(Ok(twin)) => twin,
        _ => return down.refuse(&label, Refusal::Upstream, hold).await,
    };
    match replay(&mut twin, down.early.pty.as_ref(), &env, &begin).await {
        Ok(()) => pump::session_after((down.read, down.write), twin, handle, down.early.msgs),
        Err(why) => {
            let _ = twin.close().await;
            let _ = down.close_with(&format!("{label}: the machine {why}.")).await;
        }
    }
}

/// The held requests at the twin, each with its reply, then the start. A
/// pty or an env that the upstream refuses goes on without it, as a client
/// that asked for it would; a refused start ends the channel.
async fn replay(
    twin: &mut Channel<client::Msg>,
    pty: Option<&PtyAsk>,
    env: &[(String, String)],
    begin: &Begin,
) -> Result<(), String> {
    if let Some(pty) = pty {
        let (cols, rows, pw, ph) = pty.size;
        let sent = twin.request_pty(true, &pty.term, cols, rows, pw, ph, &pty.modes).await;
        reply(twin, sent, "pty").await?;
    }
    for (name, value) in env {
        let sent = twin.set_env(true, name.as_str(), value.as_str()).await;
        reply(twin, sent, "env").await?;
    }
    let sent = match begin {
        Begin::Shell => twin.request_shell(true).await,
        Begin::Exec(command) => twin.exec(true, command.clone()).await,
        Begin::Subsystem(name) => twin.request_subsystem(true, name.as_str()).await,
    };
    match reply(twin, sent, begin.word()).await? {
        true => Ok(()),
        false => Err(format!("refused the {} request", begin.word())),
    }
}

/// The twin's reply to the request whose sending gave `sent`, read before
/// its pump starts: nothing else comes before a session starts.
async fn reply(twin: &mut Channel<client::Msg>, sent: Result<(), russh::Error>, what: &str) -> Result<bool, String> {
    sent.map_err(|_| format!("closed its session before the {what} request"))?;
    let read = async {
        loop {
            match twin.wait().await {
                Some(ChannelMsg::Success) => return Ok(true),
                Some(ChannelMsg::Failure) => return Ok(false),
                None | Some(ChannelMsg::Close) => return Err(format!("closed its session at the {what} request")),
                Some(_) => {}
            }
        }
    };
    match tokio::time::timeout(OPEN_LIMIT, read).await {
        Ok(answer) => answer,
        Err(_) => Err(format!("gave no reply to the {what} request within {} s", OPEN_LIMIT.as_secs())),
    }
}
