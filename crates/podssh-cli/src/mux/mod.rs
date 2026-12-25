//! `podssh mux` (T-1082): one warm connection for each host, held in the
//! background, which each command and each forward of the host reuses, as
//! OpenSSH's `ControlMaster` does; Win32-OpenSSH has none.
//!
//! **Two multiplexers.** On Unix `mux` with no home is a front over the control master of
//! `podssh ssh` (T-039): `start` runs `podssh ssh -f -M -N -S SOCKET -o
//! ControlPersist=...` (this binary again, `--detach`, T-380); `exec`,
//! `forward`, `check` and `stop` are its client (`-S`, `-O forward`, `-O
//! cancel`, `-O check`, `-O exit`). The socket's place comes from the host,
//! so no `-S PATH` is typed. Windows passes no descriptor between processes,
//! which that protocol needs: there the mux is the [`engine`], which is
//! `start` itself, sent into the background the same way, and the bytes of a
//! command go over a local stream of this user's in frames ([`frame`]). With
//! `--home DIR` (or `PODSSH_MUX_HOME`) each system uses the engine, and the
//! names of its sockets and pipes come from the home ([`local`]).
//!
//! **A listener that the user asks for** (AGENTS.md, rule 2): the socket or
//! the pipe is made only by `start`, after `PODSSH_LISTEN` is read (78), and
//! its bind is the probe. A client of another user is closed. `forward add`
//! asks the mux for a listener, so it reads `PODSSH_LISTEN` too, before it
//! asks (T-1114): the mux's own run read it at its start, not now.

pub(crate) mod binding;
mod place;
mod took;

mod frame;
mod outcome;
mod turn;

#[cfg(any(unix, windows))]
mod client;
#[cfg(any(unix, windows))]
mod client_exec;
#[cfg(any(unix, windows))]
pub mod connect;
#[cfg(any(unix, windows))]
mod engine;
#[cfg(any(unix, windows))]
mod local;
#[cfg(any(unix, windows))]
mod local_key;
#[cfg(unix)]
mod unix;
#[cfg(unix)]
mod unix_sock;
#[cfg(windows)]
mod win_pipe;

#[cfg(test)]
mod tests;

use std::io::Write;
use std::time::Duration;

use clap::ArgMatches;

use crate::exitmap::sysexits::EX_SOFTWARE;
use crate::pager::Tty;
use crate::relay_settings::Refusal;
use crate::ssh::args::SshArgs;
use crate::ssh::control::Persist;

const SUBCOMMANDS: &str = "start, exec, forward, connect, ssh-config, check, stop or list";
/// How long a client waits for a mux's answer to a short request.
pub const ASK_WAIT: Duration = Duration::from_secs(5);

/// A forward that `forward add` or `rm` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spec {
    /// `-L SPEC`.
    Local(String),
    /// `-D SPEC`.
    Dynamic(String),
    /// `-R SPEC`.
    Remote(String),
}

