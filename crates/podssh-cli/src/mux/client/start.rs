//! `start`: the engine sent into the background, or the wait for the one that
//! runs already.

use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_ssh::Log;
use serde_json::{Map, Value};

use super::super::beside::Beside;
use super::super::binding::{self, Binding};
use super::super::frame::{Op, Why};
use super::super::local::{self, Home, Site};
use super::super::took::runs_already;
use super::super::{engine, local_key, runtime, turn, MuxArgs, NO_RUNTIME};
use super::reach::ask;
use super::{no_place, Failed, Reported};
use crate::detach::starter;
use crate::exitmap::sysexits::EX_TEMPFAIL;
use crate::pager::Tty;
use crate::relay_settings::Refusal;
use crate::ssh::control::Persist;
use crate::ssh::resolve::{Env, Transport};

/// What is left of `--wait` when the background run starts, in milliseconds.
pub(in crate::mux) const LEFT: &str = "PODSSH_MUX_WAIT";
/// How long a mux that gives no reply of the protocol may take to end.
const ENDS: Duration = Duration::from_secs(2);
const STEP: Duration = Duration::from_millis(100);
/// How long the background run may be late with its own end at `--wait`.
const LATE: Duration = Duration::from_secs(3);

/// The end of `--wait`, for each step of a start.
#[derive(Clone, Copy)]
struct Until(Option<Instant>);

impl Until {
    fn left(self) -> Option<Duration> {
        self.0.map(|at| at.saturating_duration_since(Instant::now()))
    }

    fn over(self) -> bool {
        self.left().is_some_and(|left| left.is_zero())
    }
}

