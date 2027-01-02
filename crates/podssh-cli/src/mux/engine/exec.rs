//! One command of a client: a session of the pool, whose stdin comes from
//! the client's frames and whose stdout, stderr and status go back as
//! frames. The two directions are two futures, polled side by side, so that
//! neither stops while the other waits: a command that writes much before it
//! reads, and one that does both at once, never wait for each other here.
//!
//! **Flights.** The request goes out as soon as a session is there, and
//! waits for no answer: the pty's, the command's and the client's input
//! follow one another on the channel in this order.
//!
//! **A client that is slow** holds its own command and no other: the
//! channel's window opens again only for the bytes that the client took
//! (`Channel::window_on_read`), and what comes until then is kept here.
//!
//! **What was sent.** [`Kind::Sent`] goes to the client before the request
//! goes to the server: a client that did not hear it knows that nothing ran,
//! and so does one that gets a refusal after it. To a client that answers, the
//! request goes only after its [`Kind::Go`], so that it knows the same where
//! this process is killed or the local stream breaks. The session is held
//! meanwhile; the lock file and the stop are looked at after the answer.
//! A command that was not sent waits for a connection as long as its client
//! lets it, and goes to the next one where this one broke. One that was sent
//! is never sent again: a connection that is lost then ends it with 255 and a
//! line that it may still run.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::io::beside::{self, beside, Backlog};
use podssh_ssh::pace::road::DIRECT_CAP;
use podssh_ssh::russh::{ChannelMsg, ChannelReadHalf, Pty as Mode, Sig, WindowReader};
use podssh_ssh::warm::hang_up::Runs;
use podssh_ssh::warm::upstream::{Kind as Of, Place, Refused, Say};
use podssh_ssh::EXIT_FAILURE;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::pool::{self, Pool};
use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_TEMPFAIL};
use crate::mux::frame::{self, Ended, Exec, Frames, Kind, Why};
use crate::mux::outcome::UNKNOWN;

/// How much of a client's input is kept while its command waits.
const KEEP: usize = 256 * 1024;

/// What a client may send ahead of its answer, which comes behind it: more
/// than one of podssh ever does.
const AHEAD: usize = 2 << 20;
/// How long a client may take for its answer: its command holds a session of
/// the server meanwhile.
const ANSWER: Duration = Duration::from_secs(10);

/// How often a client hears that its command's machine does not answer.
const SILENT_EVERY: Duration = Duration::from_secs(5);

/// The client went, or spoke out of turn.
pub(super) struct Gone;

/// The frames of one client, read on while something else is waited for, so
/// that a client that went is noticed.
pub(super) struct Inbox<R> {
    rd: R,
    frames: Frames,
    kept: VecDeque<(Kind, Vec<u8>)>,
    bytes: usize,
}

impl<R: AsyncRead + Unpin> Inbox<R> {
    pub(super) fn new(rd: R, frames: Frames) -> Inbox<R> {
        Inbox { rd, frames, kept: VecDeque::new(), bytes: 0 }
    }

    async fn read(&mut self) -> Result<(Kind, Vec<u8>), Gone> {
        self.frames.next(&mut self.rd).await.ok().flatten().ok_or(Gone)
    }

    async fn next(&mut self) -> Result<(Kind, Vec<u8>), Gone> {
        match self.kept.pop_front() {
            Some(frame) => {
                self.bytes -= frame.1.len();
                Ok(frame)
            }
            None => self.read().await,
        }
    }

    fn keep(&mut self, frame: (Kind, Vec<u8>)) {
        self.bytes += frame.1.len();
        self.kept.push_back(frame);
    }

    /// Until the client's [`Kind::Go`]; what came before it is kept, past the
    /// room that it has else.
    async fn answer(&mut self) -> Result<(), Gone> {
        loop {
            match self.read().await? {
                (Kind::Go, _) => return Ok(()),
                frame if self.bytes + self.kept.len() * size_of::<(Kind, Vec<u8>)>() < AHEAD => self.keep(frame),
                _ => return Err(Gone),
            }
        }
    }

    /// `work`, with the client's frames kept meanwhile.
    pub(super) async fn beside<T>(&mut self, work: impl Future<Output = T>) -> Result<T, Gone> {
        tokio::pin!(work);
        loop {
            let room = self.bytes < KEEP && self.kept.len() < 1024;
            tokio::select! {
                biased;
                out = &mut work => return Ok(out),
                frame = self.read(), if room => {
                    self.keep(frame?);
                }
            }
        }
    }
}

