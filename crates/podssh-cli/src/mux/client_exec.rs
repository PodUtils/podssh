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

use super::client::{ask_before, code_of, find, no_protocol, reach, request, said_no, Failed, Found, Patience};
use super::frame::{self, Ended, Exec, Frames, Kind, Op, Why};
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
    let ask =
        Exec { command: command.to_string(), told: true, pty: None, within: args.within, id: Some(id.to_string()) };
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

/// How much of the input is kept for a second try.
const KEEP: usize = 4 << 20;

fn keep(kept: &mut Option<Vec<u8>>, frame: &[u8]) {
    match kept {
        Some(all) if all.len() + frame.len() <= KEEP => all.extend(frame),
        _ => *kept = None,
    }
}

/// One try of [`carry`]: an error is an end of the stream before the command
/// was sent. `kept` holds what went so far, and nothing once a second try
/// could not be the same.
async fn attempt(
    at: &Found,
    patience: &mut Patience,
    host: &str,
    input: &mut Option<mpsc::Receiver<Vec<u8>>>,
    kept: &mut Option<Vec<u8>>,
    tell: &mpsc::Sender<Event>,
) -> Result<End, Box<End>> {
    let mut say = |line: String| drop(tell.try_send(Event::Said(line)));
    let stream = match reach(at, host, patience, &mut say).await {
        Ok(stream) => stream,
        Err(failed) => return Ok(End::failed(failed, false)),
    };
    exchange(stream, at, patience, host, input, kept, tell).await
}

async fn exchange(
    stream: super::client::Stream,
    at: &Found,
    patience: &mut Patience,
    host: &str,
    input: &mut Option<mpsc::Receiver<Vec<u8>>>,
    kept: &mut Option<Vec<u8>>,
    tell: &mpsc::Sender<Event>,
) -> Result<End, Box<End>> {
    let (mut rd, mut wr) = tokio::io::split(stream);
    let first = kept.clone().unwrap_or_default();
    let kept = std::cell::RefCell::new(kept);
    // A command can end before its input is written, and the stream with it:
    // what the engine said before decides whether it ran, never a write.
    let unwritten = std::cell::RefCell::new(None);
    let submitted = std::cell::Cell::new(false);
    let up = async {
        submitted.set(true);
        if let Err(e) = wr.write_all(&first).await {
            *unwritten.borrow_mut() = Some(e);
            return std::future::pending::<()>().await;
        }
        while let Some(pieces) = input.as_mut() {
            let data = pieces.recv().await;
            let frame = match &data {
                Some(data) => frame::encode(Kind::Stdin, data),
                None => frame::encode(Kind::StdinEof, &[]),
            };
            // Kept before it goes: a write that fails loses nothing.
            keep(&mut kept.borrow_mut(), &frame);
            if data.is_none() {
                *input = None;
            }
            if wr.write_all(&frame).await.is_err() {
                break;
            }
        }
        std::future::pending::<()>().await
    };
    tokio::pin!(up);
    let mut frames = Frames::default();
    let (mut sent, mut replied) = (false, false);
    loop {
        // Until the reply, which follows the request at once, the engine says
        // every few seconds why it waits. What it said comes before the end
        // of the patience: a program that stood still finds both at once.
        // Reaching the mux can use the whole budget. A ready writer must
        // not submit the first byte after that wait has expired.
        let got = if (replied || !submitted.get()) && patience.bounded() && !patience.lasts() {
            Err(())
        } else {
            tokio::select! {
                biased;
                got = frames.next(&mut rd) => Ok(got),
                () = &mut up => continue,
                () = tokio::time::sleep_until(patience.next()), if !replied || patience.bounded() => Err(()),
            }
        };
        patience.heard_if(matches!(got, Ok(Ok(Some(_)))));
        let event = match got {
            Err(()) => match patience.due() {
                Ok(Some(line)) => Event::Said(line),
                Ok(None) => continue,
                Err(failed) if sent || submitted.get() => {
                    let line = format!("{}; the command may have run", failed.line);
                    let why = Why::new(line.clone(), "no_answer", outcome::UNKNOWN);
                    return Ok(End::failed(Failed { code: EXIT_FAILURE, line, why }, true));
                }
                Err(failed) => return Ok(End::failed(failed, false)),
            },
            Ok(Ok(Some((Kind::Stdout, data)))) if replied => Event::Stdout(data),
            Ok(Ok(Some((Kind::Stderr, data)))) if replied => Event::Stderr(data),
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
                // Only an explicit refusal establishes that nothing went.
                Err((code, why))
                    if serde_json::from_slice::<serde_json::Value>(&body).is_ok_and(|reply| reply["ok"] == false) =>
                {
                    return Ok(End::failed(said_no(&body, host, code, &why), false));
                }
                Err(_) => return Ok(uncertain(host, at)),
            },
            Ok(Ok(Some((Kind::Exit, data)))) if replied => match Ended::parse(&data) {
                Some(ended) => {
                    let said = ended.why.as_ref().filter(|why| why.code != frame::NO_STATUS);
                    let line = said.map(|why| why.text.clone());
                    // A server that refused the command ran nothing.
                    let sent = ended.why.as_ref().is_none_or(|why| why.code != "command_refused");
                    return Ok(End { ended, line, sent });
                }
                None => return Ok(uncertain(host, at)),
            },
            // Only a clean EOF before the send marker can establish non-delivery.
            Ok(Ok(None)) if !replied && !sent && (cfg!(unix) || !submitted.get()) => {
                let failed = match unwritten.borrow_mut().take() {
                    Some(e) => Failed::none(host, &format!("{at}: {}", podssh_ws::text::said(&e))),
                    None => Failed::ended(host),
                };
                return Err(Box::new(End::failed(failed, false)));
            }
            Ok(_) => {
                let line = format!("the mux of {host} ended before the command's status");
                let why = Why::new(line.clone(), "connection_lost", outcome::UNKNOWN);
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
            result = &mut telling => if result.is_err() { return Ok(uncertain(host, at)); }
        }
    }
}