/// `mux`'s command line as parsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MuxArgs {
    pub subcommand: Option<String>,
    /// The word after the subcommand: the host, or `add` or `rm` of `forward`.
    pub word: Option<String>,
    /// The word after it: the host of `forward`, or the first word of the
    /// command of `exec`.
    pub second: Option<String>,
    /// The rest of the command of `exec`.
    pub rest: Vec<String>,
    /// The connection flags, read as `ssh` reads them; `-L`, `-D`, `-t` and
    /// `-n` too.
    pub ssh: SshArgs,
    /// `--control-persist yes|TIME`.
    pub control_persist: Option<String>,
    /// `--home DIR`: the installation, and with it the engine.
    pub home: Option<String>,
    /// `--no-reconnect`: the mux ends with its connection.
    pub no_reconnect: bool,
    /// `-o ConnectTimeout=SECONDS` of `exec`: how long the command may wait
    /// to be sent; [`check`] reads it.
    pub within: Option<u64>,
    /// `--ahead N`: the sessions that wait open.
    pub ahead: Option<usize>,
    /// `--ahead`'s value where it is no number in its range.
    pub bad_ahead: Option<String>,
    /// `--result FILE` of `exec`.
    pub result: Option<String>,
    /// The caller-resolved name of the mux, shared by aliases of one destination.
    pub mux_key: Option<String>,
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl MuxArgs {
    pub fn from_matches(m: &ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> Self {
        let one = |id: &str| m.get_one::<String>(id).cloned();
        let mut ssh = SshArgs::from_matches(m);
        // The positionals are mux's own: the host is set once it is known.
        ssh.destination = None;
        ssh.command.clear();
        let ahead = one("ahead");
        let number = |text: &String| text.parse().ok().filter(|n| *n <= podssh_ssh::warm::sessions::AHEAD_MOST);
        MuxArgs {
            subcommand: one("subcommand"),
            word: one("word"),
            second: one("second"),
            rest: m.get_many::<String>("remote-command").map(|v| v.cloned().collect()).unwrap_or_default(),
            ssh,
            control_persist: one("control-persist"),
            home: one("home"),
            no_reconnect: m.get_flag("no-reconnect"),
            within: None,
            bad_ahead: ahead.clone().filter(|text| number(text).is_none()),
            ahead: ahead.as_ref().and_then(number),
            result: one("result"),
            mux_key: one("mux-key"),
            refused,
        }
    }

    /// The host, once [`check`] passed.
    fn host(&self) -> &str {
        self.mux_key.as_deref().or(self.ssh.destination.as_deref()).unwrap_or_default()
    }

    /// `--home`, else `PODSSH_MUX_HOME`: the installation that is asked for.
    #[cfg(any(unix, windows))]
    fn home(&self) -> Option<std::path::PathBuf> {
        let given = self.home.clone().map(std::ffi::OsString::from);
        given.or_else(|| std::env::var_os(local::HOME_ENV)).filter(|dir| !dir.is_empty()).map(Into::into)
    }

    /// Whether the engine serves this mux: each on Windows, one of a home on
    /// Unix.
    fn engine(&self) -> bool {
        #[cfg(any(unix, windows))]
        return cfg!(windows) || self.home().is_some();
        #[cfg(not(any(unix, windows)))]
        false
    }

    /// `--control-persist`, or none given: until `stop`.
    fn persist(&self) -> Result<Persist, String> {
        match self.control_persist.as_deref() {
            None => Ok(Persist::Forever),
            Some(text) => Persist::parse(text)
                .ok_or_else(|| format!("--control-persist {text}: yes, no, or a time such as 600, 10m or 1h30m")),
        }
    }
}

/// What the command line asks for, once checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ask {
    Start,
    Exec(String),
    Forward {
        add: bool,
        spec: Spec,
    },
    /// `ssh-config`, and the name that `ssh` gets.
    SshConfig(Option<String>),
    Connect,
    /// `forward list`.
    Forwards,
    Check,
    Stop,
    List,
}

/// Run `podssh mux`; the process exit code.
pub fn run(args: &MuxArgs, tty: Tty, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if args.subcommand.as_deref() == Some("helper") {
        return helper(args.word.as_deref(), out, err);
    }
    let mut args = args.clone();
    let ask = match check(&mut args) {
        Ok(ask) => ask,
        Err(refusal) => return refusal.report("mux", err),
    };
    // -q: no line of podssh's own once the command line passed, errors
    // included, as for `podssh session`; the exit code stays. `start` gives
    // -q to the master, which says what it says itself.
    let mut sink = std::io::sink();
    let err: &mut dyn Write = if args.ssh.quiet > 0 && ask != Ask::Start { &mut sink } else { err };
    if matches!(ask, Ask::Forward { add: true, spec: Spec::Local(_) | Spec::Dynamic(_) }) {
        if let Err(refusal) = crate::pipe::listen::allowed() {
            return refusal.report("mux", err);
        }
    }
    if let Some(file) = &args.result {
        if let Some(why) = crate::ssh::result::no_place_for(outcome::FLAG, file) {
            let _ = writeln!(err, "podssh mux: {why}");
            return crate::exitmap::sysexits::EX_CANTCREAT;
        }
    }
    act(&args, ask, tty, out, err)
}

/// `mux helper`, which a mux runs on its machine where the sshd there forbids
/// forwards: they go over the stdin and stdout of this run. No command for a
/// person, so the help does not name it.
fn helper(word: Option<&str>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if word == Some("probe") {
        let _ = writeln!(out, "{}", podssh_ssh::warm::helper::far::probe());
        return 0;
    }
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    runtime.block_on(podssh_ssh::warm::helper::far::serve(tokio::io::stdin(), tokio::io::stdout()));
    runtime.shutdown_background();
    0
}

