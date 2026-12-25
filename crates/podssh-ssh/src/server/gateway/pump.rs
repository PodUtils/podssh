//! The bytes of a gateway (T-836): each channel of the client carried to a
//! channel of the upstream, one task for each way. russh joins no two
//! connections at the packet layer, so each message is read on one side
//! and said again on the other: data, stderr, EOF, the exit status and the
//! exit signal, and the close. The client's channel opens its window as the
//! upstream takes its bytes (T-118's rule): a slow upstream holds its own
//! channel alone. That window grows with the path (T-1102, T-1083's meter):
//! the bytes that wait for the upstream's window wait in the client's
//! side's backlog, which holds a window's cap, so russh's loop does not wait
//! on the channel. The upstream's channel opens its window as the client
//! takes its bytes too (`Channel::window_on_read`): a client that stops
//! reading holds its own channel, and no other of the upstream's connection.
//! The upstream's replies to the requests that the handler
//! forwards come back in their order, as RFC 4254 sends them, through a
//! queue that the handler reads.
//!
//! Each write goes beside its side's reads (T-923): russh's loop of each
//! connection puts a message into its channel's bounded queue inline, and
//! takes a write only after. A task that awaited a write and read nothing
//! closes a cycle of four waits: the client's side on the upstream's loop,
//! that loop on the queue of the upstream's side, that side on the client's
//! loop, and that loop on the queue of the client's side.
//!
//! The end of one side ends the other's wait: bytes that wait for the window
//! of a channel that is closed would wait for as long as the connection. One
//! end is none yet: OpenSSH's client of a shared connection closes a session
//! once each side sent its EOF, and its exit status can come after that. So a
//! client's close after the upstream's EOF leaves the upstream's channel
//! open for the status, which goes to a client whose close is not answered
//! yet (`Handler::answers_close`, the warm connection's endpoint).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use russh::server::{Handle, Msg as Down};
use russh::{client, Channel, ChannelMsg, ChannelReadHalf, ChannelWriteHalf, WindowReader};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::io::beside::{self, beside, Backlog, Source};
use crate::server::audit::Tally;
use crate::server::channel::Window;
use crate::server::window::CAP;

/// How long the handler waits for the upstream's reply to a request: the
/// client's connection waits with it.
pub(super) const REPLY_LIMIT: Duration = Duration::from_secs(20);

/// The most bytes that the upstream's side keeps beside a write: a window's
/// cap, as the bytes that wait here count against the window that the
/// upstream was given, so russh's loop never waits on the channel.
const ASIDE: usize = crate::pace::road::DIRECT_CAP as usize;

/// The most bytes that the client's side keeps beside a write: a window's
/// cap (T-1102). It holds no more data than the window that the gateway
/// gave, so a client that keeps to its window never fills it, and russh's
/// loop never waits on the channel while the upstream is slow.
const CLIENT_ASIDE: usize = CAP as usize;

/// The replies that may wait unread: the handler asks one at a time, so a
/// second one is a fault of the upstream, and is dropped.
const REPLIES: usize = 4;

/// One session channel of the client and its channel at the upstream.
pub(super) struct Pair {
    /// Where the handler sends each request of the client.
    pub(super) up: Arc<ChannelWriteHalf<client::Msg>>,
    replies: mpsc::Receiver<bool>,
}

/// What the upstream said to a request.
pub(super) enum Reply {
    Yes,
    No,
    /// No reply within [`REPLY_LIMIT`], or the channel is gone: the order of
    /// the replies is lost, so the pair must close.
    Lost(String),
}

impl Pair {
    /// Each reply that came with no request is a fault of the upstream:
    /// passed over before a request, so that it answers no later one.
    pub(super) fn forget_stray(&mut self) {
        while self.replies.try_recv().is_ok() {}
    }

