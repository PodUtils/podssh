//! `podssh mux` on Unix (T-1082): a front over the control master of
//! `podssh ssh` (T-039), with no second multiplexer. `start` is `podssh ssh
//! -f -M -N -S SOCKET -o ControlPersist=TIME HOST` with the connection flags
//! given; the others are clients of that socket, as `-S` and `-O` are: a
//! session through the master with this process's stdin, stdout and stderr
//! (SCM_RIGHTS), `-O forward` and `-O cancel`, `-O check` and `-O exit`.

use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::Path;

use podssh_ssh::mux::client::{self, MuxClient, SessionRequest, Unreached};
use podssh_ssh::{Log, LogLevel, EXIT_FAILURE};
use serde_json::json;

use super::frame::{self, Ended, Why};
use super::took::runs_already;
use super::{no_mux, place, runtime, turn, MuxArgs, Spec, ASK_WAIT, NO_RUNTIME};
use crate::pager::Tty;
use crate::ssh::local_spec;

/// `start`: 0 at once when a master of the host answers, with a line that
/// names what it did not take; else the master, sent into the background
/// once its connection is up (`-f`), the host kept beside its socket, and
/// the socket's path on stdout. Two starts of one host take turns
/// ([`turn`]), so the second finds the first's master (T-1132).
pub(super) fn start(args: &MuxArgs, tty: Tty, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if let Err(refusal) = crate::pipe::listen::allowed() {
        return refusal.report("mux", err);
    }
    let host = args.host().to_string();
    let persist = match args.persist() {
        Ok(persist) => persist,
        Err(why) => return crate::relay_settings::Refusal::usage(why).report("mux", err),
    };
    let path = match place::new(&host) {
        Ok(path) => path,
        Err(refusal) => return refusal.report("mux", err),
    };
    // The child of -f runs this again: its parent holds the turn, and
    // looked already.
    let child = crate::detach::is_child();
    let _turn = if child {
        None
    } else {
        match turn::wait(&host, &path, turn::WAIT, args.ssh.verbose > 0, err) {
            Ok(turn) => turn,
            Err(code) => return code,
        }
    };
    if !child {
        if let Some(found) = place::find(&host) {
            if let Some((pid, binding)) = alive(&found, err) {
                if args.machines.env_keep.is_some() {
                    return crate::relay_settings::Refusal::config("stop the running mux before setting --env-keep")
                        .report("mux", err);
                }
                let expected = if let Some(key) = &args.mux_key {
                    use crate::ssh::resolve::{resolve_or_refuse, Env};
                    let ssh = master_args(args, &path, &persist.shown());
                    match resolve_or_refuse(&ssh, &Env::from_process())
                        .and_then(|mut r| super::binding::Binding::new(key, &mut r))
                    {
                        Ok(value) => Some(value),
                        Err(e) => return e.report("mux", err),
                    }
                } else {
                    None
                };
                let actual = binding.as_deref().map(serde_json::from_str).transpose();
                if !actual.is_ok_and(|b| expected == b) {
                    return super::binding::refusal(err);
                }
                let ran = place::flags_of(&found);
                let _ = writeln!(err, "{}", runs_already(args, pid, ran.as_deref()));
                let _ = writeln!(out, "{}", found.display());
                return 0;
            }
        }
    }
    let ssh = master_args(args, &path, &persist.shown());
    let code = crate::ssh::run_ssh(&ssh, tty, err);
    if code == 0 && !child {
        // The master listens by now: its socket is there before this file.
        if let Err(why) = place::keep_host(&path, &host) {
            let _ = writeln!(err, "podssh mux: {why}; podssh mux list names this mux by its key");
        }
        if let Some(line) = super::took::record(&args.ssh) {
            if let Err(why) = place::keep_flags(&path, &line) {
                let _ = writeln!(err, "podssh mux: {why}; mux check -v cannot name the flags of this mux");
            }
        }
        let _ = writeln!(out, "{}", path.display());
    }
    code
}