/// Through the engine: each mux of Windows, and each mux of a home.
#[cfg(any(unix, windows))]
fn act(args: &MuxArgs, ask: Ask, tty: Tty, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    #[cfg(unix)]
    if !args.engine() {
        return match ask {
            Ask::Start => unix::start(args, tty, out, err),
            Ask::Exec(command) => unix::exec(args, &command, err),
            Ask::Forward { add, spec } => unix::forward(args, add, &spec, out, err),
            // `check` refused them: the socket of a control master takes
            // `ssh -S`, and it keeps no list of its forwards.
            Ask::Connect | Ask::SshConfig(_) | Ask::Forwards => crate::exitmap::sysexits::EX_USAGE,
            Ask::Check => unix::check(args, out, err),
            Ask::Stop => unix::stop(args, err),
            Ask::List => unix::list(out, err),
        };
    }
    match ask {
        Ask::Start => client::start(args, tty, out, err),
        Ask::Exec(command) => client_exec::exec(args, &command, out, err),
        Ask::Forward { add, spec } => client::forward(args, add, &spec, err),
        Ask::Connect => connect::run(args, err),
        Ask::SshConfig(name) => connect::ssh_config(args, name.as_deref(), out, err),
        Ask::Forwards => client::forwards(args, out, err),
        Ask::Check => client::check(args, out, err),
        Ask::Stop => client::stop(args, err),
        Ask::List => client::list(args, out, err),
    }
}

/// The other systems: neither a Unix socket nor a named pipe.
#[cfg(not(any(unix, windows)))]
fn act(_: &MuxArgs, _: Ask, _: Tty, _: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "podssh mux: this system has neither a Unix socket nor a named pipe for a mux");
    crate::exit_codes::EXIT_NOT_IMPLEMENTED
}

