//! The copy of a shared session: the client's descriptors to and from a
//! channel of the master's connection ([`super::msession`]). The two
//! directions are two futures, polled side by side: a client whose stdout
//! takes nothing for a while still has its stdin read, as OpenSSH's master
//! reads it, so a program that writes all its input before it reads any
//! output does not wait for ever. The channel's messages are taken while a
//! write to the client waits, so that a client that is slow holds no other
//! session of the connection, up to the channel's window.

use std::future::Future;
use std::time::Duration;

use russh::client::Msg;
use russh::{Channel, ChannelMsg, ChannelReadHalf, ChannelWriteHalf, WindowReader};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use super::afd::Passed;
use super::mframes::Framed;
use crate::escape::{Command, Escapes};
use crate::io::beside::{self, beside, Backlog};
use crate::pace::road::DIRECT_CAP;
use crate::terminal;
use crate::warm::hang_up::{hang_up, Runs};

/// The size of each read of the client's input.
const CHUNK: usize = 32 * 1024;
const HELP: &[u8] = b"\r\nSupported escape sequences:\r\n ~.   - terminate this session\r\n \
~#   - list forwarded connections\r\n ~?   - this message\r\n \
~~   - send the escape character by typing it twice\r\n(Note that escapes are only recognized immediately after newline.)\r\n";
/// The answer to `~Z` in a session through a master (T-148).
const ZMODEM_NOTE: &[u8] = b"\r\npodssh: ZMODEM works in a session of its own, not through a control master\r\n";

/// How long the command may still take to end once nobody reads its output
/// (`| head`): then its channel closes, or it would fill the way of each
/// other session for nobody.
pub const UNREAD_WAIT: Duration = Duration::from_secs(2);

/// What the side of the input asks of the side of the output.
enum Ask {
    /// Words of the master's on the client's stderr.
    Note(Vec<u8>),
    /// The terminal moved its rows: the next frame draws each.
    Disturbed,
}

/// The far side of a session: its channel, what opens the channel's window,
/// and the messages that came before the copy began.
pub(super) struct Far {
    pub channel: Channel<Msg>,
    pub taken: WindowReader,
    pub early: Vec<ChannelMsg>,
    /// What ends when the client goes.
    pub runs: Runs,
}

/// Copy until the channel closes: the status that came, if one did, and
/// whether the end was whole. A link lost after the status and before the
/// output's end (its EOF) is not: the output after the cut is lost, and the
/// client's run is no success (T-461). `taken` opens the channel's window as
/// its bytes, those of `early` too, are written to the client. Once `left`
/// is ready the client went: the channel closes, as OpenSSH's master closes
/// it, and the command does not run on for nobody.
pub(super) async fn pump(
    far: Far,
    input: &mut Passed,
    term: &mut Term<'_>,
    escapes: Option<Escapes>,
    winch: Option<watch::Receiver<u64>>,
    left: impl Future<Output = ()>,
) -> (Option<i32>, bool) {
    let Far { channel, taken, early, runs } = far;
    let (reader, writer) = channel.split();
    let aside = Backlog::early::<ChannelReadHalf>(DIRECT_CAP as usize, early);
    let (ask, asked) = mpsc::unbounded_channel();
    // A client's keys on a pty hold the master's bulk until their echo (T-661).
    let pty = winch.is_some();
    let up = Up { writer: &writer, input, escapes, winch, pty, ask };
    let mut down = Down { writer: &writer, reader, aside, taken, term, pty, runs, status: None, asked };
    let ended = tokio::select! {
        () = up.copy() => None,
        () = left => None,
        whole = down.copy() => Some(whole),
    };
    match ended {
        Some(whole) => (down.status, whole),
        None => {
            down.end().await;
            (down.status, true)
        }
    }
}

/// The client's input, to the channel.
struct Up<'a> {
    writer: &'a ChannelWriteHalf<Msg>,
    input: &'a mut Passed,
    escapes: Option<Escapes>,
    winch: Option<watch::Receiver<u64>>,
    pty: bool,
    ask: mpsc::UnboundedSender<Ask>,
}