/// The command line of the master: the connection flags given, and `-f -M
/// -N -S PATH`. `ControlPersist` goes first, as the first value of a
/// keyword wins; ssh_config's `ControlMaster` and `ControlPath` lose to the
/// flags.
pub(super) fn master_args(args: &MuxArgs, path: &Path, persist: &str) -> crate::ssh::args::SshArgs {
    let mut ssh = args.ssh.clone();
    ssh.mux_env_keep.clone_from(&args.machines.env_keep);
    ssh.mux_key.clone_from(&args.mux_key);
    ssh.control_master = 1;
    // A `%` of the path is no token of ControlPath.
    ssh.control_path = Some(path.display().to_string().replace('%', "%%"));
    ssh.control_command = None;
    ssh.no_command = true;
    ssh.detach = true;
    ssh.sessions_ahead = args.ahead;
    ssh.command.clear();
    ssh.options.insert(0, format!("ControlPersist={persist}"));
    ssh
}

/// `exec`: COMMAND, or the login shell, through the master, with this process's stdin, stdout
/// and stderr (`-n`: no stdin); its exit status, or 255. With `--result`,
/// how it ended goes to the file.
pub(super) fn exec(args: &MuxArgs, command: Option<&str>, err: &mut dyn Write) -> i32 {
    let mut submitted = false;
    let code = through(args, command, &mut submitted, err);
    if args.result.is_some() || code != 0 && (args.machines.json || super::diagnostic::requested()) {
        let (ended, sent) = ended(code, args.host(), submitted);
        super::diagnostic::ended(&ended, sent);
        let Some(file) = &args.result else { return code };
        let wrote = super::outcome::write(file, None, &ended, sent, err);
        return if code == 0 { wrote } else { code };
    }
    code
}

/// How the client of the master ended, in the words of the engine's client:
/// the end that it recorded, and whether the command was sent. The master
/// gives a signal as 128 and its number alone.
fn ended(code: i32, host: &str, submitted: bool) -> (Ended, bool) {
    let why = |text: String, word: &str| Some(Why::new(text, word, super::outcome::UNKNOWN));
    let ended = |lost, why| Ended { code, signal: None, lost, why };
    match podssh_ssh::outcome::record().facts.end {
        Some("shared") => (ended(false, None), true),
        Some("no-status") => (ended(false, why("the session ended with no status".into(), frame::NO_STATUS)), true),
        Some("terminated") => (ended(true, why("a signal ended podssh mux exec".into(), "interrupted")), true),
        Some(_) => (ended(true, why(format!("the connection to {host} was lost"), "connection_lost")), true),
        None if submitted => (ended(true, why("the master gave no command status".into(), "no_answer")), true),
        None => {
            let running = place::find(host).is_some();
            let (word, kind) = if running { ("internal", "retry") } else { ("not_running", "refused") };
            let why = Why::new(format!("the mux of {host} did not run the command"), word, kind);
            (ended(false, Some(why)), false)
        }
    }
}

fn through(args: &MuxArgs, command: Option<&str>, submitted: &mut bool, err: &mut dyn Write) -> i32 {
    let host = args.host();
    let Some(path) = place::find(host) else { return say_no_mux(host, "no socket", err) };
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    let log = Log::new(LogLevel::from_flags(args.ssh.verbose, args.ssh.quiet));
    let code = runtime.block_on(async {
        let mux = match connect(&path, args, false, err).await {
            Ok(mux) => mux,
            Err(code) => return code,
        };
        said_flags(args, &path, host, err);
        let (tty, say) = super::client_exec::wanted(&args.ssh, command.is_none());
        if say {
            let _ = writeln!(err, "{}", super::client_exec::NO_TERMINAL);
        }
        let escape = args
            .ssh
            .escape_char
            .as_deref()
            .map_or(Some(b'~'), |text| podssh_ssh::escape::parse_escape_char(text).flatten());
        let request = SessionRequest {
            tty,
            agent: false,
            subsystem: false,
            escape: escape.filter(|_| tty),
            term: podssh_ssh::terminal::term_name(),
            command: command.unwrap_or_default().as_bytes().to_vec(),
            env: Vec::new(),
            host: host.to_string(),
        };
        if !args.ssh.stdin_null {
            *submitted = true;
            return mux.session(request, &log).await;
        }
        // -n, as OpenSSH's client passes /dev/null to its master.
        match std::fs::File::open("/dev/null") {
            Ok(null) => {
                *submitted = true;
                mux.session_on(request, [null.as_raw_fd(), 1, 2], &log).await
            }
            Err(e) => {
                let _ = writeln!(err, "podssh mux: -n: /dev/null: {}", podssh_ws::text::said(&e));
                EXIT_FAILURE
            }
        }
    });
    // A read of stdin may still wait in a helper thread.
    runtime.shutdown_background();
    code
}