/// The usage errors of `podssh mux`, before anything runs; the host goes
/// into the connection flags.
pub(crate) fn check(args: &mut MuxArgs) -> Result<Ask, Refusal> {
    let sub = args.subcommand.clone().ok_or_else(|| format!("give a subcommand: {SUBCOMMANDS}"))?;
    if !matches!(sub.as_str(), "start" | "exec" | "forward" | "connect" | "ssh-config" | "check" | "stop" | "list") {
        return Err(format!("no subcommand {sub:?}: {SUBCOMMANDS}").into());
    }
    if let Some(key) = &args.mux_key {
        if sub == "list" || key.is_empty() || place::key(key) != *key {
            return Err("--mux-key takes a plain host name or handle and a subcommand for one host".into());
        }
    }
    if sub == "exec" && args.engine() {
        args.within = connect_timeout(&mut args.ssh)?;
    }
    let ssh = &args.ssh;
    let forwards =
        ![&ssh.local_forwards, &ssh.dynamic_forwards, &ssh.remote_forwards].iter().all(|specs| specs.is_empty());
    for (given, flag, takes) in [
        (args.control_persist.is_some(), "--control-persist", &["start"][..]),
        (args.ahead.is_some() || args.bad_ahead.is_some(), "--ahead", &["start"][..]),
        (args.result.is_some(), "--result", &["exec"][..]),
        (args.no_reconnect, "--no-reconnect", &["start"][..]),
        (forwards, "-R, -L and -D", &["start", "forward"][..]),
        (ssh.tty > 0, "-t", &["exec"][..]),
        (ssh.stdin_null, "-n", &["exec"][..]),
        (connection_flags(ssh), "a connection flag", &["start"][..]),
    ] {
        if given && !takes.contains(&sub.as_str()) {
            return Err(format!("{flag} is for {}", takes.join(" and ")).into());
        }
    }
    if cfg!(windows) && ssh.tty > 0 {
        return Err("-t: a mux on Windows carries the bytes of a command, with no pty; podssh ssh -t HOST runs one"
            .to_string()
            .into());
    }
    if !args.engine() && args.no_reconnect {
        return Err("--no-reconnect is for a mux of a home on this system: give --home DIR".into());
    }
    if !args.engine() && matches!(sub.as_str(), "connect" | "ssh-config") {
        return Err(format!("{sub} is for a mux of a home on this system: give --home DIR").into());
    }
    if cfg!(unix) && args.engine() && args.ssh.tty > 0 {
        return Err(
            "-t: a mux of a home carries the bytes of a command, with no pty; podssh ssh -t HOST runs one".into()
        );
    }
    if let Some(text) = &args.bad_ahead {
        let most = podssh_ssh::warm::sessions::AHEAD_MOST;
        return Err(format!("--ahead {text}: a number of sessions from 0 to {most}").into());
    }
    args.persist()?;
    let (word, second, rest) = (args.word.clone(), args.second.clone(), args.rest.clone());
    if sub == "list" {
        if word.is_some() {
            return Err("list takes no host: it names each mux".into());
        }
        return Ok(Ask::List);
    }
    let usage = |form: &str| format!("give the host: podssh mux {sub} [OPTIONS] {form}");
    let (host, ask) = match sub.as_str() {
        "forward" => {
            let add =
                match word.as_deref() {
                    Some("add") => true,
                    Some("rm") => false,
                    Some("list") => {
                        let host = second.filter(|_| rest.is_empty() && !forwards);
                        args.ssh.destination = Some(host.ok_or("give the host alone: podssh mux forward list HOST")?);
                        return match args.engine() {
                            true => Ok(Ask::Forwards),
                            false => Err("forward list is for a mux of a home on this system: give --home DIR".into()),
                        };
                    }
                    _ => return Err(
                        "forward takes add or rm, and list for a mux of a home: podssh mux forward add|rm -R SPEC HOST"
                            .into(),
                    ),
                };
            let host = second.ok_or_else(|| usage("add|rm -R SPEC HOST"))?;
            if !rest.is_empty() {
                return Err("forward takes add or rm, the forward and the host, and nothing after".into());
            }
            let given =
                (ssh.local_forwards.as_slice(), ssh.dynamic_forwards.as_slice(), ssh.remote_forwards.as_slice());
            let spec = match given {
                ([one], [], []) => Spec::Local(one.clone()),
                ([], [one], []) => Spec::Dynamic(one.clone()),
                ([], [], [one]) => Spec::Remote(one.clone()),
                _ => return Err("forward takes one forward: -R SPEC, -L SPEC or -D SPEC".into()),
            };
            // The spec is read here, so a bad one is refused before any
            // connection, with the words of -R, -L and -D.
            match &spec {
                Spec::Local(s) => drop(crate::ssh::local_spec::local(s)?),
                Spec::Dynamic(s) => drop(crate::ssh::local_spec::dynamic(s)?),
                Spec::Remote(s) => drop(crate::ssh::forward::parse_remote(s)?),
            };
            (host, Ask::Forward { add, spec })
        }
        "exec" => {
            let host = word.ok_or_else(|| usage("HOST COMMAND"))?;
            let first = second.ok_or("give the command: podssh mux exec [OPTIONS] HOST COMMAND")?;
            let command = std::iter::once(first).chain(rest).collect::<Vec<_>>().join(" ");
            (host, Ask::Exec(command))
        }
        "ssh-config" => {
            let host = word.ok_or_else(|| usage("HOST [NAME]"))?;
            if !rest.is_empty() {
                return Err("ssh-config takes the host and the name that ssh gets, and nothing after".into());
            }
            (host, Ask::SshConfig(second))
        }
        _ => {
            let host = word.ok_or_else(|| usage("HOST"))?;
            if second.is_some() || !rest.is_empty() {
                return Err(format!("{sub} takes the host alone; podssh mux exec HOST COMMAND runs a command").into());
            }
            let ask = match sub.as_str() {
                "start" => Ask::Start,
                "check" => Ask::Check,
                "connect" => Ask::Connect,
                _ => Ask::Stop,
            };
            (host, ask)
        }
    };
    if host.starts_with('-') {
        return Err(format!("{host}: a host does not start with -").into());
    }
    args.ssh.destination = Some(host);
    Ok(ask)
}

