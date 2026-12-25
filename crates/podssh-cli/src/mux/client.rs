//! The client of the engine: `start` sends the engine into the background
//! ([`super::engine`]), and `exec`, `forward`, `check`, `stop` and `list` ask
//! it on its local stream ([`super::local`]), in frames ([`super::frame`]).
//! It is the client of Windows, and that of each system for a mux of a home.
//!
//! `exec` ([`carry`]) has its stream on a thread of its own, and writes the
//! command's output from this one, so that a reader of stdout that stops
//! never keeps this program from sending stdin.

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::{Log, EXIT_FAILURE};
use serde_json::{Map, Value};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

use super::frame::{self, Ended, Exec, Frames, Kind, Op, Why};
use super::local::{self, Home, Site};
use super::{no_mux, outcome, place, runs_already, runtime, turn, MuxArgs, Spec, ASK_WAIT, NO_RUNTIME};
use crate::exitmap::sysexits::{EX_NOPERM, EX_UNAVAILABLE};
use crate::pager::Tty;
use crate::relay_settings::Refusal;
use crate::ssh::control::Persist;
use crate::ssh::resolve::{self, Env};

/// How long a client waits for a reply, or for the next line that says why
/// it waits.
const REPLY_WAIT: Duration = Duration::from_secs(60);
/// The size of each read of stdin.
const CHUNK: usize = 32 * 1024;

/// `start`: 0 at once when the host's mux answers; else the engine, in the
/// background once its connection is up, and its place on stdout.
pub(super) fn start(args: &MuxArgs, _tty: Tty, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if let Err(refusal) = crate::pipe::listen::allowed() {
        return refusal.report("mux", err);
    }
    let host = args.host().to_string();
    let idle = match args.persist() {
        Ok(Persist::Seconds(n)) => Some(Duration::from_secs(n)),
        Ok(_) => None,
        Err(why) => return Refusal::usage(why).report("mux", err),
    };
    if let Err(refusal) = crate::pins::apply(args.ssh.relay_addr.as_deref()) {
        return refusal.report("mux", err);
    }
    let mut ssh = args.ssh.clone();
    ssh.no_command = true;
    let resolved = match resolve::resolve_or_refuse(&ssh, &Env::from_process()) {
        Ok(resolved) => resolved,
        Err(refusal) => return refusal.report("mux", err),
    };
    let site = match args.home() {
        None => Site::Own,
        Some(dir) => match Home::make(&dir) {
            Ok(home) => Site::Home(home),
            Err(e) => {
                let why = format!("the home {}: {}", dir.display(), podssh_ws::text::said(&e));
                return Refusal::config(why).report("mux", err);
            }
        },
    };
    let key = place::key(&host);
    let at = match local::place(&site, &key) {
        Ok(at) => at,
        Err(e) => return no_place(&e, err),
    };
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    if !crate::detach::is_child() {
        // Two starts at once take turns (T-1182): the first holds this until
        // its engine says ready, so the second's `Check` finds that engine.
        let _turn = match local::turn_place(&site, &key) {
            Ok(place) => match turn::wait(&host, &place, args.ssh.verbose > 0, err) {
                Ok(held) => held,
                Err(code) => return code,
            },
            Err(why) => {
                if args.ssh.verbose > 0 {
                    let _ = writeln!(err, "podssh mux: {why}; this start waits for no other");
                }
                None
            }
        };
        if let Some((pid, _)) = runtime.block_on(pid_of(&at, &host)) {
            let _ = writeln!(err, "{}", runs_already(args, pid, None));
            let _ = writeln!(out, "{at}");
            return 0;
        }
        drop(runtime);
        let code = crate::detach::start("mux", false, None, err);
        if code == 0 {
            let _ = writeln!(out, "{at}");
        }
        return code;
    }
    for note in &resolved.notes {
        let _ = writeln!(err, "podssh mux: {note}");
    }
    let log = Arc::new(Log::new(resolved.options.log_level));
    let ahead = args.ahead.unwrap_or(podssh_ssh::warm::sessions::AHEAD);
    let (once, home) = (args.no_reconnect, args.home().is_some());
    let plan = super::engine::Plan { resolved, log, place: at, host, idle, ahead, once, home };
    // On the heap: the future of a road is large.
    let code = runtime.block_on(Box::pin(super::engine::serve(plan, err)));
    runtime.shutdown_background();
    code
}

