//! `exec` of the engine's client: one command on the local stream. The stream
//! has a thread of its own ([`carry`]), and the command's output is written
//! from this one, so that a reader of stdout that stops never keeps this
//! program from sending stdin.

use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::EXIT_FAILURE;
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, Notify};

use super::client::{code_of, find, no_protocol, reach, request, said_no, Failed, Found, Patience};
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
    let mut end = match find(args) {
        Ok(at) => through(args, at, command, out, err),
        Err(failed) => End::failed(failed, false),
    };
    if let Some(line) = &end.line {
        let _ = writeln!(err, "podssh mux: {line}");
    }
    if let (Some(why), false) = (&end.ended.why, end.sent) {
        end.ended.code = code_of(args, why, end.ended.code);
    }
    match &args.result {
        Some(file) => outcome::write(file, &end.ended, end.sent, err),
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
fn through(args: &MuxArgs, at: Found, command: &str, out: &mut dyn Write, err: &mut dyn Write) -> End {
    let none = |why: &str| End::failed(Failed::of(why.to_string(), NO_RUNTIME), false);
    let Some(runtime) = runtime(err) else { return none("no async runtime") };
    let (host, stdin) = (args.host().to_string(), !args.ssh.stdin_null);
    let ask = Exec { command: command.to_string(), told: true, pty: None, within: args.within };
    let ask = request(args, &Op::Exec(ask));
    let within = args.within.map(Duration::from_secs);
    let (tell, mut events) = mpsc::channel::<Event>(16);
    let unread = Arc::new(Notify::new());
    let nobody_reads = unread.clone();
    let carrying = move || {
        let end = runtime.block_on(async {
            tokio::select! {
                end = carry(&at, Patience::new(&host, within), &host, ask, stdin, &tell) => end,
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
/// first one had. A command that was sent is never asked again.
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
    loop {
        match attempt(at, &mut patience, host, &mut input, &mut kept, tell, None).await {
            Ok(end) => return end,
            Err(_) if matches!(at, Found::Machine(..)) && kept.is_some() && patience.lasts() => {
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
    progress: Option<&std::cell::Cell<bool>>,
) -> Result<End, Box<End>> {
    let mut say = |line: String| drop(tell.try_send(Event::Said(line)));
    let stream = match reach(at, host, patience, &mut say).await {
        Ok(stream) => stream,
        Err(failed) => return Ok(End::failed(failed, false)),
    };
    let (mut rd, mut wr) = tokio::io::split(stream);
    let first = kept.clone().unwrap_or_default();
    let kept = std::cell::RefCell::new(kept);
    // A command can end before its input is written, and the stream with it:
    // what the engine said before decides whether it ran, never a write.
    let unwritten = std::cell::RefCell::new(None);
    let up = async {
        // A local deadline may win while the engine's acknowledgement is in flight.
        if let Some(progress) = progress {
            progress.set(true);
        }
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
        let got = tokio::select! {
            biased;
            got = frames.next(&mut rd) => Ok(got),
            () = &mut up => continue,
            () = tokio::time::sleep_until(patience.next()), if !replied => Err(()),
        };
        patience.heard_if(matches!(got, Ok(Ok(Some(_)))));
        // The mux went, and said nothing that is not of its protocol.
        let ended = match &got {
            Ok(Ok(got)) => got.is_none(),
            Ok(Err(e)) => matches!(e.kind(), ErrorKind::BrokenPipe | ErrorKind::ConnectionReset),
            Err(()) => false,
        };
        let event = match got {
            Err(()) => match patience.due() {
                Ok(Some(line)) => Event::Said(line),
                Ok(None) => continue,
                Err(failed) if sent => {
                    let line = format!("{}; the command may have run", failed.line);
                    let why = Why::new(line.clone(), "no_answer", outcome::UNKNOWN);
                    return Ok(End::failed(Failed { code: EXIT_FAILURE, line, why }, true));
                }
                Err(failed) => return Ok(End::failed(failed, false)),
            },
            Ok(Ok(Some((Kind::Stdout, data)))) => Event::Stdout(data),
            Ok(Ok(Some((Kind::Stderr, data)))) => Event::Stderr(data),
            Ok(Ok(Some((Kind::Message, data)))) => {
                Event::Said(podssh_ws::text::one_line(&String::from_utf8_lossy(&data)))
            }
            Ok(Ok(Some((Kind::Sent, _)))) => {
                sent = true;
                if let Some(s) = progress {
                    s.set(true);
                }
                **kept.borrow_mut() = None;
                continue;
            }
            Ok(Ok(Some((Kind::Reply, body)))) if !replied => match frame::parse_reply(&body) {
                Ok(_) => {
                    (sent, replied) = (true, true);
                    if let Some(s) = progress {
                        s.set(true);
                    }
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
                    return Ok(End { ended, line, sent });
                }
                None => return Ok(End::failed(Failed::of(no_protocol(host, at), EXIT_FAILURE), sent)),
            },
            Ok(_) if !replied && !sent => {
                let failed = match unwritten.borrow_mut().take() {
                    Some(e) => Failed::none(host, &format!("{at}: {}", podssh_ws::text::said(&e))),
                    None if ended => Failed::ended(host),
                    None => Failed::of(no_protocol(host, at), EXIT_FAILURE),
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
    let ask = request(&args, &Op::Exec(Exec { command: command.into(), told: true, pty: None, within: None }));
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
        let end = tokio::select! {
            _=upload=>unreachable!(),
            result=attempt(&at,&mut patience,host,&mut input,&mut kept,&tx,Some(sent))=>result.unwrap_or_else(|e|*e),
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[tokio::test]
    async fn cancellation_with_an_unanswered_request_is_unknown() {
        let dir = std::env::temp_dir().join(format!("podssh-mux-pending-{:016x}", rand::random::<u64>()));
        podssh_relay::cache::private_dir(&dir).unwrap();
        let path = dir.join("s");
        let engine = tokio::net::UnixListener::bind(&path).unwrap();
        let found = Found::At(path.to_str().unwrap().to_owned());
        let progress = std::cell::Cell::new(false);
        let mut request = Some(frame::encode(Kind::Request, b"{}"));
        let (tell, _events) = mpsc::channel(1);
        let mut patience = Patience::new("machine", None);
        let mut input = None;
        let client = attempt(&found, &mut patience, "machine", &mut input, &mut request, &tell, Some(&progress));
        let received = async {
            let (mut reader, _) = engine.accept().await.unwrap();
            let (kind, _) = Frames::default().next(&mut reader).await.unwrap().unwrap();
            assert_eq!(kind, Kind::Request);
            assert!(progress.get(), "the engine could already be running the command");
        };
        tokio::select! {
            _ = received => {},
            _ = client => panic!("the engine has sent no response"),
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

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
        let end = attempt(&Found::At(path), &mut patience, "box1", &mut None, &mut kept, &tell, None).await;
        let end = end.map_err(|end| end.line).expect("it was sent, and is over");
        assert_eq!((end.ended.code, end.sent, kept.is_none()), (7, true, true), "{:?}", end.line);
        assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