/// The `ConnectTimeout` of `exec`, taken out of its `-o`: the one keyword of
/// a connection that a command of the engine has a use for.
fn connect_timeout(ssh: &mut SshArgs) -> Result<Option<u64>, String> {
    let mut settings = crate::ssh::options::Settings::default();
    let is_it = |raw: &str| {
        let name = raw.trim_start().split(|c: char| c == '=' || c.is_whitespace()).next();
        name.is_some_and(|name| name.eq_ignore_ascii_case("ConnectTimeout"))
    };
    for list in [&mut ssh.options, &mut ssh.long_options] {
        for raw in list.iter().filter(|raw| is_it(raw)) {
            settings.apply(raw)?;
        }
        list.retain(|raw| !is_it(raw));
    }
    Ok(settings.connect_timeout)
}

/// Whether a flag of the connection was given: each field of `SshArgs` but
/// the positionals, `-v`, `-q`, and the flags that mux reads itself.
fn connection_flags(ssh: &SshArgs) -> bool {
    let mut given = ssh.clone();
    given.destination = None;
    given.command.clear();
    given.verbose = 0;
    given.quiet = 0;
    given.local_forwards.clear();
    given.dynamic_forwards.clear();
    given.remote_forwards.clear();
    given.tty = 0;
    given.stdin_null = false;
    given != SshArgs::default()
}

/// The line of a `start` that found its host's mux running: that mux keeps
/// the forwards and the flags of its own start, so the line names each that
/// this one gave and the mux did not take (T-1114), and how to add a forward.
/// `ran` is the flags line of the running mux, where it kept one: a `-p` that
/// differs from its port says which port the mux serves (T-1225).
pub(crate) fn runs_already(args: &MuxArgs, pid: impl std::fmt::Display, ran: Option<&str>) -> String {
    let host = args.host();
    let ssh = &args.ssh;
    let mut not_taken: Vec<String> = ssh.local_forwards.iter().map(|s| format!("-L {s}")).collect();
    not_taken.extend(ssh.dynamic_forwards.iter().map(|s| format!("-D {s}")));
    not_taken.extend(ssh.remote_forwards.iter().map(|s| format!("-R {s}")));
    if let Some(persist) = &args.control_persist {
        not_taken.push(format!("--control-persist {persist}"));
    }
    // The node's flags are named one by one; the others as a group. A port
    // that the mux has already is no news.
    let ran_port = ran.and_then(took::port_of);
    let new_port = ssh.port.as_deref().filter(|port| ran_port != Some(*port));
    let mut words = took::words(ssh);
    if ssh.port.is_some() && new_port.is_none() {
        words.retain(|word| !word.starts_with("-p "));
    }
    not_taken.extend(words);
    let mut rest = ssh.clone();
    took::clear(&mut rest);
    if connection_flags(&rest) {
        not_taken.push("the connection flags".into());
    }
    let mut line = format!("podssh mux: the mux of {host} runs already (pid {pid})");
    if !not_taken.is_empty() {
        let local = !ssh.local_forwards.is_empty() || !ssh.dynamic_forwards.is_empty();
        let flag = if local { Some("-L") } else { (!ssh.remote_forwards.is_empty()).then_some("-R") };
        line.push_str(&format!("; it keeps those of its own start and took none of {}", not_taken.join(", ")));
        if let Some(flag) = flag {
            line.push_str(&format!(": podssh mux forward add {flag} SPEC {host} adds a forward to it"));
        }
        if let Some(port) = new_port {
            let kept = ran_port.map_or("the port of its own start".to_string(), |p| format!("port {p}"));
            line.push_str(&format!("; it runs for {kept}, not for port {port}"));
        }
    }
    line
}

/// A runtime for one run, or the line that says why there is none.
pub(crate) fn runtime(err: &mut dyn Write) -> Option<tokio::runtime::Runtime> {
    match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => Some(runtime),
        Err(e) => {
            let _ = writeln!(err, "podssh mux: could not start the async runtime: {}", podssh_ws::text::said(&e));
            None
        }
    }
}

/// The exit code of a run that could not start its runtime.
pub(crate) const NO_RUNTIME: i32 = EX_SOFTWARE;

/// Why nothing was asked of the mux of `host`: none answers.
fn no_mux(host: &str, why: &str) -> String {
    format!("no mux of {host} answers ({why}); start one with podssh mux start {host}")
}

/// That line, and its code: 255, as OpenSSH's `-O` gives with no master.
#[cfg(unix)]
fn say_no_mux(host: &str, why: &str, err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "podssh mux: {}", no_mux(host, why));
    podssh_ssh::EXIT_FAILURE
}
