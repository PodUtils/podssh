//! `exec` of the engine's client: one command on the local stream. The stream
//! has a thread of its own ([`carry`]), and the command's output is written
//! from this one, so that a reader of stdout that stops never keeps this
//! program from sending stdin. A session on a terminal is in [`term`].

mod exchange;
mod term;
#[cfg(all(test, unix))]
mod tests;

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::EXIT_FAILURE;
use tokio::sync::{mpsc, Notify};

use self::exchange::attempt;
use super::client::{ask_before, code_of, find, request, Failed, Found, Patience};
use super::frame::{self, Ended, Exec, Kind, Op, Why};
use super::{outcome, runtime, MuxArgs, NO_RUNTIME};
use crate::exitmap::sysexits::EX_CANTCREAT;
use podssh_ssh::terminal::Size;
use term::{stdin_reader, Keys, Screen, Stop};
#[cfg(unix)]
pub(super) use term::{wanted, NO_TERMINAL};

/// How long the command may still take to end once nobody reads its output
/// (`| head`): then this client goes, and its command with it.
const UNREAD_WAIT: Duration = Duration::from_secs(2);

/// What the thread of the stream tells the one that writes.
enum Event {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    /// A line of podssh's own.
    Said(String),
    /// The session runs.
    Began,
    /// It has no pty.
    NoPty,
    Resized(Size),
    /// The words of `~?`.
    Help(String),
    Done(End),
}

/// How a command ended here: what its engine said, or why nobody did.
struct End {
    ended: Ended,
    /// The line, where podssh failed.
    line: Option<String>,
    /// The command was sent: it may have run.
    sent: bool,
    /// A signal to this process ended it.
    killed: bool,
}

/// Whether an `exec` of a command with these flags has a terminal of its own.
pub(super) fn has_terminal(ssh: &crate::ssh::args::SshArgs) -> bool {
    term::wanted(ssh, false).0
}

/// `exec`: COMMAND through the engine, or the login shell where there is none;
/// its exit status, or 255.
pub(super) fn exec(args: &MuxArgs, command: Option<&str>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    // The one name of the command here, in the mux and in what a drain says.
    let id = args.id.clone().unwrap_or_else(|| format!("{:016x}", rand::random::<u64>()));
    let mut end = match find(args) {
        Ok(at) => match runtime(err) {
            Some(runtime) => through(args, runtime, at, command, &id, out, err),
            None => End::failed(Failed::of("no async runtime".into(), NO_RUNTIME), false),
        },
        Err(failed) => End::failed(failed, false),
    };
    if let Some(line) = &end.line {
        let _ = writeln!(err, "podssh mux: {line}");
    }
    if let (Some(why), false) = (&end.ended.why, end.sent) {
        end.ended.code = code_of(args, why, end.ended.code);
    }
    match &args.result {
        Some(file) => outcome::write(file, Some(&id), &end.ended, end.sent, err),
        None => end.ended.code,
    }
}

impl End {
    fn failed(failed: Failed, sent: bool) -> End {
        let ended = Ended { code: failed.code, signal: None, lost: false, why: Some(failed.why) };
        End { ended, line: Some(failed.line), sent, killed: false }
    }

    /// The end of a session from this side; it was sent. An escape needs no
    /// line, as with ssh.
    fn stopped(stop: Stop) -> End {
        let text = match stop {
            Stop::Escape => "the session was ended with ~.",
            Stop::Signal => "a signal ended podssh mux exec",
        };
        let why = Why::new(text, "interrupted", outcome::UNKNOWN);
        let mut end = End::failed(Failed { code: EXIT_FAILURE, line: text.into(), why }, true);
        (end.ended.lost, end.killed) = (true, stop == Stop::Signal);
        if stop == Stop::Escape {
            end.line = None;
        }
        end
    }
}

