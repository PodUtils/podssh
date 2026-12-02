//! A session channel of `podssh serve` (T-108): what a client asked for on
//! it before its program starts (the environment), and the task that reads
//! the channel from its open to its close.
//!
//! russh gives each message of a channel to the kept `Channel`, and its
//! connection waits while 100 wait unread there: so a task reads each
//! channel at all times, from its open, and hands the bytes to the child's
//! stdin through a queue of its own, never waiting on the child itself.
//!
//! The channel's window opens as the child takes the bytes, not as they
//! arrive (T-118, podssh's patch of russh, `Handler::window_on_read`): the
//! feeder grants each chunk back once it is written, or once it is dropped
//! (a child that closed its stdin). So a client sends at most one window
//! ahead of the child, a child that reads nothing holds its own channel
//! alone, and the bytes that wait in serve for one channel are at most its
//! window. The window grows with the path (T-1083, [`super::window`]): each
//! byte that comes is counted as it comes, and a grant adds the growth that
//! the measured path asks for.

// Windows refuses each program (`podssh serve` is a Unix host's), so the
// parts that serve one are unused there.
#![cfg_attr(not(unix), allow(dead_code))]

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use russh::server::{Handle, Msg};
use russh::{Channel, ChannelId, ChannelMsg, ChannelReadHalf, ChannelWriteHalf};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot, watch};

/// The client's messages that wait for the child's stdin: with russh's
/// packets of 32 KiB, 20 MiB, so that a client that keeps to a window grown
/// to its cap (16 MiB, T-1083) never fills it, and russh's loop never waits
/// on one channel (T-118). The bytes in it are at most the window; tokio
/// takes the room of a slot only as a message fills it.
pub const INPUT_QUEUE: usize = 640;

/// What the client may send before its program starts, kept for it.
pub const EARLY_INPUT: usize = 1 << 20;

/// Where the client's data goes: the child's stdin, a pty's master, or the
/// SFTP server's input (T-112).
pub(super) type Input = Box<dyn AsyncWrite + Send + Unpin>;

/// What a channel asks to run: a command (`exec`), or the login shell
/// (`shell`).
pub(super) enum Program<'a> {
    Command(&'a [u8]),
    Login,
}

/// One open session channel.
pub(super) struct Open {
    /// Its writing half, until a program takes it.
    pub(super) write: Option<ChannelWriteHalf<Msg>>,
    /// The connection's handle, for `exit-signal`, which the channel's half
    /// does not send. Both go through one queue, so their order holds.
    pub(super) handle: Handle,
    /// Where the child's input goes to the reading task.
    stdin: Option<oneshot::Sender<Input>>,
    /// The `env` requests taken, in order.
    pub(super) env: Vec<(String, String)>,
    /// The child's process group, 0 while none runs.
    pub(super) group: Arc<AtomicI32>,
    /// True once the client closed the channel, or the connection ended.
    pub(super) closed: watch::Receiver<bool>,
    /// The pty granted by a `pty-req` (T-110), from then to the close.
    #[cfg(unix)]
    pub(super) pty: Option<super::pty_child::Granted>,
    /// A pty request granted with serve as the line discipline (T-111).
    #[cfg(unix)]
    pub(super) line: Option<super::line::LineGrant>,
    /// With `--share`, the table that the login shell's names go to, until
    /// a pty takes it (T-837).
    pub(super) offer: Option<super::share::Shares>,
    /// The owner's line that the shell's start tells once: its names.
    pub(super) told: Option<String>,
    /// This channel's seat at a shared shell: the owner's, or a name's.
    pub(super) seat: Option<Arc<super::share::Seat>>,
    /// A name's `pty-req`: the size that its seat starts with.
    pub(super) asked: Option<crate::terminal::Size>,
    /// What a login shell's start adds (T-119), until its child takes it.
    pub(super) extras: super::start::Extras,
    /// What it asked of the kept shells before its shell request (T-159).
    pub(super) keep: super::kept::Asked,
    /// Where its login shell is kept, until a pty takes it (T-159).
    pub(super) keeper: Option<super::kept::Keeper>,
    /// The kept shell that this channel has, and its generation then.
    pub(super) kept: Option<super::kept::Held>,
    /// The bytes each way and the program's end, for the audit log (T-116).
    pub(super) tally: Arc<super::audit::Tally>,
    /// The audit log's mark of the session that runs here: its drop, at
    /// the channel's close, writes the session's end.
    pub(super) mark: Option<super::audit::Session>,
    /// `env predict@podssh v1` was taken: the pty's output carries local
    /// echo's reports (T-160).
    pub(super) predict: bool,
    /// `env frames@podssh v2` (or `v1`) was taken: the pty's screen goes as
    /// frames, in place of its bytes (T-303).
    pub(super) frames: Option<Arc<super::frames::Shared>>,
}