/// Run `ask` for the client of `rd`, `frames` and `wr` on a session of
/// `pool`: the reply first, then the copy, then the status (255 when none
/// came).
pub(super) async fn run<R, W>(pool: &Arc<Pool>, host: &str, ask: Exec, rd: R, frames: Frames, wr: &mut W)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut inbox = Inbox::new(rd, frames);
    // Leave a fraction of the client budget for a definite refusal to reach it.
    let deadline = ask.within.map(|seconds| {
        let wait = Duration::from_secs(seconds);
        Instant::now() + wait - (wait / 10).min(Duration::from_millis(250))
    });
    // Before any wait: a client that lost this process knows what it means.
    if ask.answers && frame::write(wr, Kind::Asks, &[]).await.is_err() {
        return;
    }
    let mut answered = !ask.answers;
    let (reader, writer, taken, place) = loop {
        let (say, lines) = lines();
        let session = saying(pool.lease(ask.id.clone(), deadline, say), lines, ask.told, wr);
        let lease = match inbox.beside(session).await.and_then(std::convert::identity) {
            Err(Gone) => return,
            Ok(Ok(lease)) => lease,
            Ok(Err(why)) => return no(wr, why).await,
        };
        if ask.told && (ask.answers, answered) != (true, true) && frame::write(wr, Kind::Sent, &[]).await.is_err() {
            return lease.leave();
        }
        if !answered {
            let why = tokio::select! {
                biased;
                answer = inbox.answer() => answer.map(|()| None),
                () = pool::until(deadline) => Ok(Some(super::places::expired())),
                () = tokio::time::sleep(ANSWER) => Ok(Some(unanswered())),
            };
            match why {
                Ok(None) => answered = true,
                Ok(Some(why)) => {
                    lease.leave();
                    return no(wr, why).await;
                }
                Err(Gone) => return lease.leave(),
            }
        }
        // The last look, with nothing between it and the request. The reply
        // takes the word before it back.
        let (channel, mut place) = match lease.take_checked().await {
            Ok(taken) => taken,
            Err(why) => return no(wr, why).await,
        };
        let taken = channel.window_on_read();
        let submit = async {
            if let Some(pty) = &ask.pty {
                let modes: Vec<(Mode, u32)> =
                    pty.modes.iter().filter_map(|(op, v)| Some((Mode::from_u8(*op)?, *v))).collect();
                let [cols, rows, width, height] = pty.size;
                if channel.request_pty(true, &pty.term, cols, rows, width, height, &modes).await.is_err() {
                    return Ok(false);
                }
            }
            let msg = match ask.shell {
                true => ChannelMsg::RequestShell { want_reply: true },
                false => ChannelMsg::Exec { want_reply: true, command: ask.command.clone().into_bytes() },
            };
            podssh_ssh::warm::upstream::submit(&channel, &mut *place, msg).await.map(|()| true)
        };
        let sent = tokio::select! {
            biased;
            () = pool::until(deadline) => Ok(Err(super::places::expired())),
            result = inbox.beside(submit) => result,
        };
        let (reader, writer) = channel.split();
        if matches!(sent, Ok(Ok(true))) {
            break (reader, writer, taken, place);
        }
        pool::leave(writer, reader, place, Runs::Nothing);
        match sent {
            Err(Gone) => return,
            // Nothing of it was written: the next connection takes it.
            Ok(Err(why)) if why.code == "connection_lost" => continue,
            Ok(Err(why)) => return no(wr, why).await,
            Ok(Ok(_)) => continue,
        }
    };
    // Its client may go from here on.
    let runs = if ask.pty.is_some() { Runs::Terminal } else { Runs::Command };
    if frame::write(wr, Kind::Reply, &frame::ok(serde_json::Map::new())).await.is_err() {
        return pool::leave(writer, reader, place, runs);
    }

    let meter = place.upload_meter();
    let up = async {
        loop {
            let (kind, data) = inbox.next().await?;
            // A write that fails is of a command that takes no more, or of a
            // connection that ended: the other direction says which.
            let _ = match kind {
                Kind::Stdin if data.is_empty() => Ok(()),
                Kind::Stdin => {
                    let len = data.len();
                    let sent = inbox.beside(writer.data_bytes(data)).await?;
                    if sent.is_ok() {
                        if let Some(meter) = &meter {
                            meter.sent(len);
                        }
                    }
                    sent
                }
                Kind::StdinEof => inbox.beside(writer.eof()).await?,
                Kind::Winch => match frame::parse_winch(&data) {
                    Some([cols, rows, width, height]) => {
                        inbox.beside(writer.window_change(cols, rows, width, height)).await?
                    }
                    None => return Err(Gone),
                },
                Kind::Signal => {
                    // The name goes as it came: the wire has one form for each.
                    let name = podssh_ws::text::one_line(&String::from_utf8_lossy(&data));
                    inbox.beside(writer.signal(Sig::Custom(name))).await?
                }
                _ => return Err(Gone),
            };
        }
        #[allow(unreachable_code)]
        Ok::<(), Gone>(())
    };
    // The window bounds what waits here.
    let aside = Backlog::with_most(DIRECT_CAP as usize);
    let mut down = Down { taken, reader, aside, pty: ask.pty.is_some(), place: &*place };
    let ended = tokio::select! {
        _ = up => None,
        ended = down.copy(host, ask.told, wr) => ended,
    };
    match ended {
        Some(ended) => {
            let _ = frame::write(wr, Kind::Exit, &ended.encode(ask.told)).await;
            // The server closed the channel, or the connection is gone.
            if ended.why.is_none() {
                return;
            }
            let reader = down.reader;
            pool::leave(writer, reader, place, Runs::Nothing);
        }
        None => {
            let reader = down.reader;
            pool::leave(writer, reader, place, runs);
        }
    }
}

