//! `exec` of the engine's client: one command on the local stream. The stream
//! has a thread of its own ([`carry`]), and the command's output is written
//! from this one, so that a reader of stdout that stops never keeps this
//! program from sending stdin.

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::EXIT_FAILURE;
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, Notify};

use super::client::{find, no_protocol, no_reply, reach, said_no, Failed, Found, REPLY_WAIT};
use super::frame::{self, Ended, Exec, Frames, Kind, Op, Why};
use super::{outcome, runtime, MuxArgs, NO_RUNTIME};
use crate::exitmap::sysexits::EX_UNAVAILABLE;

/// How long the command may still take to end once nobody reads its output
/// (`| head`): then this client goes, and its command with it.
const UNREAD_WAIT: Duration = Duration::from_secs(2);
/// The size of each read of stdin.
const CHUNK: usize = 32 * 1024;

/// What the thread of the stream tells the one that writes.
enum Event {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    /// A line of podssh's own.
    Said(String),
    Done(End),
}

/// How a command ended here: what its engine said, or why nobody did.
struct End {
    ended: Ended,
    /// The line, where podssh failed.
    line: Option<String>,
    /// The command was sent: it may have run.
    sent: bool,
    none: bool,
}

/// `exec`: COMMAND through the engine; its exit status, or 255.
pub(super) fn exec(args: &MuxArgs, command: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut end = match find(args) {
        Ok(at) => match through(args, at, command, out, err) {
            Ok(end) => end,
            Err(code) => return code,
        },
        Err(failed) => End::failed(failed, false),
    };
    if let Some(line) = &end.line {
        let _ = writeln!(err, "podssh mux: {line}");
    }
    if end.none && args.home().is_some() {
        end.ended.code = EX_UNAVAILABLE;
    }
    if let Some(file) = &args.result {
        outcome::write(file, &end.ended, end.sent, err);
    }
    end.ended.code
}

impl End {
    fn failed(failed: Failed, sent: bool) -> End {
        let none = failed.why.code == "not_running";
        let ended = Ended { code: failed.code, signal: None, lost: false, why: Some(failed.why) };
        End { ended, line: Some(failed.line), sent, none }
    }
}

/// `command` through the engine at `at`, with this process's streams; the
/// exit code where this process could start no thread.
fn through(args: &MuxArgs, at: Found, command: &str, out: &mut dyn Write, err: &mut dyn Write) -> Result<End, i32> {
    let Some(runtime) = runtime(err) else { return Err(NO_RUNTIME) };
    let (host, stdin) = (args.host().to_string(), !args.ssh.stdin_null);
    let ask = Exec { command: command.to_string(), told: true, pty: None, within: args.within };
    let (tell, mut events) = mpsc::channel::<Event>(16);
    let unread = Arc::new(Notify::new());
    let nobody_reads = unread.clone();
    let carrying = move || {
        let end = runtime.block_on(async {
            tokio::select! {
                end = carry(&at, &host, ask, stdin, &tell) => end,
                end = unread_for(&nobody_reads, UNREAD_WAIT) => end,
            }
        });
        let _ = tell.blocking_send(Event::Done(end));
        // The thread of stdin may still wait on a read.
        runtime.shutdown_background();
    };
    if let Err(e) = std::thread::Builder::new().name("mux-stream".into()).spawn(carrying) {
        let _ = writeln!(err, "podssh mux: no thread for the stream: {}", podssh_ws::text::said(&e));
        return Err(NO_RUNTIME);
    }
    let mut unwritten = None;
    loop {
        match events.blocking_recv() {
            Some(Event::Stdout(data)) => {
                let wrote = out.write_all(&data).and_then(|()| out.flush());
                if wrote.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe) {
                    unread.notify_one();
                }
                outcome::keep_unwritten(&mut unwritten, wrote);
            }
            Some(Event::Stderr(data)) => {
                let _ = err.write_all(&data).and_then(|()| err.flush());
            }
            Some(Event::Said(line)) => {
                let _ = writeln!(err, "podssh mux: {line}");
            }
            Some(Event::Done(mut end)) => {
                outcome::unwritten(&mut end.ended, &mut end.line, unwritten);
                return Ok(end);
            }
            None => return Err(NO_RUNTIME),
        }
    }
}

/// The end of a command whose output nobody reads, `wait` after its reader
/// went: the stream closes, and the engine ends the command.
async fn unread_for(gone: &Notify, wait: Duration) -> End {
    gone.notified().await;
    tokio::time::sleep(wait).await;
    let line = format!("stdout was closed, and no exit status came within {} s", wait.as_secs());
    let why = Why::new(line.clone(), "output_closed", "retry");
    End::failed(Failed { code: EXIT_FAILURE, line, why }, true)
}

/// The stream's side of `exec`: the request and stdin one way, the frames
/// the other, side by side: neither waits for the other.
///
/// A process of a home may end or change under a command that was not sent
/// yet: nothing ran, so the command is asked again, with the input that the
/// first one had. A command that was sent is never asked again.
async fn carry(at: &Found, host: &str, ask: Exec, stdin: bool, tell: &mpsc::Sender<Event>) -> End {
    let mut input = if stdin { stdin_reader() } else { None };
    let mut kept = Some(frame::encode(Kind::Request, &frame::request(&Op::Exec(ask))));
    if let (None, Some(kept)) = (&input, &mut kept) {
        kept.extend(frame::encode(Kind::StdinEof, &[]));
    }
    let until = tokio::time::Instant::now() + REPLY_WAIT;
    loop {
        let end = attempt(at, host, &mut input, &mut kept, tell).await;
        let again = matches!(at, Found::Machine(..)) && kept.is_some() && tokio::time::Instant::now() < until;
        match end {
            Ok(end) => return end,
            Err(_) if again => tokio::time::sleep(Duration::from_millis(50)).await,
            Err(end) => return end,
        }
    }
}

