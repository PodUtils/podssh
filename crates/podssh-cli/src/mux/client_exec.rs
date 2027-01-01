//! `exec` of the engine's client: one command on the local stream. The stream
//! has a thread of its own ([`carry`]), and the command's output is written
//! from this one, so that a reader of stdout that stops never keeps this
//! program from sending stdin.

mod exchange;
#[cfg(all(test, unix))]
mod tests;

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::EXIT_FAILURE;
use tokio::sync::{mpsc, Notify};

use self::exchange::attempt;
use super::client::{ask_before, code_of, find, request, Failed, Found, Patience};
use super::frame::{self, Ended, Exec, Kind, Op, Why};
use super::{outcome, runtime, MuxArgs, NO_RUNTIME};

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
}

/// `exec`: COMMAND through the engine; its exit status, or 255.
pub(super) fn exec(args: &MuxArgs, command: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    // The one name of the command here, in the mux and in what a drain says.
    let id = args.id.clone().unwrap_or_else(|| format!("{:016x}", rand::random::<u64>()));
    let mut end = match find(args) {
        Ok(at) => through(args, at, command, &id, out, err),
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
        End { ended, line: Some(failed.line), sent }
    }
}

/// `command` through the engine at `at`, with this process's streams.
fn through(args: &MuxArgs, at: Found, command: &str, id: &str, out: &mut dyn Write, err: &mut dyn Write) -> End {
    let none = |why: &str| End::failed(Failed::of(why.to_string(), NO_RUNTIME), false);
    let Some(runtime) = runtime(err) else { return none("no async runtime") };
    let (host, stdin) = (args.host().to_string(), !args.ssh.stdin_null);
    let (command, id) = (command.to_string(), Some(id.to_string()));
    let ask = Exec { command, told: true, answers: true, pty: None, within: args.within, id };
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
                end = carry(&at, patience, &host, ask, stdin, &tell) => end,
                end = unread_for(&nobody_reads, UNREAD_WAIT) => end,
            }
        });
        let _ = tell.blocking_send(Event::Done(end));
        // The thread of stdin may still wait on a read.
        runtime.shutdown_background();
    };
    if let Err(e) = std::thread::Builder::new().name("mux-stream".into()).spawn(carrying) {
        return none(&format!("no thread for the stream: {}", podssh_ws::text::said(&e)));
    }
    let mut unwritten = None;
    loop {
        match events.blocking_recv() {
            Some(Event::Stdout(data)) => {
                let wrote = out.write_all(&data).and_then(|()| out.flush());
                if wrote.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::TimedOut) {
                    return output_late();
                }
                if wrote.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe) {
                    unread.notify_one();
                }
                outcome::keep_unwritten(&mut unwritten, wrote);
            }
            Some(Event::Stderr(data)) => {
                if err
                    .write_all(&data)
                    .and_then(|()| err.flush())
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::TimedOut)
                {
                    return output_late();
                }
            }
            Some(Event::Said(line)) => {
                let _ = writeln!(err, "podssh mux: {line}");
            }
            Some(Event::Done(mut end)) => {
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
    tell: &mpsc::Sender<Event>,
) -> End {
    let mut input = if stdin { stdin_reader() } else { None };
    let mut first = frame::encode(Kind::Request, &ask);
    if input.is_none() {
        first.extend(frame::encode(Kind::StdinEof, &[]));
    }
    let mut kept = Some(first);
    let again = matches!(at, Found::Machine(home, _) if home.may_start());
    loop {
        match attempt(at, &mut patience, host, &mut input, &mut kept, tell).await {
            Ok(end) => return end,
            Err(_) if again && kept.is_some() && patience.lasts() => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(end) => return *end,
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
        &Op::Exec(Exec { command: command.into(), told: true, answers: true, pty: None, within: None, id: None }),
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
        let end = tokio::select! {
            _=upload=>unreachable!(),
            result=exchange::tracked(stream,&at,&mut patience,host,&mut input,&mut kept,&tx,sent)=>result.unwrap_or_else(|e|*e),
        };
        let _ = tx.send(Event::Done(end)).await;
    };
    let drain = async {
        while let Some(event) = events.recv().await {
            let (data, err) = match event {
                Event::Said(_) => continue,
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
            };
            facts::output(data.len(), err);
            let _ = sink.send((data, err)).await;
        }
        Err("mux stream ended".into())
    };
    tokio::join!(run, drain).1
}