/// `forward add` and `rm`: `-O forward` and `-O cancel` of one `-L`,
/// `-D` or `-R`, which the master serves on its own connection.
pub(super) fn forward(args: &MuxArgs, add: bool, spec: &Spec, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let host = args.host();
    let read = match spec {
        Spec::Local(s) => local_spec::local(s).map(|spec| crate::ssh::control::fwd_of(&spec)),
        Spec::Dynamic(s) => local_spec::dynamic(s).map(|spec| crate::ssh::control::fwd_of(&spec)),
        Spec::Remote(s) => {
            crate::ssh::forward::parse_remote(s).map(|forward| crate::ssh::control::remote_fwd(&forward))
        }
    };
    let fwd = match read {
        Ok(fwd) => fwd,
        Err(why) => return crate::relay_settings::Refusal::usage(why).report("mux", err),
    };
    let Some(path) = place::find(host) else { return say_no_mux(host, "no socket", err) };
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    runtime.block_on(async {
        let mut mux = match connect(&path, args, false, err).await {
            Ok(mux) => mux,
            Err(code) => return code,
        };
        match mux.forward(fwd, !add).await {
            Ok(Some(port)) => {
                let _ = writeln!(out, "{port}");
                0
            }
            Ok(None) => 0,
            Err(why) => {
                let what = if add { "the forward" } else { "the cancel of the forward" };
                let _ = writeln!(err, "podssh mux: the master of {host} refused {what}: {why}");
                EXIT_FAILURE
            }
        }
    })
}

/// `check`: `running`, the master's pid and its socket on stdout.
pub(super) fn check(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let host = args.host();
    let json = args.machines.json;
    let found = place::find(host);
    let answer = found.as_ref().and_then(|path| Some((path, alive(path, err)?)));
    match answer {
        Some((path, (pid, binding))) => {
            if !admits(args, binding.as_deref()) {
                return super::binding::refusal(err);
            }
            if json {
                let fields = json!({"name": host, "state": "up", "connected": true, "pid": pid, "place": path});
                return super::client::checked(fields, 0, out);
            }
            let _ = writeln!(out, "running\t{pid}\t{}", path.display());
            said_flags(args, path, host, err);
            0
        }
        None => {
            let why = found.map_or("no socket".into(), |path| format!("nothing answers on {}", path.display()));
            if !json {
                return say_no_mux(host, &why, err);
            }
            let fields = json!({"error": no_mux(host, &why), "reason_code": "not_running", "kind": "refused"});
            super::client::checked(fields, EXIT_FAILURE, out)
        }
    }
}

/// At `-v`, the node's flags that the mux of `host` took at its start, as
/// one line on stderr (T-1156); none when it took none.
fn said_flags(args: &MuxArgs, path: &Path, host: &str, err: &mut dyn Write) {
    if args.ssh.verbose == 0 {
        return;
    }
    if let Some(words) = place::flags_of(path).as_deref().and_then(super::took::shown) {
        let _ = writeln!(err, "podssh mux: the mux of {host} took {}", podssh_ws::text::plain(&words));
    }
}