fn unanswered() -> Refused {
    let text = format!("the client did not answer within {} s that it still waits; nothing was sent", ANSWER.as_secs());
    Refused::new("no_answer", Of::Retry, text)
}

/// Tell the client why its command was not sent.
async fn no<W: AsyncWrite + Unpin>(wr: &mut W, why: Refused) {
    let _ = frame::write(wr, Kind::Reply, &refusal(why)).await;
}

/// The reply that says why nothing was sent.
pub(super) fn refusal(why: Refused) -> Vec<u8> {
    frame::refused(code_of(&why), &Why::new(why.text, why.code, pool::word(why.kind)))
}

/// The exit code of a command that was not sent. A server that opens no
/// session gives 255, as `ssh` does.
pub(super) fn code_of(why: &Refused) -> i32 {
    match (why.kind, why.code) {
        (Of::Retry, _) => EX_TEMPFAIL,
        (_, "session_refused" | "not_running") => EXIT_FAILURE,
        (_, "config_bad") => EX_CONFIG,
        _ => EX_NOPERM,
    }
}

/// The lines of a long wait: who says them, and where they come out.
pub(super) fn lines() -> (Say, mpsc::UnboundedReceiver<String>) {
    let (tell, lines) = mpsc::unbounded_channel::<String>();
    let say = move |line: &str| drop(tell.send(line.to_string()));
    (Arc::new(say), lines)
}

/// `work` to its end, with its `lines` sent to the client, where it takes
/// them (`told`): a client that takes none any more went, also where so much
/// of its input is kept that nobody reads on.
pub(super) async fn saying<T, W: AsyncWrite + Unpin>(
    work: impl Future<Output = T>,
    mut lines: mpsc::UnboundedReceiver<String>,
    told: bool,
    wr: &mut W,
) -> Result<T, Gone> {
    tokio::pin!(work);
    loop {
        tokio::select! {
            biased;
            got = &mut work => return Ok(got),
            Some(line) = lines.recv() => {
                if told {
                    frame::write(wr, Kind::Message, line.as_bytes()).await.map_err(|_| Gone)?;
                }
            }
        }
    }
}

/// The direction from the command to its client.
struct Down<'a> {
    taken: WindowReader,
    reader: ChannelReadHalf,
    aside: Backlog<ChannelMsg>,
    /// The answer to the pty comes first.
    pty: bool,
    place: &'a dyn Place,
}

