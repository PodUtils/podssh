//! `podssh forward open [OPTIONS] [user@]host` (T-1168, GitHub #398): ask the
//! host which TCP ports its processes listen on, and forward the one that the
//! user picks, to a port here, with the URL on stdout.
//!
//! **Two steps, one connection at a time.** The first login runs one script
//! ([`probe`]) and ends. The forward is then `podssh ssh -N -L` as the
//! command line of `ssh` gives it (`ssh::run_ssh`), so that it has the
//! persistence of T-1167, the checks of the listener and the exit codes of
//! `ssh` with no second copy of them; a password is asked twice. With
//! `--target PORT` nothing is asked of the host: the forward is the only step,
//! as a terminal's shell integration calls it for a `localhost:PORT` in the
//! output.
//!
//! **The exit status**: 0 when the list was shown, or nothing was picked;
//! 64 for a usage error, before anything connects; 69 when the host has no
//! way to read its sockets here, none of its tables gave a row that parsed,
//! or its script did not run to its end; 255
//! when the connection or the login failed. A forward's own status is
//! `podssh ssh -N`'s.

pub mod probe;

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use clap::ArgMatches;
use podssh_ssh::exec::{self, Captured};
use podssh_ssh::{Log, LogLevel, EXIT_FAILURE};

use crate::exit_codes::EXIT_USAGE;
use crate::exitmap::sysexits::EX_UNAVAILABLE;
use crate::pager::Tty;
use crate::relay_settings::Refusal;
use crate::ssh::args::SshArgs;
use crate::ssh::resolve::{Env, Resolved, Transport};
use crate::ssh::{local_spec, transport};
use probe::{Entry, Found};

/// How long the script may take: a host with many processes reads each of their descriptors.
const LIMIT: Duration = Duration::from_secs(30);
/// What the script may print that is read: its own bounds come to less.
const CAP: usize = 8 * 1024 * 1024;
/// The answers that the prompt takes before it gives up.
const ROUNDS: usize = 5;
/// The refusal of a destination that the probe does not take.
const NOT_TAKEN: &str = "podssh forward open reads the ports of a host through the relay, with --direct or cf://; \
                         for a node://, iroh: or derp: destination give --target PORT, which asks the host nothing";

/// `forward`'s command line as parsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForwardArgs {
    /// The destination and the connection flags, read as `ssh` reads them:
    /// the rows share their ids.
    pub ssh: SshArgs,
    pub subcommand: Option<String>,
    /// `-b NAME`: a `Host` block of ssh_config, as the destination.
    pub block: Option<String>,
    pub target: Option<String>,
    pub local_port: Option<String>,
    pub list: bool,
    /// `(flag as written, what to use instead, why)`, as each verb carries them.
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl ForwardArgs {
    /// Read the values out of `forward`'s matches.
    pub fn from_matches(m: &ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> Self {
        let one = |id: &str| {
            if m.try_contains_id(id).unwrap_or(false) {
                m.get_one::<String>(id).cloned()
            } else {
                None
            }
        };
        ForwardArgs {
            ssh: SshArgs::from_matches(m),
            subcommand: one("subcommand"),
            block: one("block"),
            target: one("target"),
            local_port: one("local-port"),
            list: m.try_get_one::<bool>("list").ok().flatten().copied().unwrap_or(false),
            refused,
        }
    }
}

/// The command line, checked before anything connects.
#[derive(Debug, PartialEq, Eq)]
struct Plan {
    destination: String,
    target: Option<u16>,
    local: Option<u16>,
    list: bool,
}

fn port_of(flag: &str, text: &str) -> Result<u16, Refusal> {
    let shown = podssh_ws::text::one_line(text);
    match text.parse::<u16>() {
        Ok(port) if port != 0 => Ok(port),
        _ => Err(format!("{flag} {shown}: give a port from 1 to 65535").into()),
    }
}

fn plan(args: &ForwardArgs) -> Result<Plan, Refusal> {
    match args.subcommand.as_deref() {
        Some("open") => {}
        Some(other) => {
            let shown = podssh_ws::text::one_line(other);
            return Err(format!("forward takes open, not {shown}: podssh forward open [OPTIONS] [user@]host").into());
        }
        None => return Err("forward takes a subcommand, open: podssh forward open [OPTIONS] [user@]host".into()),
    }
    let destination = match (args.ssh.destination.as_deref(), args.block.as_deref()) {
        (Some(host), Some(block)) if host != block => {
            return Err("give the host or -b BLOCK, not two that differ: a block is the name of a Host block".into())
        }
        (Some(name), _) | (None, Some(name)) => name.to_string(),
        (None, None) => return Err("give the host: podssh forward open [OPTIONS] [user@]host".into()),
    };
    let target = args.target.as_deref().map(|t| port_of("--target", t)).transpose()?;
    let local = args.local_port.as_deref().map(|t| port_of("--local-port", t)).transpose()?;
    if args.list && (target.is_some() || local.is_some()) {
        return Err("--list shows the ports and forwards none; --target and --local-port are for a forward".into());
    }
    Ok(Plan { destination, target, local, list: args.list })
}

/// The port here for a port there: the same one, and 8000 more for a port under 1024, which a user
/// may not bind on Unix (80 is 8080, 443 is 8443).
pub fn local_default(port: u16) -> u16 {
    if port >= 1024 {
        port
    } else {
        port + 8000
    }
}

/// The `-L` spec of a forward: a host with a colon is an IPv6 address, and is bracketed.
pub fn spec(local: u16, host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("{local}:[{host}]:{port}")
    } else {
        format!("{local}:{host}:{port}")
    }
}