impl Up<'_> {
    /// Until the client asks for the end with `~.`; for ever once its input
    /// ended.
    async fn copy(mut self) {
        let mut buf = vec![0u8; CHUNK];
        let mut reading = true;
        let mut last = terminal::size_of_fd(self.input.raw());
        loop {
            tokio::select! {
                read = self.input.read(&mut buf), if reading => match read {
                    Ok(0) | Err(_) => {
                        reading = false;
                        let _ = self.writer.eof().await;
                    }
                    Ok(n) => {
                        let (data, commands) = match self.escapes.as_mut() {
                            Some(e) => e.feed(&buf[..n]),
                            None => (buf[..n].to_vec(), Vec::new()),
                        };
                        if self.pty && !data.is_empty() {
                            crate::pace::key();
                        }
                        if !data.is_empty() && self.writer.data_bytes(data).await.is_err() {
                            reading = false;
                        }
                        for command in commands {
                            if matches!(command, Command::Disconnect) {
                                return;
                            }
                            self.act(command);
                        }
                    }
                },
                changed = changed(&mut self.winch) => match changed {
                    true => {
                        let size = terminal::size_of_fd(self.input.raw());
                        if let (Some(s), true) = (size, size != last) {
                            let _ = self.ask.send(Ask::Disturbed);
                            let _ = self.writer.window_change(s.cols, s.rows, s.px_width, s.px_height).await;
                            last = size;
                        }
                    }
                    false => self.winch = None,
                },
            }
        }
    }

    /// An escape that the master answers.
    fn act(&self, command: Command) {
        let note = match command {
            Command::Help => HELP.to_vec(),
            // The forwards are the master's, as OpenSSH's ~# lists the
            // master's connections (T-041).
            Command::List => crate::tally::listing().replace('\n', "\r\n").into_bytes(),
            // ZMODEM is watched in a session of podssh's own terminal, not in
            // one that a master carries.
            Command::Zmodem => ZMODEM_NOTE.to_vec(),
            // A re-key is the whole connection's: the master's. A shared
            // session learns no offer of kept shells, so its escapes never
            // detach (T-158); and it has no ~C, as a client of OpenSSH's
            // master has none (T-291).
            Command::Disconnect | Command::Rekey | Command::Detach | Command::CommandLine => return,
        };
        let _ = self.ask.send(Ask::Note(note));
    }
}

/// The channel's messages, to the client.
struct Down<'a, 't> {
    writer: &'a ChannelWriteHalf<Msg>,
    reader: ChannelReadHalf,
    aside: Backlog<ChannelMsg>,
    taken: WindowReader,
    term: &'a mut Term<'t>,
    pty: bool,
    runs: Runs,
    status: Option<i32>,
    asked: mpsc::UnboundedReceiver<Ask>,
}

impl Down<'_, '_> {
    async fn close(&mut self) {
        let _ = beside(self.writer.close(), &mut self.reader, &mut self.aside, &|| {}).await;
    }

    /// Nobody is there for what runs: it ends, then its channel.
    async fn end(&mut self) {
        hang_up(self.writer, &mut self.reader, self.runs).await;
    }

    /// Until the channel ends: whether the end was whole.
    async fn copy(&mut self) -> bool {
        let mut eof = false;
        let no_watch = || {};
        loop {
            // The frames that came are acknowledged, once for each pass, with
            // no reply asked, as a client of its own does (T-303).
            if let Some(value) = self.term.framed.as_mut().and_then(Framed::take_ack) {
                let ack = self.writer.set_env(false, crate::frames::ACK, value);
                let _ = beside(ack, &mut self.reader, &mut self.aside, &no_watch).await;
            }
            let msg = tokio::select! {
                Some(ask) = self.asked.recv() => {
                    match ask {
                        Ask::Note(words) => {
                            beside(self.term.note(&words), &mut self.reader, &mut self.aside, &no_watch).await;
                        }
                        Ask::Disturbed => self.term.disturbed(),
                    }
                    continue;
                }
                () = until(self.term.unread.map(|since| since + UNREAD_WAIT)) => {
                    self.end().await;
                    return true;
                }
                msg = beside::next(&mut self.reader, &mut self.aside) => msg,
            };
            // The channel ended with no Close: whole only with its status and
            // its EOF.
            let Some(msg) = msg else { return eof && self.status.is_some() };
            let (bytes, frame) = match &msg {
                ChannelMsg::Data { data } => (data.len(), false),
                ChannelMsg::ExtendedData { data, ext } => (data.len(), *ext == crate::frames::EXT),
                _ => (0, false),
            };
            // A frame of the screen is a key's echo too (T-303).
            if self.pty && (frame || matches!(msg, ChannelMsg::Data { .. })) {
                crate::pace::echo();
            }
            let took = take(msg, &mut self.status, &mut eof, self.term);
            let stop = beside(took, &mut self.reader, &mut self.aside, &no_watch).await;
            self.taken.took(bytes);
            match stop {
                Some(Stop::Closed) => return true,
                Some(Stop::Unframed) => {
                    self.close().await;
                    self.status = None;
                    return true;
                }
                None => {}
            }
        }
    }
}