/// `stop`: `-O exit`; the master ends, and its connection.
pub(super) fn stop(args: &MuxArgs, err: &mut dyn Write) -> i32 {
    let host = args.host();
    let Some(path) = place::find(host) else { return say_no_mux(host, "no socket", err) };
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    runtime.block_on(async {
        let mut mux = match connect(&path, args, true, err).await {
            Ok(mux) => mux,
            Err(code) => return code,
        };
        match tokio::time::timeout(ASK_WAIT, mux.terminate()).await {
            Ok(Ok(())) => {
                place::forget_host(&path);
                0
            }
            Ok(Err(why)) => {
                let _ = writeln!(err, "podssh mux: the master of {host}: {why}");
                EXIT_FAILURE
            }
            Err(_) => {
                let wait = ASK_WAIT.as_secs();
                let _ = writeln!(err, "podssh mux: the master of {host} gave no answer within {wait} s");
                EXIT_FAILURE
            }
        }
    })
}

/// `list`: a line for each socket of the cache's directories: its host as
/// `start` named it, `running` and the pid or `no-answer` and `-`, and its
/// path; four fields with a tab between.
pub(super) fn list(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let (found, unreadable) = place::all();
    let mut rows = Vec::new();
    for (dir, why) in &unreadable {
        let _ = writeln!(err, "podssh mux: {dir}: {why}");
    }
    if found.is_empty() && !args.machines.json {
        let _ = writeln!(err, "podssh mux: no mux runs");
        return 0;
    }
    for (host, path) in found {
        let mut quiet = std::io::sink();
        let pid = alive(&path, &mut quiet).map(|(pid, _)| u64::from(pid));
        super::client::list_row(args, &mut rows, &host, pid, &path.display().to_string(), out);
    }
    super::client::list_end(args, rows, out)
}

/// The master's pid, within [`ASK_WAIT`]; `None` when nothing answers.
fn alive(path: &Path, err: &mut dyn Write) -> Option<(u32, Option<String>)> {
    let runtime = runtime(err)?;
    let pid = runtime.block_on(async {
        let asked = async {
            let mut mux = client::connect(path).await.ok()?;
            Some((mux.alive().await.ok()?, mux.binding().map(str::to_owned)))
        };
        tokio::time::timeout(ASK_WAIT, asked).await.ok().flatten()
    });
    runtime.shutdown_background();
    pid
}

fn admits(args: &MuxArgs, encoded: Option<&str>) -> bool {
    let Some(encoded) = encoded else { return args.mux_key.is_none() };
    serde_json::from_str::<super::binding::Binding>(encoded)
        .is_ok_and(|b| b.admits(args.host(), args.mux_key.as_ref().and(args.ssh.destination.as_deref())))
}

/// The master at `path`, or the exit code once the line is said.
/// With `sweep` (`stop`), a socket that refuses is a master that died: its
/// files go, so that nothing stays for `list` to show (T-1225).
async fn connect(path: &Path, args: &MuxArgs, sweep: bool, err: &mut dyn Write) -> Result<MuxClient, i32> {
    let host = args.host();
    match tokio::time::timeout(ASK_WAIT, client::connect(path)).await {
        Ok(Ok(mux)) if admits(args, mux.binding()) => Ok(mux),
        Ok(Ok(_)) => Err(super::binding::refusal(err)),
        Ok(Err(Unreached::NoMaster(e))) => {
            if sweep && e.kind() == std::io::ErrorKind::ConnectionRefused && place::forget(path) {
                let _ = writeln!(err, "podssh mux: the master of {host} was gone; its stale files are removed");
                return Err(EXIT_FAILURE);
            }
            Err(say_no_mux(host, &format!("{}: {}", path.display(), podssh_ws::text::said(&e)), err))
        }
        Ok(Err(Unreached::Broken(why))) => {
            let _ = writeln!(err, "podssh mux: {}: {}", path.display(), podssh_ws::text::plain(&why));
            Err(EXIT_FAILURE)
        }
        Err(_) => {
            Err(say_no_mux(host, &format!("{} gave no hello within {} s", path.display(), ASK_WAIT.as_secs()), err))
        }
    }
}

/// That line, and its code: 255, as OpenSSH's `-O` gives with no master.
#[cfg(unix)]
fn say_no_mux(host: &str, why: &str, err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "podssh mux: {}", no_mux(host, why));
    podssh_ssh::EXIT_FAILURE
}