/// The URL that the forward gives: the page of the server there, on this host's loopback.
pub fn url(local: u16) -> String {
    format!("http://localhost:{local}/")
}

/// Run `podssh forward open`; the process exit code.
pub fn run(args: &ForwardArgs, tty: Tty, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let plan = match plan(args) {
        Ok(plan) => plan,
        Err(refusal) => return refusal.report("forward", err),
    };
    if let Some(port) = plan.target {
        return forward(args, &plan, port, "127.0.0.1", tty, out, err);
    }
    let probed = match probe_host(args, &plan, err) {
        Ok(probed) => probed,
        Err(code) => return code,
    };
    let interactive = tty.stdin && tty.stdout && !plan.list;
    match show(&probed, interactive, out, err) {
        Ok(Some(entry)) => forward(args, &plan, entry.port, &entry.target, tty, out, err),
        Ok(None) => 0,
        Err(code) => code,
    }
}

/// What the host said.
struct Probed {
    found: Found,
    host: String,
    log: Arc<Log>,
}

/// One login, the script, and the end of the connection.
fn probe_host(args: &ForwardArgs, plan: &Plan, err: &mut dyn Write) -> Result<Probed, i32> {
    if let Err(refusal) = crate::pins::apply(args.ssh.relay_addr.as_deref()) {
        return Err(refusal.report("forward", err));
    }
    let resolved = resolved(args, plan, &Env::from_process()).map_err(|r| r.report("forward", err))?;
    let log = Arc::new(Log::new(resolved.options.log_level));
    for note in &resolved.notes {
        log.verbose(note);
    }
    for warning in &resolved.warnings {
        log.warning(warning);
    }
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            log.error(&format!("could not start the async runtime: {}", podssh_ws::text::said(&e)));
            return Err(EXIT_FAILURE);
        }
    };
    // On the heap: the future of a session is large, and Windows gives the main thread 1 MiB of stack.
    let found = runtime.block_on(transport::settled(Box::pin(read(&resolved, &log))));
    runtime.shutdown_background();
    Ok(Probed { found: found?, host: resolved.options.destination.host.clone(), log })
}

/// The run of `ssh` for the script: its command, and nothing that a session of `podssh ssh` would
/// open beside it.
fn resolved(args: &ForwardArgs, plan: &Plan, env: &Env) -> Result<Resolved, Refusal> {
    let named = plan.destination.as_str();
    let node = named.starts_with(crate::ssh::node::SCHEME);
    if node || crate::ssh::iroh::is_iroh(named) || crate::ssh::derp::is_derp(named) {
        return Err(Refusal::usage(NOT_TAKEN));
    }
    let mut ssh = args.ssh.clone();
    ssh.destination = Some(plan.destination.clone());
    ssh.command = vec![probe::command()];
    let mut resolved = crate::ssh::consent::resolve("forward", &ssh, env, &mut std::io::stderr())?;
    // A member of the net by its name alone, or a road that ssh_config names.
    if matches!(resolved.transport, Transport::Node { .. } | Transport::Iroh { .. } | Transport::Derp { .. }) {
        return Err(Refusal::usage(NOT_TAKEN));
    }
    let forwards = !resolved.local.is_empty() || !resolved.options.remote_forwards.is_empty();
    if forwards || resolved.x11.is_some() || resolved.control.path.is_some() {
        let note = "podssh forward open reads the ports on a connection of its own: the forwards, X11 and the \
                    control socket of ssh_config are not used for it";
        resolved.notes.push(note.to_string());
    }
    resolved.options.remote_forwards.clear();
    // Only podssh ssh runs a LocalCommand (T-191).
    if resolved.options.local_command.take().is_some() {
        resolved.notes.push("podssh forward open runs no LocalCommand: the one of ssh_config is not used".to_string());
    }
    Ok(resolved)
}