/// A malformed answer proves neither refusal nor completion. In particular
/// it must not take the retry path for a stream closed before Sent.
fn uncertain(host: &str, at: &Found) -> End {
    let line = no_protocol(host, at);
    let why = Why::new(line.clone(), "connection_lost", outcome::UNKNOWN);
    End::failed(Failed { code: EXIT_FAILURE, line, why }, true)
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    /// A command that ends with its input unread ran once: the broken write of
    /// that input is no reason to send it again.
    #[tokio::test]
    async fn a_command_that_ends_before_its_input_is_not_sent_again() {
        let dir = std::env::temp_dir().join(format!("podssh-mux-once-{:016x}", rand::random::<u64>()));
        podssh_relay::cache::private_dir(&dir).unwrap();
        let path = dir.join("s").to_str().unwrap().to_string();
        let engine = tokio::net::UnixListener::bind(&path).unwrap();
        let ran = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = ran.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = engine.accept().await {
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = stream.read(&mut [0; 64]).await;
                let end = Ended { code: 7, signal: None, lost: false, why: None };
                let reply = frame::ok(serde_json::Map::new());
                for (kind, body) in [(Kind::Sent, vec![]), (Kind::Reply, reply), (Kind::Exit, end.encode(true))] {
                    frame::write(&mut stream, kind, &body).await.unwrap();
                }
            }
        });
        // More than a socket holds: the write breaks in its middle.
        let mut kept = Some([frame::encode(Kind::Request, b"{}"), vec![0; 3 << 20]].concat());
        let (tell, _events) = mpsc::channel(16);
        let mut patience = Patience::new("box1", None);
        let end = attempt(&Found::At(path), &mut patience, "box1", &mut None, &mut kept, &tell).await;
        let end = end.map_err(|end| end.line).expect("it was sent, and is over");
        assert_eq!((end.ended.code, end.sent, kept.is_none()), (7, true, true), "{:?}", end.line);
        assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Output is evidence of execution even if the peer omitted its send marker.
    #[tokio::test]
    async fn output_before_the_reply_never_allows_replay() {
        let dir = std::env::temp_dir().join(format!("podssh-mux-output-{:016x}", rand::random::<u64>()));
        podssh_relay::cache::private_dir(&dir).unwrap();
        let path = dir.join("s");
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let peer = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            Frames::default().next(&mut stream).await.unwrap().unwrap();
            frame::write(&mut stream, Kind::Stdout, b"done").await.unwrap();
        });
        let mut kept = Some(frame::encode(Kind::Request, b"{}"));
        let (tell, _events) = mpsc::channel(4);
        let at = Found::At(path.to_str().unwrap().into());
        let mut patience = Patience::new("box", Some(Duration::from_secs(2)));
        let result = attempt(&at, &mut patience, "box", &mut None, &mut kept, &tell).await;
        peer.await.unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        let end = result.map_err(|retry| retry.line).expect("an uncertain result is final");
        assert!(end.sent && end.ended.lost);
        assert_eq!(end.ended.why.unwrap().kind, outcome::UNKNOWN);
    }
    #[tokio::test(start_paused = true)]
    async fn an_expired_budget_sends_no_request() {
        let (socket, mut peer) = tokio::io::duplex(1024);
        let at = Found::At("mux".into());
        let (tell, _events) = mpsc::channel(4);
        let mut kept = Some(frame::encode(Kind::Request, b"{}"));
        let mut patience = Patience::for_exec("box", Some(Duration::from_secs(1)), None);
        tokio::time::advance(Duration::from_secs(1)).await;
        let result = exchange(Box::new(socket), &at, &mut patience, "box", &mut None, &mut kept, &tell).await;
        let end = result.map_err(|retry| retry.line).expect("final timeout");
        let received = Frames::default().next(&mut peer).await.unwrap();
        assert_eq!((received, end.sent, end.ended.code), (None, false, 75));
    }

    /// The request reached the mux. Its send marker could be in flight when
    /// the deadline expires, so the caller cannot certify non-delivery.
    #[tokio::test]
    async fn silence_after_submission_is_unknown() {
        let dir = std::env::temp_dir().join(format!("podssh-mux-late-{:016x}", rand::random::<u64>()));
        podssh_relay::cache::private_dir(&dir).unwrap();
        let path = dir.join("s");
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let peer = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            assert!(Frames::default().next(&mut stream).await.unwrap().is_some());
            stream.read(&mut [0]).await.unwrap()
        };
        let at = Found::At(path.to_str().unwrap().into());
        let (tell, _events) = mpsc::channel(4);
        let mut kept = Some(frame::encode(Kind::Request, b"{}"));
        let mut patience = Patience::new("box", Some(Duration::ZERO));
        let mut input = None;
        let ask = attempt(&at, &mut patience, "box", &mut input, &mut kept, &tell);
        let (result, eof) = tokio::join!(ask, peer);
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(eof, 0);
        let end = result.map_err(|retry| retry.line).expect("no replay after submission");
        assert!(end.sent);
        assert_eq!(end.ended.why.unwrap().kind, outcome::UNKNOWN);
    }
}