/// How much of the input is kept for a second try.
const KEEP: usize = 4 << 20;

/// One try of [`carry`]: an error is an end of the stream before the command
/// was sent. `kept` holds what went so far, and nothing once a second try
/// could not be the same.
async fn attempt(
    at: &Found,
    host: &str,
    input: &mut Option<mpsc::Receiver<Vec<u8>>>,
    kept: &mut Option<Vec<u8>>,
    tell: &mpsc::Sender<Event>,
) -> Result<End, End> {
    let stream = match reach(at, host).await {
        Ok(stream) => stream,
        Err(failed) => return Ok(End::failed(failed, false)),
    };
    let (mut rd, mut wr) = tokio::io::split(stream);
    if let Err(e) = wr.write_all(kept.as_deref().unwrap_or_default()).await {
        return Err(End::failed(Failed::none(host, &format!("{at}: {}", podssh_ws::text::said(&e))), false));
    }
    let kept = std::cell::RefCell::new(kept);
    let up = async {
        if let Some(pieces) = input.as_mut() {
            loop {
                let data = pieces.recv().await;
                let frame = match &data {
                    Some(data) => frame::encode(Kind::Stdin, data),
                    None => frame::encode(Kind::StdinEof, &[]),
                };
                // Kept before it goes: a write that fails loses nothing.
                let mut kept = kept.borrow_mut();
                match kept.as_mut() {
                    Some(all) if all.len() + frame.len() <= KEEP => all.extend(&frame),
                    _ => **kept = None,
                }
                drop(kept);
                if wr.write_all(&frame).await.is_err() || data.is_none() {
                    break;
                }
            }
        }
        std::future::pending::<()>().await
    };
    tokio::pin!(up);
    let mut frames = Frames::default();
    let (mut sent, mut replied) = (false, false);
    loop {
        // Until the reply the engine says every few seconds why it waits.
        let limit = if replied { Duration::MAX / 4 } else { REPLY_WAIT };
        let got = tokio::select! {
            () = &mut up => continue,
            got = tokio::time::timeout(limit, frames.next(&mut rd)) => got,
        };
        let event = match got {
            Err(_) => return Ok(End::failed(Failed::of(no_reply(host), EXIT_FAILURE), sent)),
            Ok(Ok(Some((Kind::Stdout, data)))) => Event::Stdout(data),
            Ok(Ok(Some((Kind::Stderr, data)))) => Event::Stderr(data),
            Ok(Ok(Some((Kind::Message, data)))) => {
                Event::Said(podssh_ws::text::one_line(&String::from_utf8_lossy(&data)))
            }
            Ok(Ok(Some((Kind::Sent, _)))) => {
                sent = true;
                **kept.borrow_mut() = None;
                continue;
            }
            Ok(Ok(Some((Kind::Reply, body)))) if !replied => match frame::parse_reply(&body) {
                Ok(_) => {
                    (sent, replied) = (true, true);
                    **kept.borrow_mut() = None;
                    continue;
                }
                // A refusal: nothing went.
                Err((code, why)) => return Ok(End::failed(said_no(&body, host, code, &why), false)),
            },
            Ok(Ok(Some((Kind::Exit, data)))) if replied => match Ended::parse(&data) {
                Some(ended) => {
                    let said = ended.why.as_ref().filter(|why| why.code != frame::NO_STATUS);
                    let line = said.map(|why| why.text.clone());
                    // A server that refused the command ran nothing.
                    let sent = ended.why.as_ref().is_none_or(|why| why.code != "command_refused");
                    return Ok(End { ended, line, sent, none: false });
                }
                None => return Ok(End::failed(Failed::of(no_protocol(host, at), EXIT_FAILURE), sent)),
            },
            Ok(_) if !replied && !sent => {
                return Err(End::failed(Failed::of(no_protocol(host, at), EXIT_FAILURE), false));
            }
            Ok(_) => {
                let line = format!("the mux of {host} ended before the command's status");
                let why = Why::new(line.clone(), "connection_lost", "retry");
                let mut end = End::failed(Failed { code: EXIT_FAILURE, line, why }, true);
                end.ended.lost = true;
                return Ok(end);
            }
        };
        // stdin goes on while the reader of stdout takes its time.
        let telling = tell.send(event);
        tokio::pin!(telling);
        tokio::select! {
            () = &mut up => {}
            _ = &mut telling => {}
        }
    }
}

/// stdin, read on a thread of its own, as a console, a pipe of Windows or a
/// file cannot be waited on; `None` when no thread starts.
fn stdin_reader() -> Option<mpsc::Receiver<Vec<u8>>> {
    let (tx, rx) = mpsc::channel::<Vec<u8>>(4);
    let reader = move || {
        let mut stdin = std::io::stdin();
        let mut buf = vec![0u8; CHUNK];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => {
                    if tx.blocking_send(buf[..n].to_vec()).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    };
    std::thread::Builder::new().name("mux-stdin".into()).spawn(reader).ok().map(|_| rx)
}
