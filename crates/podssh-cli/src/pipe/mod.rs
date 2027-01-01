//! `podssh pipe A B` (T-174, T-175): join two byte streams, as socat does,
//! with no listener unless one side asks for one (T-177). Each address is
//! `KIND:REST` (`address`); both are checked before anything starts. The
//! pump (`pump`) copies both ways; the local ends are stdin and stdout, an
//! inherited descriptor, and a child (`local`); the remote ends open a road
//! (`remote`, `relay`); a listening side (`listen`, `serve`) joins each
//! client to the other side; `udp:node:NAME` carries datagrams through a
//! node, and gives a program beside it a datagram socket (`datagram`); a
//! serial line (`serial`) is a local end whose settings go back at each end,
//! a signal's too; `http-listen:` is an HTTP CONNECT proxy whose other side
//! is a road that each request names (`web`, `http_listen`, `gateway`,
//! T-367); `ws://`, `wss://` and `ws-listen:` speak WebSocket (`ws`,
//! `ws_listen`, T-368), whose visits get pages with `--cover` (`cover`,
//! T-639). A road that failed gives the pipe's exit code, as
//! `podssh proxy` gives it; else a child's status, B's when both are
//! children, as a shell gives it; with neither, a clean end gives 0.

use std::io::Write;

pub mod address;
pub mod children;
pub mod cover;
pub mod credentials;
pub mod datagram;
pub mod gateway;
pub mod http_listen;
pub mod iroh;
pub(crate) mod joined;
pub mod listen;
#[cfg(windows)]
pub mod listen_win;
pub mod local;
pub mod node;
mod own_stdout;
pub mod pump;
pub mod relay;
pub mod remote;
pub mod serial;
pub mod serve;
pub mod ssh;
pub mod unix;
pub mod web;
pub mod ws;
pub mod ws_listen;

use crate::exit_codes::EXIT_SOFTWARE;
use crate::exitmap::sysexits::EX_UNAVAILABLE;

/// What `podssh pipe` was asked to do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PipeArgs {
    pub a: Option<String>,
    pub b: Option<String>,
    /// The settings of the remote roads, by the ids of `ssh`'s flags: the
    /// relay, the trust, `--direct`, the keys and the options of an SSH
    /// hop, a pair's file and the iroh road's key and relays.
    pub ssh: crate::ssh::args::SshArgs,
    /// `--keep-listening`: each client in turn, not only the first.
    pub keep_listening: bool,
    /// `--proxy-auth-file`: the credentials of the clients of `http-listen:`.
    pub proxy_auth_file: Option<String>,
    /// `--cover DIR`: the pages of `ws-listen:` for a visit (T-639).
    pub cover: Option<String>,
    /// `--raw-upgrade`: `ws-listen:` answers an upgrade with no key (T-645).
    pub raw_upgrade: bool,
    /// `--hold-stdin`: nothing of stdin is read before the far end said yes.
    pub hold_stdin: bool,
    /// `--timeout DURATION`, another name of `--ConnectTimeout` (T-613),
    /// unparsed.
    pub timeout: Option<String>,
    pub refused: Vec<(String, &'static str, &'static str)>,
}

/// Run the verb; returns the process exit code.
pub fn run_pipe(args: &PipeArgs, err: &mut dyn Write) -> i32 {
    crate::moved::hold(args.hold_stdin);
    let code = piped(args, err);
    crate::moved::settled("pipe", code, err)
}