/// `start`: 0 once the host's mux has its connection; the engine, in the
/// background, where none runs. Its place goes to stdout.
pub(in crate::mux) fn start(args: &MuxArgs, _tty: Tty, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if let Err(refusal) = crate::pipe::listen::allowed() {
        return refusal.report("mux", err);
    }
    let until = Until(args.wait.map(|seconds| Instant::now() + Duration::from_secs(seconds)));
    let wait = std::env::var(LEFT).ok().and_then(|left| left.parse().ok()).map(Duration::from_millis);
    let wait = wait.or(until.left());
    // Before the first word on stderr: a run whose starter reads nothing
    // stands in that write, and only this ends it.
    let starter = starter::watch("mux", wait.map(|wait| wait + LATE));
    let watched = Instant::now();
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
    (ssh.no_command, ssh.past_mux) = (true, true);
    let mut resolved = match crate::ssh::consent::resolve("mux", &ssh, &Env::from_process(), err) {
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
        Some(dir) => match super::super::home::place::Home::check_owner(&dir).map(|()| Home::make(&dir)) {
            Err(fail) => return Failed::of_home(fail).say(args, err),
            Ok(Ok(home)) => {
                crate::pins::keep_logins_in(home.cache());
                crate::detach::log_in(home.log());
                Site::Home(home)
            }
            Ok(Err(e)) => {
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
    if !crate::detach::is_child() {
        return here(args, (&site, &key, &at), binding, until, out, err);
    }
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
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
    let slots: Arc<dyn engine::link::Slots> = match &site {
        Site::Own => Arc::new(engine::warm::Alone),
        Site::Home(home) => Arc::new(super::super::home::slots::Slots::alone(home.dir())),
    };
    let kept = match &site {
        Site::Home(home) => Some(super::super::home::deleted::Kept::of(home.dir())),
        Site::Own => None,
    };
    let beside = match local::turn_place(&site, &key) {
        Ok(place) => Beside::of(&place),
        Err(why) => return Refusal::config(why).report("mux", err),
    };
    let plan = engine::Plan {
        beside,
        kept,
        resolved,
        log,
        place: at,
        host,
        binding,
        idle,
        ahead,
        once,
        home,
        slots,
        lock_file: args.lock_file.clone().map(Into::into),
        ssh_key,
        // What the steps above left of it, so that its reason comes first.
        wait: wait.map(|wait| wait.saturating_sub(watched.elapsed())),
        starter,
    };
    // On the heap: the future of a road is large.
    let code = runtime.block_on(Box::pin(engine::serve(plan, err)));
    runtime.shutdown_background();
    code
}

/// The part of the process that the user started: the engine that runs, once
/// it is connected, or one sent into the background.
fn here(
    args: &MuxArgs,
    (site, key, at): (&Site, &str, &str),
    binding: Option<Binding>,
    until: Until,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let host = args.host();
    // Two starts at once take turns (T-1182): the first holds this until its
    // engine says ready, so the second finds that engine.
    let _turn = match local::turn_place(site, key) {
        Ok(place) => {
            // Somebody wants it back, whoever stopped it.
            Beside::of(&place).forget();
            let bound = until.left().map_or(turn::WAIT, |left| left.min(turn::WAIT));
            match turn::wait(host, &place, bound, args.ssh.verbose > 0, err) {
                Ok(held) => held,
                Err(code) => return code,
            }
        }
        Err(why) => {
            if args.ssh.verbose > 0 {
                let _ = writeln!(err, "podssh mux: {why}; this start waits for no other");
            }
            None
        }
    };
    let running = {
        let Some(runtime) = runtime(err) else { return NO_RUNTIME };
        connected(args, &runtime, at, Some(&binding), until, err)
    };
    match running {
        Ok(Some(Running { pid, port, lock_file })) => {
            if args.machines.env_keep.is_some() {
                return Refusal::config("stop the running mux before setting --env-keep").report("mux", err);
            }
            // Who gives one relies on it: no mux without it is a good answer.
            if args.lock_file.is_some() && args.lock_file != lock_file {
                let has = lock_file.map_or("has no lock file".into(), |file| format!("has the lock file {file}"));
                let why = format!(
                    "the mux of {host} runs already (pid {pid}) and {has}; podssh mux stop {host} ends it first",
                    has = podssh_ws::text::one_line(&has),
                );
                return Refusal::config(why).report("mux", err);
            }
            let ran = port.map(|port| format!("-p {port}"));
            let _ = writeln!(err, "{}", runs_already(args, pid, ran.as_deref()));
            let _ = writeln!(out, "{at}");
            return 0;
        }
        Ok(None) => {}
        Err(failed) => return failed.say(args, err),
    }
    if until.over() {
        let seconds = args.wait.unwrap_or_default();
        let _ =
            writeln!(err, "podssh mux: another start of {host} took the {seconds} s of --wait; nothing was started");
        return EX_TEMPFAIL;
    }
    if let Some(left) = until.left() {
        crate::detach::tell_child(LEFT, left.as_millis().to_string());
    }
    let code = crate::detach::start_with_env("mux", false, None, args.machines.env_keep.as_deref(), err);
    if code == 0 {
        let _ = writeln!(out, "{at}");
    }
    code
}

/// What the engine that runs says of itself.
struct Running {
    pid: u64,
    port: Option<u64>,
    lock_file: Option<String>,
}

/// Whether a mux of `args` is there whose own start is over, within `wait`.
pub(in crate::mux) fn serves(args: &MuxArgs, wait: Duration) -> Result<bool, Failed> {
    let mut err = std::io::sink();
    let at = local::place(&super::site(args)?, &local::key(args.host()));
    let at = at.map_err(|e| Failed::of(podssh_ws::text::said(&e), crate::exitmap::sysexits::EX_CONFIG))?;
    let runtime = runtime(&mut err).ok_or_else(|| Failed::of("no runtime".into(), NO_RUNTIME))?;
    connected(args, &runtime, &at, None, Until(Some(Instant::now() + wait)), &mut err).map(|found| found.is_some())
}

/// The engine that serves `at`, once it is connected; `None` where none serves
/// it. One whose own start was given up ends in this wait: then none does. With
/// no `binding` its own start need only be over: whether it is connected, and
/// to whom, is asked by its clients.
fn connected(
    args: &MuxArgs,
    runtime: &tokio::runtime::Runtime,
    at: &str,
    binding: Option<&Option<Binding>>,
    until: Until,
    err: &mut dyn Write,
) -> Result<Option<Running>, Failed> {
    let host = args.host();
    let mut say = |line: String| drop(writeln!(err, "podssh mux: {line}"));
    let mut strange: Option<Instant> = None;
    let (mut told, mut asked) = (false, false);
    loop {
        // One that answers and is never ready ends no wait by itself.
        if std::mem::replace(&mut asked, true) && until.over() {
            let line = format!("the mux of {host} is there and was not ready within the time of --wait");
            return Err(Failed { code: EX_TEMPFAIL, why: Why::new(line.clone(), "no_answer", "retry"), line });
        }
        let check = binding::request(Some(host), None, &Op::Check);
        let reply = match runtime.block_on(ask(&at.into(), host, &check, until.left(), &mut say)) {
            Ok(reply) => reply,
            Err(failed) => match &*failed.why.code {
                "not_running" => return Ok(None),
                "no_answer" | "busy_elsewhere" => return Err(failed),
                // It ends at this moment; or it is no mux, and the bind says so.
                _ if strange.get_or_insert_with(Instant::now).elapsed() < ENDS => {
                    std::thread::sleep(STEP);
                    continue;
                }
                _ => return Ok(None),
            },
        };
        if binding.is_some_and(|binding| login(&reply).as_ref() != Some(binding)) {
            return Err(Failed::mismatch());
        }
        let Reported { pid, trouble, .. } = Reported::of(host, &reply);
        let lock_file = reply.get("lock_file").and_then(Value::as_str).map(String::from);
        let running = Ok(Some(Running { pid, port: reply.get("port").and_then(Value::as_u64), lock_file }));
        let Some((line, _)) = trouble.filter(|_| binding.is_some()) else {
            // Its own start has not heard of it yet; where that one is gone,
            // it ends.
            if reply.get("ready") == Some(&Value::Bool(false)) {
                std::thread::sleep(STEP);
                continue;
            }
            return running;
        };
        if !std::mem::replace(&mut told, true) {
            say(format!("{line}; it runs (pid {pid}), and this start asks it to connect"));
        }
        let within = until.left().map(|left| left.as_secs() + u64::from(left.subsec_nanos() > 0));
        let up = super::request(args, &Op::Up { within });
        match runtime.block_on(ask(&at.into(), host, &up, until.left(), &mut say)) {
            Ok(_) => {}
            Err(failed) => match &*failed.why.code {
                // It ended in the wait.
                "not_running" | "internal" => std::thread::sleep(STEP),
                // An engine of an older version knows no such request.
                "usage" => return running,
                _ => return Err(failed),
            },
        }
    }
}

/// The login of the engine that gave `reply`, with a handle; `None` where it
/// does not read.
fn login(reply: &Map<String, Value>) -> Option<Option<Binding>> {
    reply.get("binding").cloned().map(serde_json::from_value).transpose().ok()
}