    /// The reply to the request whose sending gave `sent`.
    pub(super) async fn reply(&mut self, sent: Result<(), russh::Error>) -> Reply {
        if let Err(e) = sent {
            return Reply::Lost(format!("the upstream's channel is gone ({})", podssh_ws::text::said(&e)));
        }
        match tokio::time::timeout(REPLY_LIMIT, self.replies.recv()).await {
            Ok(Some(true)) => Reply::Yes,
            Ok(Some(false)) => Reply::No,
            Ok(None) => Reply::Lost("the upstream's channel closed".into()),
            Err(_) => Reply::Lost(format!("the upstream did not answer within {} s", REPLY_LIMIT.as_secs())),
        }
    }
}

/// Carry the session channel `down` of the client and `up` of the upstream
/// both ways, from now until either closes; the handler gets the pair, to
/// forward each request.
pub(super) fn session(down: Channel<Down>, up: Channel<client::Msg>, handle: Handle) -> Pair {
    let (replies_in, replies) = mpsc::channel(REPLIES);
    let early = Early { lost: Some(Box::new(|_| GATEWAY_LOST.into())), ..Early::default() };
    let (up, _, _) = start(down, up, handle, Replies::Handler(replies_in), Arc::default(), early);
    Pair { up, replies }
}

/// Carry a session channel that opened before its upstream (an approval
/// gateway's, T-1087): `early` are the client's messages read while it
/// waited, carried first, and its window changes and signals go up from the
/// channel itself, as no handler forwards them.
pub(super) fn session_after(
    down: (ChannelReadHalf, ChannelWriteHalf<Down>),
    up: Channel<client::Msg>,
    handle: Handle,
    early: Vec<ChannelMsg>,
) {
    let early = Early { lost: Some(Box::new(|_| GATEWAY_LOST.into())), msgs: early, requests: true };
    let _ = start_split((down.0, Arc::new(down.1)), up, handle, Replies::Nobody, Arc::default(), early);
}

/// Carry a session channel of a warm connection's endpoint (#459), whose
/// requests went to `up` in one flight: `answers` hears each reply to them,
/// `lost` gives the line of a session that ended with no status. The two
/// tasks end once both sides did.
pub(crate) fn session_warm(
    down: (ChannelReadHalf, Arc<ChannelWriteHalf<Down>>),
    up: Channel<client::Msg>,
    handle: Handle,
    early: Vec<ChannelMsg>,
    answers: Box<dyn Answers>,
    lost: Lost,
) -> (JoinHandle<()>, JoinHandle<()>) {
    let early = Early { lost: Some(lost), msgs: early, requests: true };
    let (_, from_client, from_upstream) =
        start_split(down, up, handle, Replies::Client(answers), Arc::default(), early);
    (from_client, from_upstream)
}

/// The line for a session that ended with no exit status: given whether the
/// upstream closed the channel itself; else its connection ended.
pub(crate) type Lost = Box<dyn Fn(bool) -> String + Send>;

/// What the client hears of a reply of the upstream.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Heard {
    /// A line on its stderr.
    pub(crate) line: Option<String>,
    /// The end of its own request: true where its program runs, false where
    /// it was refused, which ends the channel.
    pub(crate) started: Option<bool>,
}

/// Matches the upstream's replies to the requests that went in one flight.
pub(crate) trait Answers: Send {
    fn answer(&mut self, yes: bool) -> Heard;
}

/// Who hears the upstream's replies.
enum Replies {
    Nobody,
    /// The handler, which forwards one request at a time.
    Handler(mpsc::Sender<bool>),
    Client(Box<dyn Answers>),
}

/// What the client's side carries beyond data, EOF and close.
#[derive(Default)]
struct Early {
    /// The line of a session channel that ends with no exit status (T-1261);
    /// None for a forward, which has none.
    lost: Option<Lost>,
    /// Messages read before the pump began.
    msgs: Vec<ChannelMsg>,
    /// Window changes and signals, where no handler forwards them.
    requests: bool,
}