fn piped(args: &PipeArgs, err: &mut dyn Write) -> i32 {
    // --env-file, --install and --uninstall first (T-726).
    if let Some(code) = crate::node_install::pipe::first(args, err) {
        return code;
    }
    if args.ssh.verbose > 0 {
        pump::say_ends();
    }
    let (a, b) = match address::both(args.a.as_deref(), args.b.as_deref()) {
        Ok(both) => both,
        Err(refusal) => return refusal.report("pipe", err),
    };
    let listening = a.listens() || b.listens();
    if args.keep_listening && !listening {
        let refusal = crate::relay_settings::Refusal::usage(
            "--keep-listening is for a listening side: unix-listen:, tcp-listen:, http-listen: or ws-listen:",
        );
        return refusal.report("pipe", err);
    }
    // --detach (T-380): a listening side, and no stdio, which the
    // background takes from the run.
    if args.ssh.detach && (!listening || a == address::Address::Stdio || b == address::Address::Stdio) {
        let refusal = crate::relay_settings::Refusal::usage(
            "--detach is for a listening side whose other side is not stdio: the run in the background has no stdin \
             or stdout",
        );
        return refusal.report("pipe", err);
    }
    let credentials = match http_listen::credentials([&a, &b], args.proxy_auth_file.as_deref()) {
        Ok(credentials) => credentials,
        Err(refusal) => return refusal.report("pipe", err),
    };
    // --cover's DIR (T-639) and --raw-upgrade (T-645), checked before
    // anything binds.
    let ws = match ws_listen::answers([&a, &b], args.cover.as_deref(), args.raw_upgrade, args.ssh.quiet > 0) {
        Ok(ws) => std::rc::Rc::new(ws),
        Err(refusal) => return refusal.report("pipe", err),
    };
    if listening {
        if let Err(refusal) = listen::allowed_for_pipe() {
            return refusal.report("pipe", err);
        }
    }
    let mut settings = match remote::settings(args, [&a, &b]) {
        Ok(settings) => settings,
        Err(refusal) => return refusal.report("pipe", err),
    };
    let bound = match connect_bound(args, [&a, &b], listening) {
        Ok(bound) => bound,
        Err(refusal) => return refusal.report("pipe", err),
    };
    // --timeout is each ssh: hop's ConnectTimeout too, as --ConnectTimeout is
    // by its id (T-613).
    settings.ssh.long_options.extend(hops_timeout(args));
    if (args.ssh.restart || args.ssh.detach_name.is_some()) && !args.ssh.detach {
        let why = "--restart and --detach-name are for a detached run; give --detach too".to_string();
        return crate::relay_settings::Refusal::usage(why).report("pipe", err);
    }
    // A proxy's other side that named no target is read with one (T-483):
    // the reading is said before the proxy listens, as a word of ssh: that
    // the user meant as a target becomes a hop.
    let texts = (args.a.as_deref().unwrap_or_default(), args.b.as_deref().unwrap_or_default());
    if let Some(line) = web::reading(texts.0, texts.1).filter(|_| args.ssh.quiet == 0) {
        let _ = writeln!(err, "podssh pipe: {line}");
    }
    if args.ssh.detach && !crate::detach::is_child() {
        return crate::detach::start("pipe", args.ssh.restart, args.ssh.detach_name.as_deref(), err);
    }
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(err, "podssh pipe: could not start the async runtime: {}", podssh_ws::text::said(&e));
            return EXIT_SOFTWARE;
        }
    };
    // A run of --restart beats from this runtime, while it polls (T-394).
    crate::detach::beat::keep(runtime.handle());
    let code = if listening {
        let (listening, other, listener_is_a) = if a.listens() { (&a, &b, true) } else { (&b, &a, false) };
        let quiet = args.ssh.quiet > 0;
        // A proxy takes each client: a program opens a tunnel for each host.
        let keep = args.keep_listening || matches!(listening, address::Address::HttpListen(_));
        let serve = serve::Serve { listening, other, listener_is_a, keep, quiet, credentials, ws };
        // A client's road through a node's layer ends with its CLOSE, the
        // last one's before the exit (T-331).
        runtime.block_on(crate::ssh::transport::settled(serve::run(serve, &settings, err)))
    } else {
        let _bound = crate::connect_bound::watch(bound, "pipe", "the remote side did not answer");
        runtime.block_on(crate::ssh::transport::settled(run(a, b, &settings, err)))
    };
    // A read of stdin may still wait in its thread; the pipe has ended.
    runtime.shutdown_background();
    code
}