impl Open {
    /// Split the channel, and start the task that reads it. `group` is the
    /// slot of the server's stop for this channel's child (T-117).
    pub(super) fn new(channel: Channel<Msg>, handle: Handle, group: Arc<AtomicI32>) -> Open {
        let window = Window::growing(handle.clone(), channel.id());
        let (read, write) = channel.split();
        let (stdin_tx, stdin_rx) = oneshot::channel();
        let (closed_tx, closed) = watch::channel(false);
        let tally = Arc::new(super::audit::Tally::default());
        tokio::spawn(read_channel(read, stdin_rx, closed_tx, window, tally.clone()));
        Open {
            write: Some(write),
            handle,
            stdin: Some(stdin_tx),
            env: Vec::new(),
            group,
            closed,
            #[cfg(unix)]
            pty: None,
            #[cfg(unix)]
            line: None,
            offer: None,
            told: None,
            seat: None,
            asked: None,
            extras: super::start::Extras::default(),
            keep: super::kept::Asked::default(),
            keeper: None,
            kept: None,
            tally,
            mark: None,
            predict: false,
            frames: None,
        }
    }

    /// Whether a program runs, or ran, on this channel: a channel runs one.
    pub(super) fn started(&self) -> bool {
        self.write.is_none()
    }

    /// Whether a pty was granted, the kernel's or serve's line discipline:
    /// the client's terminal is then raw, and a line ends with CR LF.
    pub(super) fn on_pty(&self) -> bool {
        #[cfg(unix)]
        {
            self.pty.is_some() || self.line.is_some()
        }
        #[cfg(not(unix))]
        {
            false
        }
    }

    /// Give the child's input to the reading task, with what came early.
    pub(super) fn give_stdin(&mut self, input: Input) {
        if let Some(to) = self.stdin.take() {
            let _ = to.send(input);
        }
    }

    /// Give the reading task where the channel's data goes, as for a child.
    pub(super) fn give_input(&mut self, input: Input) {
        self.give_stdin(input);
    }

    /// A `signal` request (RFC 4254, section 6.9): to the child's whole
    /// process group, as the child leads one of its own. A name that podssh
    /// does not know is passed over, as the request has no reply.
    pub(super) fn signal(&self, signal: &russh::Sig) {
        let group = self.group.load(Ordering::SeqCst);
        let Some(number) = crate::signals::number(signal) else { return };
        #[cfg(unix)]
        if group > 0 {
            // SAFETY: kill has no memory effect; a group that ended gives ESRCH.
            unsafe {
                libc::kill(-group, number);
            }
        }
        #[cfg(not(unix))]
        let _ = (group, number);
    }
}

/// A channel's window, opened by the bytes that its reader took (T-118),
/// and on a session channel grown with the path (T-1083).
#[derive(Clone)]
pub(super) struct Window {
    pub(super) handle: Handle,
    pub(super) id: ChannelId,
    /// What the channel measured, where its window grows; None keeps the
    /// start window.
    meter: Option<Arc<Mutex<super::window::Meter>>>,
}

impl Window {
    /// A window that keeps its start: a forward's, and the gateway's, whose
    /// bytes wait in russh's queue of 100 messages and no queue of serve's,
    /// so a larger window there would stop the connection behind a slow
    /// target (T-118).
    pub(super) fn fixed(handle: Handle, id: ChannelId) -> Window {
        Window { handle, id, meter: None }
    }

    /// A window that grows with the path, a session channel's: its bytes
    /// wait in a queue of [`INPUT_QUEUE`], which holds the window's cap.
    pub(super) fn growing(handle: Handle, id: ChannelId) -> Window {
        use super::window::{Meter, CAP, GROWTH, START};
        Window { handle, id, meter: Some(Arc::new(Mutex::new(Meter::new(START, CAP, &GROWTH)))) }
    }