/// Carry a `direct-tcpip` channel of the client and its channel at the
/// upstream both ways, until both sides ended; `tally` counts the bytes.
pub(crate) async fn forward(down: Channel<Down>, up: Channel<client::Msg>, handle: Handle, tally: Arc<Tally>) {
    let (_, from_client, from_upstream) = start(down, up, handle, Replies::Nobody, tally, Early::default());
    let _ = from_client.await;
    let _ = from_upstream.await;
}

type Ends = (Arc<ChannelWriteHalf<client::Msg>>, JoinHandle<()>, JoinHandle<()>);

fn start(
    down: Channel<Down>,
    up: Channel<client::Msg>,
    handle: Handle,
    replies: Replies,
    tally: Arc<Tally>,
    early: Early,
) -> Ends {
    let (read, write) = down.split();
    start_split((read, Arc::new(write)), up, handle, replies, tally, early)
}

fn start_split(
    (down_read, down_write): (ChannelReadHalf, Arc<ChannelWriteHalf<Down>>),
    up: Channel<client::Msg>,
    handle: Handle,
    replies: Replies,
    tally: Arc<Tally>,
    mut early: Early,
) -> Ends {
    let taken = up.window_on_read();
    let (up_read, up_write) = up.split();
    let up_write = Arc::new(up_write);
    let window = Window::growing(handle.clone(), down_write.id());
    let down_read = Metered { read: down_read, window: window.clone() };
    // Set when the client's side ended the channel, so that the upstream's
    // close after it is no loss (T-1261).
    let over = Arc::new(AtomicBool::new(false));
    // Set once the EOF of an upstream's session went to the client.
    let eof = Arc::new(AtomicBool::new(false));
    let lost = early.lost.take();
    let (client_ended, client_end) = oneshot::channel();
    let (upstream_ended, upstream_end) = oneshot::channel::<()>();
    let from_client = {
        let up = up_write.clone();
        let carry = from_client(down_read, up.clone(), window, tally.clone(), early, (over.clone(), eof.clone()));
        tokio::spawn(async move {
            tokio::select! {
                biased;
                client_left = carry => if client_left {
                    let _ = client_ended.send(());
                },
                _ = upstream_end => {
                    let _ = up.close().await;
                }
            }
        })
    };
    let from_upstream = {
        let down = down_write.clone();
        let carry = from_upstream((up_read, taken), down_write, handle, replies, tally, (lost, over, eof));
        tokio::spawn(async move {
            let _ended = upstream_ended;
            tokio::select! {
                biased;
                () = carry => {}
                // An upstream that failed is no end of the client's: what it
                // sent before still goes, and the line of the loss.
                Ok(()) = client_end => {
                    let _ = down.close().await;
                }
            }
        })
    };
    (up_write, from_client, from_upstream)
}

/// The client's channel, each byte counted by its window as it comes, not
/// as the pump takes it from the backlog: the round trip that the window
/// measures is the client's (T-1083).
struct Metered {
    read: ChannelReadHalf,
    window: Window,
}

impl Source for Metered {
    type Msg = ChannelMsg;

    // No wait between the message and its count: a dropped wait loses
    // nothing, as the channel's own does not.
    async fn wait(&mut self) -> Option<ChannelMsg> {
        let message = self.read.wait().await;
        if let Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) = &message {
            self.window.arrived(data.len());
        }
        message
    }

    fn size(msg: &ChannelMsg) -> usize {
        <ChannelReadHalf as Source>::size(msg)
    }
}