/// The client's terminal: its output and its stderr, and the frames drawn
/// on its output where the client asked for them (T-303); why its output
/// could not be written, the first time (T-1130).
pub(super) struct Term<'a> {
    pub out: &'a mut Passed,
    pub err: &'a mut Passed,
    pub framed: Option<Framed>,
    pub unwritten: Option<String>,
    /// Since when nobody reads the client's stdout.
    pub unread: Option<Instant>,
}

/// Keep the first failure of the client's stdout; a reader that went away
/// (`| head`) is none, as for `podssh ssh`.
pub(super) fn keep_unwritten(unwritten: &mut Option<String>, e: &std::io::Error) {
    if e.kind() != std::io::ErrorKind::BrokenPipe && unwritten.is_none() {
        *unwritten = Some(podssh_ws::text::said(e));
    }
}

impl Term<'_> {
    /// Words of the master's on the client's stderr: they move the cursor
    /// under the frames, so the next one draws the whole screen.
    async fn note(&mut self, bytes: &[u8]) {
        let _ = self.err.write_all(bytes).await;
        self.disturbed();
    }

    fn disturbed(&mut self) {
        if let Some(framed) = self.framed.as_mut() {
            framed.disturbed();
        }
    }
}

/// Why the copy stops.
enum Stop {
    /// The channel closed.
    Closed,
    /// The far end sent bytes that are no frame: nothing after them can be
    /// shown, so the master closes the channel, and the session has no
    /// status (T-303).
    Unframed,
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// The next change of the window, or pending with none to watch.
async fn changed(winch: &mut Option<watch::Receiver<u64>>) -> bool {
    match winch {
        Some(w) => w.changed().await.is_ok(),
        None => std::future::pending().await,
    }
}

/// One message of the channel: `Some` once the copy stops. `eof`: the
/// output ended.
async fn take(msg: ChannelMsg, status: &mut Option<i32>, eof: &mut bool, term: &mut Term<'_>) -> Option<Stop> {
    match msg {
        ChannelMsg::Data { data } => {
            if term.unread.is_some() {
                return None;
            }
            if let Err(e) = term.out.write_all(&data).await {
                if e.kind() == std::io::ErrorKind::BrokenPipe {
                    term.unread = Some(Instant::now());
                }
                keep_unwritten(&mut term.unwritten, &e);
            }
        }
        // A frame of the far end's screen, in place of its bytes (T-303).
        ChannelMsg::ExtendedData { data, ext } if ext == crate::frames::EXT && term.framed.is_some() => {
            let Term { out, err, framed, .. } = term;
            if let Some(framed) = framed.as_mut() {
                if !framed.draw(&data, out, err).await {
                    return Some(Stop::Unframed);
                }
            }
        }
        ChannelMsg::ExtendedData { data, .. } => term.note(&data).await,
        ChannelMsg::ExitStatus { exit_status } => *status = Some(crate::io::status_code(exit_status)),
        ChannelMsg::ExitSignal { signal_name, .. } => {
            *status = Some(crate::signals::number(&signal_name).map_or(255, |n| 128 + n));
        }
        ChannelMsg::Close => return Some(Stop::Closed),
        ChannelMsg::Eof => *eof = true,
        _ => {}
    }
    None
}