/// The line of a place that has no name, as this process's user cannot be
/// read, and its code.
fn no_place(e: &std::io::Error, err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "podssh mux: {}", podssh_ws::text::said(e));
    EX_UNAVAILABLE
}

/// Where a mux is found.
#[derive(Clone)]
enum Found {
    /// The place of a mux of one host.
    At(String),
    /// A machine of a home. Its process may start or change just now, so a
    /// client waits for one that takes it.
    Machine(super::home::place::Home, String),
}

impl From<&str> for Found {
    fn from(at: &str) -> Found {
        Found::At(at.to_string())
    }
}

impl std::fmt::Display for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Found::At(at) => f.write_str(at),
            Found::Machine(home, _) => write!(f, "{}", home.dir.display()),
        }
    }
}

/// A local stream to a mux.
type Stream = Box<dyn super::home::wire::Duplex>;

/// Where the mux of `args` listens, for a client; the end of the run, said,
/// where there is no such place.
fn find(args: &MuxArgs) -> Result<Found, Failed> {
    let host = args.host();
    // A machine of the home by its name.
    if let Some((home, name)) = args.home().and_then(|dir| super::home::client::machine_of(&dir, host)) {
        return Ok(Found::Machine(home, name));
    }
    let site = match args.home() {
        None => Site::Own,
        Some(dir) => match Home::find(&dir) {
            Ok(home) => Site::Home(home),
            Err(e) => {
                let why = format!("the home {}: {}", dir.display(), podssh_ws::text::said(&e));
                return Err(Failed::none(host, &why));
            }
        },
    };
    local::place(&site, &place::key(host)).map(|at| Found::from(at.as_str())).map_err(|e| Failed {
        code: EX_UNAVAILABLE,
        line: podssh_ws::text::said(&e),
        why: Why::new(podssh_ws::text::said(&e), "internal", "retry"),
    })
}

/// A run of a client that got nothing from a mux: its exit code, its line,
/// and why in the words of the contract.
struct Failed {
    code: i32,
    line: String,
    why: Why,
}

impl Failed {
    /// Nothing serves the mux of `host`.
    fn none(host: &str, why: &str) -> Failed {
        let line = no_mux(host, why);
        Failed { code: EXIT_FAILURE, why: Why::new(line.clone(), "not_running", "retry"), line }
    }

    fn of(line: String, code: i32) -> Failed {
        Failed { code, why: Why::new(line.clone(), "internal", "retry"), line }
    }

    fn say(&self, args: &MuxArgs, err: &mut dyn Write) -> i32 {
        let _ = writeln!(err, "podssh mux: {}", self.line);
        self.code(args)
    }

    /// The exit code: with a home, the contract's 69 where nothing runs.
    fn code(&self, args: &MuxArgs) -> i32 {
        match (self.why.code.as_str(), args.home()) {
            ("not_running", Some(_)) => EX_UNAVAILABLE,
            _ => self.code,
        }
    }
}

/// The local stream to `found`, whose server must run as this user.
async fn reach(found: &Found, host: &str) -> Result<Stream, Failed> {
    let at = match found {
        Found::At(at) => at,
        Found::Machine(home, name) => {
            let reached = super::home::client::reach(home, name, REPLY_WAIT).await;
            return reached.map(|talk| talk.stream).map_err(|fail| Failed {
                code: fail.exit,
                line: fail.text.clone(),
                why: Why::new(fail.text, fail.code, fail.kind.word()),
            });
        }
    };
    match tokio::time::timeout(ASK_WAIT, local::connect(at)).await {
        Ok(Ok(stream)) => Ok(Box::new(stream)),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            Err(Failed::of(podssh_ws::text::said(&e), EX_NOPERM))
        }
        Ok(Err(e)) => Err(Failed::none(host, &format!("{at}: {}", podssh_ws::text::said(&e)))),
        Err(_) => Err(Failed::none(host, &format!("{at} gave no answer within {} s", ASK_WAIT.as_secs()))),
    }
}

/// The refusal of a request, from the reply that says no.
fn said_no(body: &[u8], host: &str, code: i32, text: &str) -> Failed {
    let line = format!("the mux of {host}: {text}");
    let why = frame::refusal(body).unwrap_or_else(|| Why::new(text, "internal", "retry"));
    Failed { code, line, why }
}