/// `command` through the engine at `at`, with this process's streams.
fn through(
    args: &MuxArgs,
    runtime: tokio::runtime::Runtime,
    at: Found,
    command: Option<&str>,
    id: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> End {
    let none = |why: String| End::failed(Failed::of(why, NO_RUNTIME), false);
    let planned = {
        let _in = runtime.enter();
        term::plan(&args.ssh, command.is_none(), err)
    };
    let (mut keys, mut screen) = match planned {
        Ok(planned) => planned,
        Err(why) => {
            let why = Failed { code: EX_CANTCREAT, why: Why::new(why.clone(), "usage", "refused"), line: why };
            return End::failed(why, false);
        }
    };
    let (host, stdin) = (args.host().to_string(), !args.ssh.stdin_null);
    let ask = Exec {
        command: command.unwrap_or_default().to_string(),
        shell: command.is_none(),
        told: true,
        answers: true,
        pty: keys.pty.take(),
        within: args.within,
        id: Some(id.to_string()),
    };
    let ask = request(args, &Op::Exec(ask));
    let within = args.within.map(Duration::from_secs);
    let deadline = args.deadline;
    let check = within.map(|_| request(args, &Op::Check));
    let (tell, mut events) = mpsc::channel::<Event>(16);
    let unread = Arc::new(Notify::new());
    let nobody_reads = unread.clone();
    let carrying = move || {
        let end = runtime.block_on(async {
            let mut patience = Patience::for_exec(&host, within, deadline);
            // A bounded exec can still report definite non-delivery when its local
            // mux is frozen. This question uses only IPC and shares the exec deadline.
            if let Some(check) = check {
                let mut say = |line| drop(tell.try_send(Event::Said(line)));
                if let Err(failed) = ask_before(&at, &host, &check, &mut patience, &mut say).await {
                    return End::failed(failed, false);
                }
            }
            tokio::select! {
                end = carry(&at, patience, &host, ask, stdin, &mut keys, &tell) => end,
                end = unread_for(&nobody_reads, UNREAD_WAIT) => end,
            }
        });
        if end.killed {
            term::end_soon();
        }
        let _ = tell.blocking_send(Event::Done(end));
        // The thread of stdin may still wait on a read.
        runtime.shutdown_background();
    };
    if let Err(e) = std::thread::Builder::new().name("mux-stream".into()).spawn(carrying) {
        return none(format!("no thread for the stream: {}", podssh_ws::text::said(&e)));
    }
    let end = written(&mut events, &unread, &mut screen, out, err);
    if screen.close(out) {
        let _ = writeln!(err, "Shared connection to {} closed.", podssh_ws::text::one_line(args.host()));
    }
    end
}

/// The events of the stream on this process's stdout and stderr, until the
/// end.
fn written(
    events: &mut mpsc::Receiver<Event>,
    unread: &Notify,
    screen: &mut Screen,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> End {
    let late = |wrote: &std::io::Result<()>| wrote.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::TimedOut);
    let mut unwritten = None;
    loop {
        match events.blocking_recv() {
            Some(Event::Stdout(data)) => {
                let data = screen.output(false, data, err);
                let wrote = out.write_all(&data).and_then(|()| out.flush());
                if late(&wrote) {
                    return output_late();
                }
                if wrote.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe) {
                    unread.notify_one();
                }
                outcome::keep_unwritten(&mut unwritten, wrote);
            }
            Some(Event::Stderr(data)) => {
                let data = screen.output(true, data, err);
                if late(&err.write_all(&data).and_then(|()| err.flush())) {
                    return output_late();
                }
            }
            Some(Event::Said(line)) => screen.said(out, err, &line),
            Some(Event::Help(text)) => screen.help(err, &text),
            Some(Event::Began) => screen.began(err),
            Some(Event::NoPty) => screen.no_pty(),
            Some(Event::Resized(size)) => screen.resized(size, err),
            Some(Event::Done(mut end)) => {
                let _ = out.write_all(&screen.rest(false)).and_then(|()| out.flush());
                let _ = err.write_all(&screen.rest(true));
                outcome::unwritten(&mut end.ended, &mut end.line, unwritten);
                return end;
            }
            // The thread ended with no word: nobody knows what it sent.
            None => return End::failed(Failed::of("the thread of the stream ended".into(), NO_RUNTIME), true),
        }
    }
}

fn output_late() -> End {
    let line = "the output reader timed out; the command may have run".to_string();
    let why = Why::new(line.clone(), "no_answer", outcome::UNKNOWN);
    End::failed(Failed { code: EXIT_FAILURE, line, why }, true)
}

/// The end of a command whose output nobody reads, `wait` after its reader
/// went: the stream closes, and the engine ends the command.
async fn unread_for(gone: &Notify, wait: Duration) -> End {
    gone.notified().await;
    tokio::time::sleep(wait).await;
    let line = format!("stdout was closed, and no exit status came within {} s", wait.as_secs());
    let why = Why::new(line.clone(), "output_closed", outcome::UNKNOWN);
    End::failed(Failed { code: EXIT_FAILURE, line, why }, true)
}

/// The stream's side of `exec`: the request and stdin one way, the frames
/// the other, side by side: neither waits for the other.
///
/// A process of a home may end or change under a command that was not sent
/// yet: nothing ran, so the command is asked again, with the input that the
/// first one had; not with `--no-start`, where the end of the mux ends what
/// waits. A command that was sent is never asked again.
async fn carry(
    at: &Found,
    mut patience: Patience,
    host: &str,
    ask: Vec<u8>,
    stdin: bool,
    keys: &mut Keys,
    tell: &mpsc::Sender<Event>,
) -> End {
    let mut input = if stdin { stdin_reader(keys.gate.take()) } else { None };
    let mut first = frame::encode(Kind::Request, &ask);
    if input.is_none() {
        first.extend(frame::encode(Kind::StdinEof, &[]));
    }
    let mut kept = Some(first);
    let again = matches!(at, Found::Machine(home, _) if home.may_start());
    loop {
        match attempt(at, &mut patience, host, &mut input, &mut kept, keys, tell).await {
            Ok(end) => return end,
            Err(_) if again && kept.is_some() && patience.lasts() => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(end) => return *end,
        }
    }
}
