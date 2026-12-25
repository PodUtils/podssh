//! `podssh mux` on Windows (T-1082), where `podssh ssh` refuses `-M`, `-S`
//! and `-O`: a control master passes a client's descriptors, which Windows
//! cannot. `start` makes the refusals of the daemon, then runs it in the
//! background (`--detach`, T-380); the daemon is this same command in the
//! child ([`super::win_daemon`]). The others ask the daemon on its named
//! pipe ([`super::win_pipe`]), in frames ([`super::frame`]): `exec` sends
//! stdin and gets stdout, stderr and the status, with no pty.

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::{Log, EXIT_FAILURE};
use serde_json::{Map, Value};
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::windows::named_pipe::NamedPipeClient;
use tokio::sync::mpsc;

use super::frame::{self, Frames, Kind, Op};
use super::win_pipe::{self, OwnerOnly};
use super::{no_mux, place, runs_already, runtime, turn, MuxArgs, Spec, ASK_WAIT, NO_RUNTIME};
use crate::exitmap::sysexits::{EX_NOPERM, EX_UNAVAILABLE};
use crate::pager::Tty;
use crate::relay_settings::Refusal;
use crate::ssh::control::Persist;
use crate::ssh::resolve::{self, Env};

/// How long a client waits for a reply: an `exec`'s comes once the server
/// took the command, over the relay.
const REPLY_WAIT: Duration = Duration::from_secs(60);
/// The size of each read of stdin.
const CHUNK: usize = 32 * 1024;

/// `start`: 0 at once when the host's mux answers; else the daemon, in the
/// background once its connection is up, and the pipe's name on stdout.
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
    let mut resolved = match resolve::resolve_or_refuse(&ssh, &Env::from_process()) {
        Ok(resolved) => resolved,
        Err(refusal) => return refusal.report("mux", err),
    };
    let binding = match args.mux_key.as_deref().map(|k| super::binding::Binding::new(k, &mut resolved)).transpose() {
        Ok(binding) => binding,
        Err(e) => return e.report("mux", err),
    };
    let pipe = match OwnerOnly::new() {
        Ok(owner) => win_pipe::name(&owner, &win_pipe::key(&host)),
        Err(e) => return no_user(&e, err),
    };
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    if !crate::detach::is_child() {
        // Two starts at once take turns (T-1182): the first holds this until
        // its daemon says ready, so the second's `Check` finds that daemon.
        let _turn = match turn_place(&win_pipe::key(&host)) {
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
        let mut quiet = std::io::sink();
        if let Some((pid, _, live)) = runtime.block_on(pid_of(&pipe, &host, &mut quiet)) {
            if live != binding {
                return super::binding::refusal(err);
            }
            let _ = writeln!(err, "{}", runs_already(args, pid, None));
            let _ = writeln!(out, "{pipe}");
            return 0;
        }
        drop(runtime);
        let code = crate::detach::start("mux", false, None, err);
        if code == 0 {
            let _ = writeln!(out, "{pipe}");
        }
        return code;
    }
    for note in &resolved.notes {
        let _ = writeln!(err, "podssh mux: {note}");
    }
    let log = Arc::new(Log::new(resolved.options.log_level));
    let plan = super::win_daemon::Plan { resolved, log, pipe, host, idle, binding };
    // On the heap: the future of a road is large.
    let code = runtime.block_on(Box::pin(super::win_daemon::serve(plan, err)));
    runtime.shutdown_background();
    code
}

/// The place that stands for the pipe of `key` in the turn's lock
/// (`KEY.lock` beside it): the first directory of the cache's `mux` that
/// podssh can make private; the error says why none can.
fn turn_place(key: &str) -> Result<std::path::PathBuf, String> {
    let mut why = Vec::new();
    for dir in podssh_relay::cache::candidate_dirs() {
        let dir = dir.join("mux");
        match podssh_relay::cache::private_dir(&dir) {
            Ok(()) => return Ok(dir.join(format!("{key}.pipe"))),
            Err(e) => why.push(format!("{}: {}", dir.display(), podssh_ws::text::said(&e))),
        }
    }
    if why.is_empty() {
        why.push(format!("{} is none", podssh_relay::cache::DIR_ENV));
    }
    Err(format!("no directory takes the turn's lock: {}", why.join("; ")))
}