impl Down<'_> {
    /// Copy until the channel ends: how it did, or `None` once the client
    /// takes no more.
    async fn copy<W: AsyncWrite + Unpin>(&mut self, host: &str, told: bool, wr: &mut W) -> Option<Ended> {
        let mut status: Option<i32> = None;
        let mut signal = None;
        let mut eof = false;
        let mut tell = Instant::now() + SILENT_EVERY;
        loop {
            let message = tokio::select! {
                biased;
                message = beside::next(&mut self.reader, &mut self.aside) => message,
                () = tokio::time::sleep_until(tell) => {
                    tell = Instant::now() + SILENT_EVERY;
                    if let (true, Some(quiet)) = (told, self.place.silence()) {
                        let kept = self.place.kept().map(|why| format!("; {why}")).unwrap_or_default();
                        let line = format!("no answer from {host} for {} s, still waiting{kept}", quiet.as_secs());
                        self.give(wr, Kind::Message, line.as_bytes()).await?;
                    }
                    continue;
                }
            };
            let (kind, data) = match message {
                Some(ChannelMsg::Data { data }) => (Kind::Stdout, data),
                Some(ChannelMsg::ExtendedData { data, .. }) => (Kind::Stderr, data),
                Some(ChannelMsg::ExitStatus { exit_status }) => {
                    self.place.over();
                    status = Some(podssh_ssh::io::status_code(exit_status));
                    continue;
                }
                Some(ChannelMsg::ExitSignal { signal_name, .. }) => {
                    self.place.over();
                    status = Some(podssh_ssh::signals::number(&signal_name).map_or(EXIT_FAILURE, |n| 128 + n));
                    signal = Some(podssh_ssh::signals::name(&signal_name));
                    continue;
                }
                Some(ChannelMsg::Eof) => {
                    eof = true;
                    continue;
                }
                Some(ChannelMsg::Success) => {
                    // The pty's answer comes first.
                    if !std::mem::take(&mut self.pty) {
                        self.place.started();
                    }
                    continue;
                }
                // The pty's: the command runs with none, as in ssh.
                Some(ChannelMsg::Failure) if self.pty => {
                    self.pty = false;
                    let line = b"PTY allocation request failed on channel 0\n";
                    self.give(wr, Kind::Stderr, line).await?;
                    self.give(wr, Kind::NoPty, &[]).await?;
                    continue;
                }
                Some(ChannelMsg::Failure) => {
                    self.place.over();
                    let why = Why::new("the server refused the command", "command_refused", "refused");
                    return self.failed(why, false, told, wr).await;
                }
                Some(ChannelMsg::Close) => {
                    self.place.over();
                    break;
                }
                None if eof && status.is_some() => break,
                None => {
                    let text = match status {
                        Some(status) => podssh_ssh::session::cut(host, status),
                        None => format!(
                            "the connection to {host} was lost before the session ended; the command may still run there"
                        ),
                    };
                    let why = Why::new(text, "connection_lost", UNKNOWN);
                    return self.failed(why, true, told, wr).await;
                }
                Some(_) => continue,
            };
            self.give(wr, kind, &data).await?;
            self.taken.took(data.len());
        }
        // A server that closed the session with no status: ssh gives 255 and
        // says nothing; a program reads why in `--result`.
        let why = status.is_none().then(|| Why::new("the session ended with no status", frame::NO_STATUS, UNKNOWN));
        Some(Ended { code: status.unwrap_or(EXIT_FAILURE), signal, lost: false, why })
    }

    /// An end that is podssh's to say: in the last frame, or on the stderr of
    /// a client that reads only the status there.
    async fn failed<W>(&mut self, why: Why, lost: bool, told: bool, wr: &mut W) -> Option<Ended>
    where
        W: AsyncWrite + Unpin,
    {
        if !told {
            let line = format!("podssh mux: {}\n", why.text);
            self.give(wr, Kind::Stderr, line.as_bytes()).await?;
        }
        Some(Ended { code: EXIT_FAILURE, signal: None, lost, why: Some(why) })
    }

    /// Bytes to the client, with the channel's messages kept meanwhile:
    /// russh's loop waits for no client that is slow.
    async fn give<W: AsyncWrite + Unpin>(&mut self, wr: &mut W, kind: Kind, data: &[u8]) -> Option<()> {
        beside(frame::write(wr, kind, data), &mut self.reader, &mut self.aside, &|| {}).await.ok()
    }
}