    /// `bytes` of the client's data came now (data or extended data: both
    /// count against the window).
    pub(super) fn arrived(&self, bytes: usize) {
        if let Some(meter) = &self.meter {
            if let Ok(mut meter) = meter.lock() {
                meter.arrived(bytes, Instant::now());
            }
        }
    }

    /// Give `bytes` back to the client's window, with the growth that the
    /// path asks for. A session that ended takes nothing, and needs nothing.
    pub(super) fn grant(&self, bytes: usize) {
        if bytes == 0 {
            return;
        }
        let taken = bytes as u64;
        // A meter that a panic left poisoned grants what was taken, as a
        // fixed window does.
        let total = match &self.meter {
            Some(meter) => meter.lock().map_or(taken, |mut meter| meter.granting(taken, Instant::now())),
            None => taken,
        };
        let _ = self.handle.grant_window(self.id, u32::try_from(total).unwrap_or(u32::MAX));
    }
}

/// The task of a channel: its data to the child's stdin once there is one
/// (kept until then, up to [`EARLY_INPUT`]), counted in `tally`, its EOF as the end of that
/// stdin, and its close as the end of the task. Each byte that no one will
/// read (extended data, data with no program, past what is kept early) is
/// given back to the window at once, so that the client never waits on it.
async fn read_channel(
    mut read: ChannelReadHalf,
    mut stdin: oneshot::Receiver<Input>,
    closed: watch::Sender<bool>,
    window: Window,
    tally: Arc<super::audit::Tally>,
) {
    // The bytes of russh's messages, kept as they came.
    let mut early = Vec::new();
    let mut early_len = 0usize;
    let mut eof = false;
    let mut waiting = true;
    let mut queue: Option<mpsc::Sender<_>> = None;
    loop {
        tokio::select! {
            given = &mut stdin, if waiting => {
                waiting = false;
                // Err: the channel closed before a program started.
                match given {
                    Ok(pipe) => {
                        let (tx, rx) = mpsc::channel(INPUT_QUEUE);
                        tokio::spawn(feed(pipe, rx, window.clone()));
                        for bytes in early.drain(..) {
                            let _ = tx.send(bytes).await;
                        }
                        if !eof {
                            queue = Some(tx);
                        }
                    }
                    // The channel closed before a program started.
                    Err(_) => {
                        window.grant(early_len);
                        early.clear();
                    }
                }
            }
            message = read.wait() => match message {
                Some(ChannelMsg::Data { data }) => {
                    window.arrived(data.len());
                    tally.took(data.len());
                    if let Some(tx) = queue.as_ref() {
                        // The feeder drains its queue even after a broken
                        // pipe, and grants each chunk back, so this send
                        // never waits on the child alone.
                        if let Err(lost) = tx.send(data).await {
                            window.grant(lost.0.len());
                        }
                    } else if waiting && early_len + data.len() <= EARLY_INPUT {
                        early_len += data.len();
                        early.push(data);
                    } else {
                        window.grant(data.len());
                    }
                }
                // No child reads a stream of extended data.
                Some(ChannelMsg::ExtendedData { data, .. }) => {
                    window.arrived(data.len());
                    window.grant(data.len());
                }
                // The end of the child's stdin, once the queue is written.
                Some(ChannelMsg::Eof) => {
                    eof = true;
                    queue = None;
                }
                Some(ChannelMsg::Close) | None => break,
                Some(_) => {}
            }
        }
    }
    let _ = closed.send(true);
}

/// Write the queue to the child's input, then close it (a pty's master
/// stays open for its output), granting each chunk back to the window once
/// it is written: the client sends no more than the child takes. After a
/// write that fails (the child closed its stdin, or ended), the rest is
/// read, dropped and granted, so that neither the channel's task nor the
/// client waits on it, as sshd discards what a closed stdin no longer takes.
async fn feed<B: AsRef<[u8]>>(mut pipe: Input, mut queue: mpsc::Receiver<B>, window: Window) {
    while let Some(bytes) = queue.recv().await {
        let bytes = bytes.as_ref();
        let written = pipe.write_all(bytes).await;
        window.grant(bytes.len());
        if written.is_err() {
            drop(pipe);
            while let Some(bytes) = queue.recv().await {
                window.grant(bytes.as_ref().len());
            }
            return;
        }
    }
}