/// The bound of `--ConnectTimeout` (T-589), or of `--timeout` (T-613), on the
/// open of a `node:` or `relay:` side: refused with a listening side, whose
/// clients each open a road long after the start, and with no `node:`,
/// `relay:` or `ssh:` side. An `ssh:` side's hops take it as their own
/// ConnectTimeout ([`hops_timeout`]); beside no `node:` or `relay:` side,
/// theirs alone, with no watch. `PODSSH_TIMEOUT` bounds the open of a
/// `node:` or `relay:` side of a pipe that does not listen, and refuses no
/// pipe: a user sets it for whole runs of other commands, and an `ssh:` hop
/// keeps its own ConnectTimeout.
fn connect_bound(
    args: &PipeArgs,
    sides: [&address::Address; 2],
    listening: bool,
) -> Result<Option<crate::connect_bound::Bound>, crate::relay_settings::Refusal> {
    use address::Address::{Node, Relay, Ssh};
    let given = args.ssh.long_options.iter().find_map(|option| option.strip_prefix("ConnectTimeout="));
    let watched = sides.iter().any(|side| matches!(side, Node(_) | Relay { .. }));
    let Some(bound) = crate::connect_bound::chosen(given, args.timeout.as_deref(), |_| None)? else {
        if listening || !watched {
            return Ok(None);
        }
        let limit = crate::connect_bound::variable_bound(|name| std::env::var(name).ok())?;
        let name = crate::non_interactive::TIMEOUT_ENV;
        return Ok(limit.map(|limit| crate::connect_bound::Bound { limit, name }));
    };
    let refused = |why: String| Err(crate::relay_settings::Refusal::usage(why));
    let flag = bound.name;
    if listening {
        return refused(format!(
            "{flag} bounds the open of the pipe's one session; a listening side opens one for each client"
        ));
    }
    if !sides.iter().any(|side| matches!(side, Node(_) | Relay { .. } | Ssh { .. })) {
        return refused(format!("{flag} bounds the open of a node:, relay: or ssh: side; name one"));
    }
    Ok(watched.then_some(bound))
}

/// `--timeout`, with no `--ConnectTimeout`, as the option of each `ssh:` hop,
/// `ConnectTimeout=SECONDS`, as `--ConnectTimeout` reaches the hops by its id
/// of `ssh` (T-613). Read once [`connect_bound`] took it.
fn hops_timeout(args: &PipeArgs) -> Option<String> {
    if args.ssh.long_options.iter().any(|option| option.starts_with("ConnectTimeout=")) {
        return None;
    }
    let bound = crate::connect_bound::chosen(None, args.timeout.as_deref(), |_| None).ok()??;
    // Whole seconds, rounded up: ConnectTimeout=0 would be no bound at all.
    let seconds = bound.limit.as_millis().div_ceil(1000).max(1);
    Some(format!("ConnectTimeout={seconds}"))
}

async fn run(a: address::Address, b: address::Address, settings: &remote::Settings, err: &mut dyn Write) -> i32 {
    use address::Address::{Exec, Serial};
    // With a serial line, SIGINT and SIGTERM drop the ends, so that its
    // settings go back, and podssh exits with 128 and the signal's number.
    // With a program, SIGHUP too, and the program gets the signal first
    // (T-913): else podssh died by it and left the program running.
    let program = matches!(a, Exec(_)) || matches!(b, Exec(_));
    let serial = matches!(a, Serial { .. }) || matches!(b, Serial { .. });
    let mut stop = match (program, serial) {
        (true, _) => Some(serve::Interrupt::with_hangup()),
        (false, true) => Some(serve::Interrupt::new()),
        (false, false) => None,
    };
    let mut joined = Box::pin(joined(a, b, settings, err));
    let code = tokio::select! {
        code = &mut joined => return code,
        code = interrupted(&mut stop) => code,
    };
    if !children::any() {
        return code;
    }
    let line = signalled(code, joined).await;
    let _ = writeln!(err, "podssh pipe: {line}");
    code
}