/// `exec`: COMMAND through the daemon; its exit status, or 255.
pub(super) fn exec(args: &MuxArgs, command: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let host = args.host();
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    let op = Op::Exec { command: command.to_string() };
    let code = runtime.block_on(async {
        let mut asked = match ask(args, &op, err).await {
            Ok(asked) => asked,
            Err(code) => return code,
        };
        let mut input = if args.ssh.stdin_null { None } else { stdin_reader() };
        if input.is_none() {
            let _ = frame::write(&mut asked.wr, Kind::StdinEof, &[]).await;
        }
        loop {
            tokio::select! {
                piece = next_piece(&mut input) => match piece {
                    Some(data) => {
                        if frame::write(&mut asked.wr, Kind::Stdin, &data).await.is_err() {
                            input = None;
                        }
                    }
                    None => {
                        input = None;
                        let _ = frame::write(&mut asked.wr, Kind::StdinEof, &[]).await;
                    }
                },
                got = asked.frames.next(&mut asked.rd) => match got {
                    // A reader of stdout that went away, as head does, is no failure.
                    Ok(Some((Kind::Stdout, data))) => {
                        let _ = out.write_all(&data).and_then(|()| out.flush());
                    }
                    Ok(Some((Kind::Stderr, data))) => {
                        let _ = err.write_all(&data).and_then(|()| err.flush());
                    }
                    Ok(Some((Kind::Exit, data))) if frame::status(&data).is_some() => {
                        return frame::status(&data).unwrap_or(EXIT_FAILURE);
                    }
                    _ => {
                        let _ = writeln!(err, "podssh mux: the mux of {host} ended before the command's status");
                        return EXIT_FAILURE;
                    }
                },
            }
        }
    });
    // The thread of stdin may still wait on a read.
    runtime.shutdown_background();
    code
}

/// The next piece of stdin; pending once stdin ended, so that the other
/// side of a `select!` goes on alone.
async fn next_piece(input: &mut Option<mpsc::Receiver<Vec<u8>>>) -> Option<Vec<u8>> {
    match input {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}

/// stdin, read on a thread of its own, as a console or a pipe of Windows
/// cannot be waited on with the pipe; `None` when no thread starts.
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

/// `forward add` and `rm`.
pub(super) fn forward(args: &MuxArgs, add: bool, spec: &Spec, _out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    let op = Op::Forward { add, spec: spec.clone() };
    runtime.block_on(async {
        match ask(args, &op, err).await {
            Ok(_) => 0,
            Err(code) => code,
        }
    })
}

/// `check`: `running`, the daemon's pid and its pipe on stdout.
pub(super) fn check(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    runtime.block_on(async {
        let asked = match ask(args, &Op::Check, err).await {
            Ok(asked) => asked,
            Err(code) => return code,
        };
        let pid = asked.reply.get("pid").and_then(Value::as_u64).unwrap_or_default();
        let _ = writeln!(out, "running\t{pid}\t{}", asked.pipe);
        0
    })
}

/// `stop`: the daemon ends, and its connection.
pub(super) fn stop(args: &MuxArgs, err: &mut dyn Write) -> i32 {
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    runtime.block_on(async {
        match ask(args, &Op::Stop, err).await {
            Ok(_) => 0,
            Err(code) => code,
        }
    })
}

/// `list`: a line for each pipe of a mux of this user's: its host as `start`
/// named it (else its key), `running` and the pid or `no-answer` and `-`,
/// and its name; four fields with a tab between.
pub(super) fn list(out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let prefix = match OwnerOnly::new() {
        Ok(owner) => win_pipe::prefix(&owner),
        Err(e) => return no_user(&e, err),
    };
    let entries = match std::fs::read_dir(r"\\.\pipe\") {
        Ok(entries) => entries,
        Err(e) => {
            let why = podssh_ws::text::said(&e);
            let _ = writeln!(err, "podssh mux: the named pipes of this host cannot be read: {why}");
            return EX_UNAVAILABLE;
        }
    };
    let mut found: Vec<(String, String)> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .map(|name| format!(r"\\.\pipe\{name}"))
        .filter_map(|pipe| pipe.strip_prefix(&prefix).map(|key| (key.to_string(), pipe.clone())))
        .collect();
    found.sort();
    found.dedup();
    if found.is_empty() {
        let _ = writeln!(err, "podssh mux: no mux runs");
        return 0;
    }
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    for (key, pipe) in found {
        let mut quiet = std::io::sink();
        let short = key.split_once('~').map_or(key.as_str(), |(name, _)| name);
        let answer = runtime.block_on(pid_of(&pipe, short, &mut quiet));
        // The daemon's host, when it is one line whose key is the pipe's.
        let host = answer
            .as_ref()
            .and_then(|(_, host, _)| host.as_deref())
            .and_then(|h| place::host_in(h, short))
            .filter(|h| win_pipe::key(h) == key || place::key(h) == key);
        let state = answer.map_or_else(|| "no-answer\t-".into(), |(pid, _, _)| format!("running\t{pid}"));
        let _ = writeln!(out, "{}\t{state}\t{pipe}", host.unwrap_or(key));
    }
    0
}

/// The pid of the daemon on `pipe`, within [`ASK_WAIT`], and the host that
/// its `start` named, when it says one.
async fn pid_of(
    pipe: &str,
    host: &str,
    err: &mut dyn Write,
) -> Option<(u64, Option<String>, Option<super::binding::Binding>)> {
    let asked = tokio::time::timeout(ASK_WAIT, ask_on(pipe, host, &Op::Check, None, err)).await.ok()?.ok()?;
    let pid = asked.reply.get("pid").and_then(Value::as_u64)?;
    let binding = asked.reply.get("binding").cloned().map(serde_json::from_value).transpose().ok()?;
    Some((pid, asked.reply.get("host").and_then(Value::as_str).map(str::to_string), binding))
}

/// The line of a user that cannot be read, and its code.
fn no_user(e: &std::io::Error, err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "podssh mux: this process's user cannot be read: {}", podssh_ws::text::said(e));
    EX_UNAVAILABLE
}

