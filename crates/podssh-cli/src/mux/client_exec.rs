//! `exec` of the engine's client: one command on the local stream. The stream
//! has a thread of its own ([`carry`]), and the command's output is written
//! from this one, so that a reader of stdout that stops never keeps this
//! program from sending stdin. A session on a terminal is in [`term`].

pub(super) mod batch;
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
use term::{stdin_reader, Keys, Screen, Stop, CHUNK};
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
    super::diagnostic::ended(&end.ended, end.sent);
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
    let check = within.map(|_| request(args, &Op::Check));
    let (tell, mut events) = mpsc::channel::<Event>(16);
    let unread = Arc::new(Notify::new());
    let nobody_reads = unread.clone();
    let carrying = move || {
        let end = runtime.block_on(async {
            let mut patience = Patience::for_exec(&host, within);
            // A bounded exec can still report definite non-delivery when its local
            // mux is frozen. This question uses only IPC and shares the limit.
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
    let mut unwritten = None;
    loop {
        match events.blocking_recv() {
            Some(Event::Stdout(data)) => {
                let data = screen.output(false, data, err);
                let wrote = out.write_all(&data).and_then(|()| out.flush());
                if wrote.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe) {
                    unread.notify_one();
                }
                outcome::keep_unwritten(&mut unwritten, wrote);
            }
            Some(Event::Stderr(data)) => {
                let data = screen.output(true, data, err);
                let _ = err.write_all(&data).and_then(|()| err.flush());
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
            Err(end) => {
                patience.bounded_again();
                if !(again && kept.is_some() && patience.lasts()) {
                    return *end;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

/// One request using the same duplex exchange as mux exec. Each supplies
/// its own streams and never resubmits, even on a lost local connection.
pub(crate) async fn machine(
    home: &str,
    host: &str,
    command: &str,
    bytes: Option<&[u8]>,
    sink: mpsc::Sender<(Vec<u8>, bool)>,
    sent: &std::cell::Cell<bool>,
) -> Result<i32, String> {
    use podssh_ssh::outcome as facts;
    let args = MuxArgs {
        home: Some(home.into()),
        word: Some(host.into()),
        ssh: crate::ssh::args::SshArgs { destination: Some(host.into()), ..Default::default() },
        ..Default::default()
    };
    let at = find(&args).map_err(|e| e.line)?;
    if !matches!(at, Found::Machine(..)) {
        return Err("no such machine in this home".into());
    }
    let ask = request(
        &args,
        &Op::Exec(Exec { command: command.into(), told: true, answers: true, ..Default::default() }),
    );
    let (tx, mut events) = mpsc::channel(16);
    let (feed, rx) = mpsc::channel(4);
    let mut input = Some(rx);
    let upload = async move {
        for part in bytes.unwrap_or_default().chunks(CHUNK) {
            if feed.send(part.to_vec()).await.is_err() {
                break;
            }
        }
        drop(feed);
        std::future::pending::<()>().await
    };
    let run = async move {
        let mut kept = Some(frame::encode(Kind::Request, &ask));
        let mut patience = Patience::new(host, None);
        let mut say = |line| drop(tx.try_send(Event::Said(line)));
        let stream = match super::client::reach(&at, host, &mut patience, &mut say).await {
            Ok(stream) => stream,
            Err(failed) => {
                let _ = tx.send(Event::Done(End::failed(failed, false))).await;
                return;
            }
        };
        let mut keys = Keys::none();
        let end = tokio::select! {
            _=upload=>unreachable!(),
            result=exchange::tracked(stream,&at,&mut patience,host,&mut input,&mut kept,&mut keys,&tx,sent)=>result.unwrap_or_else(|e|*e),
        };
        let _ = tx.send(Event::Done(end)).await;
    };
    let drain = async {
        while let Some(event) = events.recv().await {
            let (data, err) = match event {
                Event::Stdout(d) => (d, false),
                Event::Stderr(d) => (d, true),
                Event::Done(end) => {
                    sent.set(end.sent);
                    if let Some(why) = end.ended.why {
                        if why.kind == "refused" {
                            facts::failure_is("refused");
                        }
                        return Err(why.text);
                    }
                    let code = end.ended.code;
                    facts::shared();
                    if let Some(sig) = end.ended.signal {
                        facts::signal(&sig, false);
                        facts::shared_ended("signal");
                    } else {
                        facts::status(code as u32);
                        facts::shared_ended("status");
                    }
                    return Ok(code);
                }
                // Lines of podssh's own, and a terminal's, which it has not.
                _ => continue,
            };
            facts::output(data.len(), err);
            let _ = sink.send((data, err)).await;
        }
        Err("mux stream ended".into())
    };
    tokio::join!(run, drain).1
}