async fn read(resolved: &Resolved, log: &Arc<Log>) -> Result<Found, i32> {
    let host = resolved.options.destination.host.clone();
    let reached = match transport::reach(resolved, log).await {
        Ok(reached) => reached,
        Err(failure) => {
            for line in &failure.lines {
                log.error(line);
            }
            return Err(EXIT_FAILURE);
        }
    };
    let relay = reached.relay;
    transport::keep(reached.layer);
    let handles = match podssh_ssh::upgrade::login(reached.stream, &resolved.options, relay.as_ref(), log).await {
        Ok(handles) => handles,
        Err(lines) => {
            for line in &lines {
                log.error(line);
            }
            return Err(EXIT_FAILURE);
        }
    };
    let Some(handle) = handles.last() else { return Err(EXIT_FAILURE) };
    let captured = exec::capture(handle, &probe::command(), LIMIT, CAP).await;
    podssh_ssh::run::disconnect_all(&handles).await;
    let out = match captured {
        Ok(out) => out,
        Err(e) => {
            log.error(&format!("{host}: the list of ports: {}", podssh_ws::text::said(&e)));
            return Err(EXIT_FAILURE);
        }
    };
    let found = probe::parse(&out.stdout);
    if !found.whole {
        log.error(&format!(
            "{host}: the list of ports did not run to its end ({}); it needs sh on the PATH of a command",
            said(&out)
        ));
        return Err(EX_UNAVAILABLE);
    }
    // No source, or none that gave a row it could read: that nothing
    // listens would not be true (T-1229).
    if let Some(why) = probe::unread(&found) {
        log.error(&format!("{host}: podssh could read no list of its listening ports: {why}"));
        return Err(EX_UNAVAILABLE);
    }
    if found.skipped > 0 {
        log.verbose(&format!("{host}: {} rows of its tables did not parse and are left out", found.skipped));
    }
    if found.cut > 0 {
        log.info(&format!("{host}: {} ports beyond the first {} are left out", found.cut, probe::MAX_PORTS));
    }
    Ok(found)
}

/// A command's end in a few words: its status, and its last line of error.
fn said(out: &Captured) -> String {
    let status = out.status.map_or_else(|| "no exit status".to_string(), |s| format!("exit {s}"));
    let stderr = String::from_utf8_lossy(&out.stderr);
    match stderr.lines().rev().map(podssh_ws::text::one_line).find(|l| !l.is_empty()) {
        Some(line) => format!("{status}: {line}"),
        None => status,
    }
}

/// The list on stdout; at a terminal, numbered, with the question. `Ok(Some)` is the entry that
/// the user picked, `Ok(None)` the end of a list or an answer that picked nothing, and `Err` an
/// exit code.
fn show<'a>(
    probed: &'a Probed,
    interactive: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Option<&'a Entry>, i32> {
    let entries = &probed.found.entries;
    if entries.is_empty() {
        probed.log.info(&format!("{}: no process listens on a TCP port that this login can see", probed.host));
        return Ok(None);
    }
    let width = probe::width(entries);
    for (at, entry) in entries.iter().enumerate() {
        let number = if interactive { format!("{:>3}  ", at + 1) } else { String::new() };
        let _ = writeln!(out, "{number}{}", probe::line(entry, width));
    }
    let _ = out.flush();
    if !interactive {
        probed.log.info("give --target PORT to forward one of them");
        return Ok(None);
    }
    for _ in 0..ROUNDS {
        let answer = match podssh_ssh::terminal::read_line("port or row to forward (empty to quit): ", true) {
            Ok(answer) => answer,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => return Err(130),
            Err(e) => {
                probed.log.error(&format!("no answer could be read: {}", podssh_ws::text::said(&e)));
                return Err(EXIT_FAILURE);
            }
        };
        match probe::choose(answer.as_str(), entries) {
            Ok(Some(at)) => return Ok(entries.get(at)),
            Ok(None) => return Ok(None),
            Err(why) => crate::journal::line(err, LogLevel::Error, &format!("podssh forward: {why}")),
        }
    }
    crate::journal::line(err, LogLevel::Error, "podssh forward: no port was picked in the answers allowed");
    Err(EXIT_USAGE)
}

/// The forward: `podssh ssh -N -L LOCAL:HOST:PORT DESTINATION`, with the URL on stdout first.
fn forward(
    args: &ForwardArgs,
    plan: &Plan,
    port: u16,
    host: &str,
    tty: Tty,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let local = plan.local.unwrap_or_else(|| local_default(port));
    let spec = spec(local, host, port);
    // Read as -L reads it, before anything connects or prints.
    if let Err(why) = local_spec::local(&spec) {
        return Refusal::usage(why).report("forward", err);
    }
    let _ = writeln!(out, "{}", url(local));
    let _ = out.flush();
    if args.ssh.quiet == 0 {
        let line = format!(
            "podssh forward: localhost:{local} to port {port} of {}; it ends with this command",
            plan.destination
        );
        crate::journal::line(err, LogLevel::Info, &podssh_ws::text::one_line(&line));
    }
    let mut ssh = args.ssh.clone();
    ssh.destination = Some(plan.destination.clone());
    ssh.no_command = true;
    ssh.command.clear();
    ssh.local_forwards.push(spec);
    crate::ssh::run_ssh(&ssh, tty, err)
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
