//! The client of the engine: `start` sends the engine into the background
//! ([`super::engine`]), and `exec`, `forward`, `check`, `stop` and `list` ask
//! it on its local stream ([`super::local`]), in frames ([`super::frame`]).
//! It is the client of Windows, and that of each system for a mux of a home.
//! `exec` is in [`super::client_exec`].

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::{Log, EXIT_FAILURE};
use serde_json::{Map, Value};

use super::frame::{self, Frames, Kind, Op, Why};
use super::local::{self, Home, Site};
use super::{no_mux, place, runs_already, runtime, turn, MuxArgs, Spec, ASK_WAIT, NO_RUNTIME};
use crate::exitmap::sysexits::{EX_NOPERM, EX_UNAVAILABLE};
use crate::pager::Tty;
use crate::relay_settings::Refusal;
use crate::ssh::control::Persist;
use crate::ssh::resolve::{self, Env};

/// How long a client waits for a reply, or for the next line that says why
/// it waits.
pub(super) const REPLY_WAIT: Duration = Duration::from_secs(60);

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
pub(super) enum Found {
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
pub(super) type Stream = Box<dyn super::home::wire::Duplex>;

/// Where the mux of `args` listens, for a client; the end of the run, said,
/// where there is no such place.
pub(super) fn find(args: &MuxArgs) -> Result<Found, Failed> {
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
pub(super) struct Failed {
    pub code: i32,
    pub line: String,
    pub why: Why,
}

impl Failed {
    /// Nothing serves the mux of `host`.
    pub(super) fn none(host: &str, why: &str) -> Failed {
        let line = no_mux(host, why);
        Failed { code: EXIT_FAILURE, why: Why::new(line.clone(), "not_running", "retry"), line }
    }

    pub(super) fn of(line: String, code: i32) -> Failed {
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
pub(super) async fn reach(found: &Found, host: &str) -> Result<Stream, Failed> {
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
pub(super) fn said_no(body: &[u8], host: &str, code: i32, text: &str) -> Failed {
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

pub(super) fn no_protocol(host: &str, at: &Found) -> String {
    format!("the mux of {host} on {at} gave no reply of this protocol")
}

pub(super) fn no_reply(host: &str) -> String {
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