/// A short request and its reply.
async fn ask(at: &Found, host: &str, op: &Op) -> Result<Map<String, Value>, Failed> {
    let mut stream = reach(at, host).await?;
    if let Err(e) = frame::write(&mut stream, Kind::Request, &frame::request(op)).await {
        return Err(Failed::none(host, &format!("{at}: {}", podssh_ws::text::said(&e))));
    }
    match tokio::time::timeout(REPLY_WAIT, Frames::default().next(&mut stream)).await {
        Ok(Ok(Some((Kind::Reply, body)))) => {
            frame::parse_reply(&body).map_err(|(code, why)| said_no(&body, host, code, &why))
        }
        Ok(_) => Err(Failed::of(no_protocol(host, at), EXIT_FAILURE)),
        Err(_) => Err(Failed::of(no_reply(host), EXIT_FAILURE)),
    }
}

fn no_protocol(host: &str, at: &Found) -> String {
    format!("the mux of {host} on {at} gave no reply of this protocol")
}

fn no_reply(host: &str) -> String {
    format!("the mux of {host} gave no reply within {} s", REPLY_WAIT.as_secs())
}

/// `op` of the mux of `args`, and what `yes` makes of the reply.
fn asked(args: &MuxArgs, op: &Op, err: &mut dyn Write, yes: impl FnOnce(&str, &Map<String, Value>) -> i32) -> i32 {
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    let done = find(args).and_then(|at| runtime.block_on(ask(&at, args.host(), op)).map(|reply| (at, reply)));
    match done {
        Ok((at, reply)) => yes(&at.to_string(), &reply),
        Err(failed) => failed.say(args, err),
    }
}

/// `forward add` and `rm`.
pub(super) fn forward(args: &MuxArgs, add: bool, spec: &Spec, err: &mut dyn Write) -> i32 {
    asked(args, &Op::Forward { add, spec: spec.clone() }, err, |_, _| 0)
}

/// `check`: `running`, the engine's pid and its place on stdout.
pub(super) fn check(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    asked(args, &Op::Check, err, |at, reply| {
        let pid = reply.get("pid").and_then(Value::as_u64).unwrap_or_default();
        let _ = writeln!(out, "running\t{pid}\t{at}");
        0
    })
}

/// `stop`: the engine ends, and its connection.
pub(super) fn stop(args: &MuxArgs, err: &mut dyn Write) -> i32 {
    asked(args, &Op::Stop, err, |_, _| 0)
}

/// `list`: a line for each mux of the site: its host as `start` named it
/// (else its key), `running` and the pid or `no-answer` and `-`, and its
/// place; four fields with a tab between.
pub(super) fn list(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let none = |err: &mut dyn Write| {
        let _ = writeln!(err, "podssh mux: no mux runs");
        0
    };
    let site = match args.home() {
        None => Site::Own,
        Some(dir) => match Home::find(&dir) {
            Ok(home) => Site::Home(home),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return none(err),
            Err(e) => return no_place(&e, err),
        },
    };
    let found = match local::all(&site) {
        Ok(found) => found,
        Err(e) => {
            let why = podssh_ws::text::said(&e);
            let _ = writeln!(err, "podssh mux: the places of the muxes cannot be read: {why}");
            return EX_UNAVAILABLE;
        }
    };
    if found.is_empty() {
        return none(err);
    }
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    for (key, at) in found {
        let answer = runtime.block_on(pid_of(&at, &key));
        // The engine's host, when it is one line whose place this is.
        let host = answer.as_ref().and_then(|(_, host)| host.as_deref()).filter(|host| {
            let own = local::place(&site, &place::key(host)).is_ok_and(|its| its == at);
            own && !host.chars().any(char::is_control)
        });
        let state = answer.as_ref().map_or_else(|| "no-answer\t-".into(), |(pid, _)| format!("running\t{pid}"));
        let _ = writeln!(out, "{}\t{state}\t{at}", host.unwrap_or(&key));
    }
    0
}

/// The pid of the engine at `at`, within [`ASK_WAIT`], and the host that its
/// `start` named, when it says one.
async fn pid_of(at: &str, host: &str) -> Option<(u64, Option<String>)> {
    let reply = tokio::time::timeout(ASK_WAIT, ask(&Found::from(at), host, &Op::Check)).await.ok()?.ok()?;
    let pid = reply.get("pid").and_then(Value::as_u64)?;
    Some((pid, reply.get("host").and_then(Value::as_str).map(str::to_string)))
}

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
    let carrying = move || {
        let end = runtime.block_on(carry(&at, &host, ask, stdin, &tell));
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
                    let line = ended.why.as_ref().map(|why| why.text.clone());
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