/// The client's side: its data to the upstream, each chunk given back to
/// the client's window once the upstream's window took it; its EOF; its
/// close, which closes the upstream's channel too. True when the client
/// ended it, false when the upstream took no more, or has a session's exit
/// status still to give.
async fn from_client(
    mut read: Metered,
    up: Arc<ChannelWriteHalf<client::Msg>>,
    window: Window,
    tally: Arc<Tally>,
    early: Early,
    (over, eof): (Arc<AtomicBool>, Arc<AtomicBool>),
) -> bool {
    let mut closed = false;
    // Whether the upstream's side failed us: only then is the client's end a loss to say.
    let mut upstream_failed = false;
    // What came before the pump counts as it is carried: its arrival was
    // not seen.
    for message in &early.msgs {
        if let ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } = message {
            window.arrived(data.len());
        }
    }
    let mut aside = Backlog::early::<Metered>(CLIENT_ASIDE, early.msgs);
    while let Some(message) = beside::next(&mut read, &mut aside).await {
        match message {
            ChannelMsg::Data { data } => {
                let n = data.len();
                tally.took(n);
                if beside(up.data_bytes(data), &mut read, &mut aside, &|| {}).await.is_err() {
                    upstream_failed = true;
                    break;
                }
                window.grant(n);
            }
            // A client's extended data has no meaning in a session (RFC
            // 4254, section 5.2): given back, and carried nowhere.
            ChannelMsg::ExtendedData { data, .. } => window.grant(data.len()),
            ChannelMsg::Eof => {
                if beside(up.eof(), &mut read, &mut aside, &|| {}).await.is_err() {
                    upstream_failed = true;
                    break;
                }
            }
            ChannelMsg::WindowChange { col_width, row_height, pix_width, pix_height } if early.requests => {
                let change = up.window_change(col_width, row_height, pix_width, pix_height);
                if beside(change, &mut read, &mut aside, &|| {}).await.is_err() {
                    upstream_failed = true;
                    break;
                }
            }
            ChannelMsg::Signal { signal } if early.requests => {
                if beside(up.signal(signal), &mut read, &mut aside, &|| {}).await.is_err() {
                    upstream_failed = true;
                    break;
                }
            }
            ChannelMsg::Break { length } if early.requests => {
                if beside(up.send_break(length), &mut read, &mut aside, &|| {}).await.is_err() {
                    upstream_failed = true;
                    break;
                }
            }
            ChannelMsg::Close => {
                closed = true;
                break;
            }
            _ => {}
        }
    }
    if !upstream_failed {
        over.store(true, Ordering::SeqCst);
        if closed && eof.load(Ordering::SeqCst) {
            return false;
        }
    }
    let _ = beside(up.close(), &mut read, &mut aside, &|| {}).await;
    !upstream_failed
}

