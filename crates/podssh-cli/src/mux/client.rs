//! The client of the engine: `start` sends the engine into the background
//! ([`super::engine`]), and `exec`, `forward`, `check`, `stop` and `list` ask
//! it on its local stream ([`super::local`]), in frames ([`super::frame`]).
//! It is the client of Windows, and that of each system for a mux of a home.
//! `exec` is in [`super::client_exec`].

mod list;

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::{Log, EXIT_FAILURE};
use serde_json::{Map, Value};

pub(super) use self::list::list;
use self::list::who;
use super::binding::{self, Binding};
use super::frame::{self, Frames, Kind, Op, Why};
use super::local::{self, Home, Site};
use super::local_key;
use super::took::runs_already;
use super::{no_mux, runtime, turn, MuxArgs, Spec, ASK_WAIT, NO_RUNTIME};
use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_UNAVAILABLE};
use crate::pager::Tty;
use crate::relay_settings::Refusal;
use crate::ssh::control::Persist;
use crate::ssh::resolve::{self, Env, Transport};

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
    let mut resolved = match resolve::resolve_or_refuse(&ssh, &Env::from_process()) {
        Ok(resolved) => resolved,
        Err(refusal) => return refusal.report("mux", err),
    };
    let binding = match args.mux_key.as_deref().map(|key| Binding::new(key, &mut resolved)).transpose() {
        Ok(binding) => binding,
        Err(refusal) => return refusal.report("mux", err),
    };
    if let Transport::Exec(program) = &mut resolved.transport {
        program.machine = Some(host.clone());
    }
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
    let key = local::key(&host);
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
        if let Some(live) = runtime.block_on(who(&at, Some(&host))) {
            if live.binding != Some(binding) {
                return Failed::mismatch().say(args, err);
            }
            let pid = live.pid;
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
    // With no key the mux serves its own clients all the same.
    let ssh_key = local_key::directory(&site, &host).and_then(|dir| local_key::keep(&dir));
    if let Err(why) = &ssh_key {
        log.error(&format!("mux: stock ssh cannot use this mux: {why}"));
    }
    let ssh_key = ssh_key.ok();
    let plan = super::engine::Plan { resolved, log, place: at, host, binding, idle, ahead, once, home, ssh_key };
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

/// Where the mux of `args` listens, for a client; the end of the run, said,
/// where there is no such place.
pub(super) fn find(args: &MuxArgs) -> Result<String, Failed> {
    let host = args.host();
    local::place(&site(args)?, &local::key(host)).map_err(|e| Failed {
        code: EX_UNAVAILABLE,
        line: podssh_ws::text::said(&e),
        why: Why::new(podssh_ws::text::said(&e), "internal", "retry"),
    })
}

/// The home of `args` that is there, or this user's muxes with none.
pub(super) fn site(args: &MuxArgs) -> Result<Site, Failed> {
    let Some(dir) = args.home() else { return Ok(Site::Own) };
    Home::find(&dir).map(Site::Home).map_err(|e| {
        let why = format!("the home {}: {}", dir.display(), podssh_ws::text::said(&e));
        Failed::none(args.host(), &why)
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

    /// Another login has the handle.
    fn mismatch() -> Failed {
        let why = Why::new(binding::MISMATCH, "config_bad", "refused");
        Failed { code: EXIT_FAILURE, line: binding::MISMATCH.into(), why }
    }

    pub(super) fn say(&self, args: &MuxArgs, err: &mut dyn Write) -> i32 {
        let _ = writeln!(err, "podssh mux: {}", self.line);
        self.code(args)
    }

    /// The exit code: with a home, the contract's 69 where nothing runs, and
    /// 78 for a handle of another login, as 255 there says that a command may
    /// have run.
    fn code(&self, args: &MuxArgs) -> i32 {
        code_of(args, &self.why, self.code)
    }
}

/// The exit code of a run whose command was not sent.
pub(super) fn code_of(args: &MuxArgs, why: &Why, code: i32) -> i32 {
    match (why.code.as_str(), args.home()) {
        ("not_running", Some(_)) => EX_UNAVAILABLE,
        ("config_bad", Some(_)) => EX_CONFIG,
        _ => code,
    }
}

/// The local stream at `at`, whose server must run as this user.
pub(super) async fn reach(at: &str, host: &str) -> Result<local::ClientStream, Failed> {
    match tokio::time::timeout(ASK_WAIT, local::connect(at)).await {
        Ok(Ok(stream)) => Ok(stream),
        Ok(Err(e)) => Err(unreached(at, host, &e)),
        Err(_) => Err(Failed::none(host, &format!("{at} gave no answer within {} s", ASK_WAIT.as_secs()))),
    }
}

/// Why the stream at `at` did not open.
pub(super) fn unreached(at: &str, host: &str, e: &std::io::Error) -> Failed {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => Failed::of(podssh_ws::text::said(e), EX_NOPERM),
        _ => Failed::none(host, &format!("{at}: {}", podssh_ws::text::said(e))),
    }
}

/// The refusal of a request, from the reply that says no.
pub(super) fn said_no(body: &[u8], host: &str, code: i32, text: &str) -> Failed {
    let line = format!("the mux of {host}: {text}");
    let why = frame::refusal(body).unwrap_or_else(|| Why::new(text, "internal", "retry"));
    Failed { code, line, why }
}

/// A short request and its reply.
async fn ask(at: &str, host: &str, request: &[u8]) -> Result<Map<String, Value>, Failed> {
    let mut stream = reach(at, host).await?;
    if let Err(e) = frame::write(&mut stream, Kind::Request, request).await {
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

pub(super) fn no_protocol(host: &str, at: &str) -> String {
    format!("the mux of {host} on {at} gave no reply of this protocol")
}

pub(super) fn no_reply(host: &str) -> String {
    format!("the mux of {host} gave no reply within {} s", REPLY_WAIT.as_secs())
}

/// `op` for the mux of `args`: its handle, and the login where one is named
/// beside it, go with it.
pub(super) fn request(args: &MuxArgs, op: &Op) -> Vec<u8> {
    binding::request(Some(args.host()), args.mux_key.as_ref().and(args.ssh.destination.as_deref()), op)
}

/// `op` of the mux of `args`, and what `yes` makes of the reply.
fn asked(args: &MuxArgs, op: &Op, err: &mut dyn Write, yes: impl FnOnce(&str, &Map<String, Value>) -> i32) -> i32 {
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    let done =
        find(args).and_then(|at| runtime.block_on(ask(&at, args.host(), &request(args, op))).map(|reply| (at, reply)));
    match done {
        Ok((at, reply)) => yes(&at, &reply),
        Err(failed) => failed.say(args, err),
    }
}

/// Whether the mux of `args` is the login that is named beside `--mux-key`.
/// A client that speaks SSH cannot say it in its own stream, so it asks first.
pub(super) fn admitted(args: &MuxArgs, at: &str) -> Result<(), Failed> {
    if args.mux_key.is_none() {
        return Ok(());
    }
    let Some(runtime) = runtime(&mut std::io::stderr()) else {
        return Err(Failed::of("no runtime".into(), NO_RUNTIME));
    };
    runtime.block_on(ask(at, args.host(), &request(args, &Op::Check))).map(drop)
}

/// `forward add` and `rm`.
pub(super) fn forward(args: &MuxArgs, add: bool, spec: &Spec, err: &mut dyn Write) -> i32 {
    asked(args, &Op::Forward { add, spec: spec.clone() }, err, |_, _| 0)
}

/// `forward list`: a line for each: `-R SPEC`, where it stands, its open and
/// all its connections, and what went wrong last; a tab between.
pub(super) fn forwards(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    asked(args, &Op::Tunnels, err, |_, reply| {
        for row in reply.get("tunnels").and_then(Value::as_array).into_iter().flatten() {
            let text = |name: &str| podssh_ws::text::one_line(row[name].as_str().unwrap_or("-"));
            let count = |name: &str| row[name].as_u64().unwrap_or_default();
            let (open, total) = (count("connections_open"), count("connections_total"));
            let (kind, spec, state, error) = (text("kind"), text("spec"), text("state"), text("last_error"));
            let _ = writeln!(out, "-{kind} {spec}\t{state}\t{open}\t{total}\t{error}");
        }
        0
    })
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
