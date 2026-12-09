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

use super::{no_mux, place, runs_already, runtime, turn, MuxArgs, Spec, ASK_WAIT, NO_RUNTIME};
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
        match wait_turn(&host, &path, args.ssh.verbose > 0, err) {
            Ok(turn) => turn,
            Err(code) => return code,
        }
    };
    if !child {
        if let Some(found) = place::find(&host) {
            if let Some(pid) = alive(&found, err) {
                let _ = writeln!(err, "{}", runs_already(args, pid));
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

/// The turn of this start of `host`, whose socket goes to `path`; `None`
/// where no lock can be had, said at `-v`. Another start that holds it past
/// [`turn::WAIT`] ends this one with 75 and a line: it may wait at a prompt.
fn wait_turn(host: &str, path: &Path, verbose: bool, err: &mut dyn Write) -> Result<Option<turn::Held>, i32> {
    let lock = turn::path_of(path);
    match turn::take(path, turn::WAIT) {
        turn::Turn::Held(held) => Ok(Some(held)),
        turn::Turn::Busy(pid) => {
            let by = pid.map_or_else(String::new, |pid| format!(" (pid {pid})"));
            let _ = writeln!(
                err,
                "podssh mux: another start of {host}{by} still holds {} after {} s, and may wait at a prompt; \
                 run podssh mux start {host} again once it ends",
                lock.display(),
                turn::WAIT.as_secs()
            );
            Err(crate::exitmap::sysexits::EX_TEMPFAIL)
        }
        turn::Turn::Unlocked(why) => {
            if verbose {
                let _ = writeln!(err, "podssh mux: {}: {why}; this start waits for no other", lock.display());
            }
            Ok(None)
        }
    }
}

/// The command line of the master: the connection flags given, and `-f -M
/// -N -S PATH`. `ControlPersist` goes first, as the first value of a
/// keyword wins; ssh_config's `ControlMaster` and `ControlPath` lose to the
/// flags.
pub(super) fn master_args(args: &MuxArgs, path: &Path, persist: &str) -> crate::ssh::args::SshArgs {
    let mut ssh = args.ssh.clone();
    ssh.control_master = 1;
    // A `%` of the path is no token of ControlPath.
    ssh.control_path = Some(path.display().to_string().replace('%', "%%"));
    ssh.control_command = None;
    ssh.no_command = true;
    ssh.detach = true;
    ssh.command.clear();
    ssh.options.insert(0, format!("ControlPersist={persist}"));
    ssh
}

/// `exec`: COMMAND through the master, with this process's stdin, stdout
/// and stderr (`-n`: no stdin); its exit status, or 255.
pub(super) fn exec(args: &MuxArgs, command: &str, _out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let host = args.host();
    let Some(path) = place::find(host) else { return no_mux(host, "no socket", err) };
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    let log = Log::new(LogLevel::from_flags(args.ssh.verbose, args.ssh.quiet));
    let code = runtime.block_on(async {
        let mux = match connect(&path, host, err).await {
            Ok(mux) => mux,
            Err(code) => return code,
        };
        said_flags(args, &path, host, err);
        let tty = args.ssh.tty > 0;
        let request = SessionRequest {
            tty,
            agent: false,
            subsystem: false,
            escape: tty.then_some(b'~'),
            term: podssh_ssh::terminal::term_name(),
            command: command.as_bytes().to_vec(),
            env: Vec::new(),
            host: host.to_string(),
        };
        if !args.ssh.stdin_null {
            return mux.session(request, &log).await;
        }
        // -n, as OpenSSH's client passes /dev/null to its master.
        match std::fs::File::open("/dev/null") {
            Ok(null) => mux.session_on(request, [null.as_raw_fd(), 1, 2], &log).await,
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

/// `forward add` and `rm`: `-O forward` and `-O cancel` of one `-L` or
/// `-D`, which the master serves on its own connection.
pub(super) fn forward(args: &MuxArgs, add: bool, spec: &Spec, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let host = args.host();
    let read = match spec {
        Spec::Local(s) => local_spec::local(s),
        Spec::Dynamic(s) => local_spec::dynamic(s),
    };
    let fwd = match read {
        Ok(spec) => crate::ssh::control::fwd_of(&spec),
        Err(why) => return crate::relay_settings::Refusal::usage(why).report("mux", err),
    };
    let Some(path) = place::find(host) else { return no_mux(host, "no socket", err) };
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    runtime.block_on(async {
        let mut mux = match connect(&path, host, err).await {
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
    let Some(path) = place::find(host) else { return no_mux(host, "no socket", err) };
    match alive(&path, err) {
        Some(pid) => {
            let _ = writeln!(out, "running\t{pid}\t{}", path.display());
            said_flags(args, &path, host, err);
            0
        }
        None => no_mux(host, &format!("nothing answers on {}", path.display()), err),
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
    let Some(path) = place::find(host) else { return no_mux(host, "no socket", err) };
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    runtime.block_on(async {
        let mut mux = match connect(&path, host, err).await {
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
pub(super) fn list(out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let (found, unreadable) = place::all();
    for (dir, why) in &unreadable {
        let _ = writeln!(err, "podssh mux: {dir}: {why}");
    }
    if found.is_empty() {
        let _ = writeln!(err, "podssh mux: no mux runs");
        return 0;
    }
    for (host, path) in found {
        let mut quiet = std::io::sink();
        let state = alive(&path, &mut quiet).map_or_else(|| "no-answer\t-".into(), |pid| format!("running\t{pid}"));
        let _ = writeln!(out, "{host}\t{state}\t{}", path.display());
    }
    0
}

/// The master's pid, within [`ASK_WAIT`]; `None` when nothing answers.
fn alive(path: &Path, err: &mut dyn Write) -> Option<u32> {
    let runtime = runtime(err)?;
    let pid = runtime.block_on(async {
        let asked = async {
            let mut mux = client::connect(path).await.ok()?;
            mux.alive().await.ok()
        };
        tokio::time::timeout(ASK_WAIT, asked).await.ok().flatten()
    });
    runtime.shutdown_background();
    pid
}

/// The master at `path`, or the exit code once the line is said.
async fn connect(path: &Path, host: &str, err: &mut dyn Write) -> Result<MuxClient, i32> {
    match tokio::time::timeout(ASK_WAIT, client::connect(path)).await {
        Ok(Ok(mux)) => Ok(mux),
        Ok(Err(Unreached::NoMaster(e))) => {
            Err(no_mux(host, &format!("{}: {}", path.display(), podssh_ws::text::said(&e)), err))
        }
        Ok(Err(Unreached::Broken(why))) => {
            let _ = writeln!(err, "podssh mux: {}: {}", path.display(), podssh_ws::text::plain(&why));
            Err(EXIT_FAILURE)
        }
        Err(_) => Err(no_mux(host, &format!("{} gave no hello within {} s", path.display(), ASK_WAIT.as_secs()), err)),
    }
}