/// A request answered: the pipe, still open for an `exec`, and the reply.
struct Asked {
    pipe: String,
    rd: ReadHalf<NamedPipeClient>,
    wr: WriteHalf<NamedPipeClient>,
    frames: Frames,
    reply: Map<String, Value>,
}

/// `op` of the mux of `host`, or the exit code once the line is said.
async fn ask(args: &MuxArgs, op: &Op, err: &mut dyn Write) -> Result<Asked, i32> {
    let host = args.host();
    let pipe = match OwnerOnly::new() {
        Ok(owner) => win_pipe::name(&owner, &win_pipe::key(host)),
        Err(e) => return Err(no_user(&e, err)),
    };
    ask_on(&pipe, host, op, args.mux_key.as_ref().and(args.ssh.destination.as_deref()), err).await
}

/// `op` on `pipe`, whose server must run as this user.
async fn ask_on(pipe: &str, host: &str, op: &Op, destination: Option<&str>, err: &mut dyn Write) -> Result<Asked, i32> {
    let owner = match OwnerOnly::new() {
        Ok(owner) => owner,
        Err(e) => return Err(no_user(&e, err)),
    };
    let client = match tokio::time::timeout(ASK_WAIT, win_pipe::open(&owner, pipe)).await {
        Ok(Ok(client)) => client,
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let _ = writeln!(err, "podssh mux: {}", podssh_ws::text::said(&e));
            return Err(EX_NOPERM);
        }
        Ok(Err(e)) => return Err(no_mux(host, &format!("{pipe}: {}", podssh_ws::text::said(&e)), err)),
        Err(_) => return Err(no_mux(host, &format!("{pipe} gave no answer within {} s", ASK_WAIT.as_secs()), err)),
    };
    let (mut rd, mut wr) = tokio::io::split(client);
    // A shortened host (also used by list) is never a valid mux handle.
    let request = if destination.is_none() && place::key(host) != host {
        frame::request(op)
    } else {
        serde_json::json!({
            "schema": 2, "key": host, "destination": destination, "request": frame::request_value(op),
        })
        .to_string()
        .into_bytes()
    };
    if let Err(e) = frame::write(&mut wr, Kind::Request, &request).await {
        return Err(no_mux(host, &format!("{pipe}: {}", podssh_ws::text::said(&e)), err));
    }
    let mut frames = Frames::default();
    match tokio::time::timeout(REPLY_WAIT, frames.next(&mut rd)).await {
        Ok(Ok(Some((Kind::Reply, body)))) => match frame::parse_reply(&body) {
            Ok(reply) => Ok(Asked { pipe: pipe.to_string(), rd, wr, frames, reply }),
            Err((code, why)) => {
                let _ = writeln!(err, "podssh mux: the mux of {host}: {why}");
                Err(code)
            }
        },
        Ok(_) => {
            let _ = writeln!(err, "podssh mux: the mux of {host} on {pipe} gave no reply of this protocol");
            Err(EXIT_FAILURE)
        }
        Err(_) => {
            let wait = REPLY_WAIT.as_secs();
            let _ = writeln!(err, "podssh mux: the mux of {host} gave no reply within {wait} s");
            Err(EXIT_FAILURE)
        }
    }
}