/// The upstream's side: its data, its stderr, its EOF, its exit status or
/// signal and its close to the client, in the order they came; its replies
/// to the handler's queue.
async fn from_upstream(
    (mut read, taken): (ChannelReadHalf, WindowReader),
    down: Arc<ChannelWriteHalf<Down>>,
    handle: Handle,
    mut replies: Replies,
    tally: Arc<Tally>,
    (lost, over, eof): (Option<Lost>, Arc<AtomicBool>, Arc<AtomicBool>),
) {
    let id = down.id();
    let mut ended = false;
    let mut closed = false;
    let mut aside = Backlog::with_most(ASIDE);
    while let Some(message) = beside::next(&mut read, &mut aside).await {
        let size = <ChannelReadHalf as Source>::size(&message);
        let carried = match message {
            // The client closed its side, and hears its exit status alone.
            ChannelMsg::Data { .. } | ChannelMsg::ExtendedData { .. } if over.load(Ordering::SeqCst) => true,
            ChannelMsg::Data { data } => {
                tally.gave(data.len());
                beside(down.data_bytes(data), &mut read, &mut aside, &|| {}).await.is_ok()
            }
            // Stderr; any other code has no meaning (RFC 4254, 5.2).
            ChannelMsg::ExtendedData { data, ext: 1 } => {
                tally.gave(data.len());
                beside(down.extended_data_bytes(1, data), &mut read, &mut aside, &|| {}).await.is_ok()
            }
            ChannelMsg::Eof => {
                eof.store(lost.is_some(), Ordering::SeqCst);
                beside(down.eof(), &mut read, &mut aside, &|| {}).await.is_ok()
            }
            ChannelMsg::ExitStatus { exit_status } => {
                ended = true;
                beside(down.exit_status(exit_status), &mut read, &mut aside, &|| {}).await.is_ok()
            }
            ChannelMsg::ExitSignal { signal_name, core_dumped, error_message, lang_tag } => {
                ended = true;
                let signal = handle.exit_signal_request(id, signal_name, core_dumped, error_message, lang_tag);
                beside(signal, &mut read, &mut aside, &|| {}).await.is_ok()
            }
            ChannelMsg::Success | ChannelMsg::Failure => {
                let yes = matches!(message, ChannelMsg::Success);
                match &mut replies {
                    Replies::Nobody => true,
                    // A full queue is an upstream that answered unasked: the
                    // reply is dropped.
                    Replies::Handler(queue) => {
                        let _ = queue.try_send(yes);
                        true
                    }
                    Replies::Client(answers) => {
                        let heard = answers.answer(yes);
                        ended |= heard.started == Some(false);
                        beside(tell(&down, &handle, heard), &mut read, &mut aside, &|| {}).await
                    }
                }
            }
            ChannelMsg::Close => {
                closed = true;
                break;
            }
            _ => true,
        };
        if !carried {
            break;
        }
        taken.took(size);
    }
    // The upstream went with no exit status and the client did not end it: the
    // client's own words would be none, and its exit 255 with no line.
    let lost = lost.map(|line| move || line(closed));
    if let Some(line) = lost_line(lost, ended, over.load(Ordering::SeqCst)) {
        let _ = beside(down.extended_data_bytes(1, line), &mut read, &mut aside, &|| {}).await;
    }
    let _ = beside(down.close(), &mut read, &mut aside, &|| {}).await;
}

/// Pass `heard` to the client; false once the channel is over: the client
/// went, or its request was refused.
async fn tell(down: &ChannelWriteHalf<Down>, handle: &Handle, heard: Heard) -> bool {
    if let Some(line) = heard.line {
        if down.extended_data_bytes(1, line).await.is_err() {
            return false;
        }
    }
    match heard.started {
        None => true,
        Some(true) => handle.channel_success(down.id()).await.is_ok(),
        Some(false) => {
            refused(down, handle).await;
            false
        }
    }
}

/// End the client's request with exit status 255, after a line that said
/// why. Not with a failure: `ssh` ends at a failure at once, before it
/// prints what came on stderr.
pub(crate) async fn refused(down: &ChannelWriteHalf<Down>, handle: &Handle) {
    let _ = handle.channel_success(down.id()).await;
    let _ = down.exit_status(255).await;
    let _ = down.eof().await;
}

/// A gateway's line for a session that ended with no exit status: the one
/// that a plain sshd's client gets when its connection is lost.
const GATEWAY_LOST: &str = "podssh: the gateway's connection to the upstream was lost before the session ended\r\n";

/// What the client is told when the upstream's channel ended with no exit
/// status of a session, and the client did not end it (T-1261): `line`,
/// which a forward has not.
fn lost_line(line: Option<impl Fn() -> String>, status_seen: bool, client_over: bool) -> Option<String> {
    line.filter(|_| !status_seen && !client_over).map(|line| line())
}

#[cfg(test)]
mod lost_tests {
    use super::{lost_line, GATEWAY_LOST};

    #[test]
    fn the_client_is_told_of_a_loss_and_of_nothing_else() {
        for (session, status, client_over, told) in [
            (true, false, false, true),
            (true, true, false, false),
            (true, false, true, false),
            (false, false, false, false),
        ] {
            let line = session.then_some(|| GATEWAY_LOST.to_string());
            assert_eq!(lost_line(line, status, client_over).is_some(), told, "{session} {status} {client_over}");
        }
        assert!(GATEWAY_LOST.ends_with("\r\n"));
    }
}