/// After the signal of `code`: each program gets it, and the pipe ends as
/// its programs end, within [`children::CHILD_WAIT`]; a program still there
/// then is killed. The line that says which; the exit code stays `code`, as
/// a shell gives for a job that a signal ended.
async fn signalled<F: std::future::Future<Output = i32>>(code: i32, mut joined: std::pin::Pin<Box<F>>) -> String {
    let name = children::named(code);
    children::signal_all(code - 128);
    if tokio::time::timeout(children::CHILD_WAIT, &mut joined).await.is_ok() {
        format!("{name} ended the pipe, and its program with it")
    } else {
        children::kill_all();
        let _ = tokio::time::timeout(children::AFTER_KILL, &mut joined).await;
        let wait = children::CHILD_WAIT.as_secs();
        format!("{name} ended the pipe; its program had not exited {wait} s after it, and was killed")
    }
}

/// The exit code of a signal, when `stop` listens for them; else never.
async fn interrupted(stop: &mut Option<serve::Interrupt>) -> i32 {
    match stop {
        Some(stop) => stop.next().await,
        None => std::future::pending().await,
    }
}

/// Open both ends, pump, and report.
async fn joined(a: address::Address, b: address::Address, settings: &remote::Settings, err: &mut dyn Write) -> i32 {
    use address::Address::{Iroh, Node, UdpNode};
    let shown = (a.clone(), b.clone());
    // A node's session opens after its layer and its channel, which say so
    // to the bound of --ConnectTimeout (T-589); each other side here.
    let node_side = matches!(a, Node(_)) || matches!(b, Node(_));
    // The node's session first, beside a program of datagrams: a datagram
    // socket has no end of input, so a program started first would not
    // learn that the session failed.
    let opened = if matches!(b, UdpNode(_)) && !matches!(a, UdpNode(_)) {
        in_turn(&b, &a, settings, err).await.map(|(b, a)| (a, b))
    } else {
        in_turn(&a, &b, settings, err).await
    };
    let (a, b) = match opened {
        Ok(ends) => ends,
        Err(code) => return code,
    };
    if !node_side {
        crate::connect_bound::opened();
    }
    // Each other side is there once it is open; a node says yes later.
    if !node_side && ![&shown.0, &shown.1].iter().any(|side| matches!(side, UdpNode(_) | Iroh(_))) {
        crate::moved::open();
    }
    let pumped = pump::pump(a, b).await;
    report(pumped, "podssh pipe", err).await
}

/// `first`, then `second`; when `second` cannot open, `first` is closed as
/// at any end.
async fn in_turn(
    first: &address::Address,
    second: &address::Address,
    settings: &remote::Settings,
    err: &mut dyn Write,
) -> Result<(pump::End, pump::End), i32> {
    let opened = beside(first, second, settings, err).await?;
    match beside(second, first, settings, err).await {
        Ok(other) => Ok((opened, other)),
        Err(code) => {
            let pump::End { read, write, child, ending, .. } = opened;
            drop((read, write));
            // A child would wait for input that never comes.
            if let Some(mut child) = child {
                children::reaped(child.id());
                let _ = child.kill().await;
            }
            if let Some(ending) = ending {
                let _ = ending.finish().await;
            }
            Err(code)
        }
    }
}

/// Open `address`, whose other side is `other`: a program beside
/// `udp:node:` gets datagrams.
async fn beside(
    address: &address::Address,
    other: &address::Address,
    settings: &remote::Settings,
    err: &mut dyn Write,
) -> Result<pump::End, i32> {
    if let (address::Address::Exec(words), address::Address::UdpNode(_)) = (address, other) {
        let mut say = |line: &str| {
            let _ = writeln!(err, "podssh pipe: {line}");
        };
        // A program of the stream's framing, where no datagram socketpair
        // was given, is the pipe's child, as for exec: alone.
        let opened = datagram::exec(words, &mut say).inspect(|end| {
            children::started(end.child.as_ref().and_then(tokio::process::Child::id));
        });
        return opened.map_err(|unopened| {
            let _ = writeln!(err, "podssh pipe: {}", unopened.why);
            unopened.code
        });
    }
    let end = open(address, settings, err).await?;
    // A signal that ends the pipe goes on to its program (T-913).
    children::started(end.child.as_ref().and_then(tokio::process::Child::id));
    Ok(end)
}

/// Open one end: the end, or the exit code once its lines are written.
async fn open(address: &address::Address, settings: &remote::Settings, err: &mut dyn Write) -> Result<pump::End, i32> {
    if remote::is_remote(address) {
        return remote::open(address, settings, err).await;
    }
    if let address::Address::Unix(path) = address {
        let mut say = |line: &str| {
            let _ = writeln!(err, "podssh pipe: {line}");
        };
        return unix::open(path, &mut say).await;
    }
    local::open(address).map_err(|unopened| {
        let _ = writeln!(err, "podssh pipe: {}", unopened.why);
        unopened.code
    })
}

/// After the pump of a run with one session: [`report_client`], with the
/// code and the line that a caller with another way reads (`crate::moved`).
pub async fn report(pumped: pump::Pumped, prefix: &str, err: &mut dyn Write) -> i32 {
    reported(pumped, prefix, err, crate::moved::judged).await
}

/// After the pump: each road closed and judged, each child waited for, as
/// a shell waits; the exit code, and each road's lines on `err` after
/// `prefix`. A road that failed is the pipe's failure; else a write that
/// failed, not by its reader's leaving (74); else a read that failed (69,
/// T-465); else a child's status, B's first.
pub async fn report_client(pumped: pump::Pumped, prefix: &str, err: &mut dyn Write) -> i32 {
    reported(pumped, prefix, err, |code, line| (code, line)).await
}

async fn reported(
    pumped: pump::Pumped,
    prefix: &str,
    err: &mut dyn Write,
    judged: fn(i32, String) -> (i32, String),
) -> i32 {
    // A road's own ending judges its reads; a plain end has only the pump's
    // word that its read failed.
    let plain = |left: &pump::Left, line: Option<String>| line.filter(|_| left.ending.is_none());
    let failed = plain(&pumped.b, pumped.failed.1).or(plain(&pumped.a, pumped.failed.0));
    let mut a_road = finished(pumped.a.ending).await;
    let mut b_road = finished(pumped.b.ending).await;
    let a_child = waited(pumped.a.child).await;
    let b_child = waited(pumped.b.child).await;
    if let Some((code, lines)) = b_road.as_mut().or(a_road.as_mut()) {
        let line = lines.pop().unwrap_or_else(|| "the session failed".into());
        let (now, line) = judged(*code, line);
        *code = now;
        lines.push(line);
    }
    for (_, lines) in [&b_road, &a_road].into_iter().flatten() {
        for line in lines {
            let _ = writeln!(err, "{prefix}: {line}");
        }
    }
    if let Some((code, _)) = b_road.as_ref().or(a_road.as_ref()) {
        return *code;
    }
    // An output that could not be written, as each command's (T-1046); else a
    // plain socket's reset, which has only this line, and its lost bytes are
    // no clean end.
    let plain = (pumped.unwritten.map(|line| (crate::exitmap::ioerr(), line)))
        .or_else(|| failed.map(|line| (EX_UNAVAILABLE, line)));
    if let Some((code, line)) = plain {
        let (code, line) = judged(code, line);
        let _ = writeln!(err, "{prefix}: {line}");
        return code;
    }
    let child = b_child.or(a_child);
    // A child's status is the child's, no failure of podssh (T-195).
    if child.is_some() {
        crate::error_program::not_a_failure();
    }
    child.unwrap_or(0)
}

async fn finished(ending: Option<Box<dyn pump::Ending>>) -> pump::Verdict {
    match ending {
        Some(ending) => ending.finish().await,
        None => None,
    }
}

/// The child's exit code, when there is a child.
async fn waited(child: Option<tokio::process::Child>) -> Option<i32> {
    let mut child = child?;
    // Waited for now: no signal of the pipe goes to its pid any more.
    children::reaped(child.id());
    Some(match child.wait().await {
        Ok(status) => local::code_of(status),
        Err(_) => EXIT_SOFTWARE,
    })
}
