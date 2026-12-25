//! `podssh session start` (T-186): `serve` in the background, as a child of
//! this binary that leaves this process's session (setsid; on Windows a
//! process with no console), and its stdout and stderr once it is ready
//! (`--detach`). Before the child starts, `start` makes the refusals of
//! `serve` itself (64, 73, 78), and refuses a name that runs already (75, as a
//! second `--detach-name` is refused). Then
//! it passes on what the child says on stderr until its line of ready, and
//! exits 0 with the socket's path on stdout (74 when stdout refuses it, its
//! line naming the session that runs); or with the child's own code,
//! when the child ended first: 77 for a bind that the host refuses, 255 for
//! a connection or a login that failed. When the child is not ready within
//! `--timeout`, it is stopped, and `start` exits 75.

use std::io::Write;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader, Lines};

use super::{place, wire, SessionArgs};
use crate::exitmap::sysexits::{EX_SOFTWARE, EX_TEMPFAIL};

/// Run `podssh session start`; the exit code.
pub fn run(args: &SessionArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if let Err(refusal) = super::daemon::plan(args) {
        return refusal.report("session", err);
    }
    let timeout = match args.timeout.as_deref().map(|t| super::duration("--timeout", t)).transpose() {
        Ok(timeout) => timeout.unwrap_or(super::DEFAULT_TIMEOUT),
        Err(why) => return crate::relay_settings::Refusal::usage(why).report("session", err),
    };
    let mut sink = std::io::sink();
    let err = super::said(args, err, &mut sink);
    let Some(runtime) = super::runtime(err) else { return super::NO_RUNTIME };
    let code = runtime.block_on(start(args, timeout, out, err));
    // The child runs on; a read of its pipes may still wait.
    runtime.shutdown_background();
    code
}

async fn start(args: &SessionArgs, timeout: Duration, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let name = args.name();
    if let Some(path) = place::find(name, args.socket.as_deref()) {
        if let Ok(fields) = super::client::ask(&path, &wire::request(name, &wire::Op::Info), ASK_WAIT, None).await {
            let state = fields.get("state").and_then(|s| s.as_str()).unwrap_or("running");
            let _ = writeln!(err, "podssh session: {name} is there already ({state}), at {path}: stop it first");
            // A name that runs already, as a second --detach-name: 75. 69
            // says that no session of the name answers (T-1130).
            return EX_TEMPFAIL;
        }
    }
    // Each way to start this binary again, `/proc/self/exe` first (T-380).
    let mut tried = Vec::new();
    let mut started = None;
    for binary in crate::detach::binaries() {
        let mut cmd = std::process::Command::new(&binary);
        // The child's first word (T-380): it releases each descriptor that it
        // inherited, as a caller's pipe that it kept would never end. The
        // words after start's own: the subcommand came first (`check`).
        cmd.arg(crate::detach::CHILD_FLAG).args(["session", "serve", "--detach"]).args(args.argv.iter().skip(1));
        match Daemon::start(cmd, err) {
            Ok(child) => {
                started = Some(child);
                break;
            }
            Err(e) => tried.push(format!("{}: {}", binary.display(), podssh_ws::text::said(&e))),
        }
    }
    let Some(mut child) = started else {
        let _ = writeln!(err, "podssh session: the session's podssh did not start: {}", tried.join("; "));
        return EX_SOFTWARE;
    };
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        child.kill();
        return EX_SOFTWARE;
    };
    let mut lines = BufReader::new(stdout).lines();
    let mut said = BufReader::new(stderr).lines();
    let mut said_open = true;
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => {
                    let Some(socket) = wire::ready_socket(&line) else { continue };
                    // What the child said before it was ready, then where it is.
                    pass_on(&mut said, err, Duration::from_millis(300)).await;
                    let wrote = writeln!(out, "{socket}").and_then(|()| out.flush());
                    // The session runs on: the line that takes the place of
                    // the plain one names it and its socket (T-1130).
                    if let Err(e) = &wrote
                        && crate::output::failed(e)
                    {
                        crate::output::instead(format!(
                            "podssh session: {name} started and runs, at {socket}, but stdout could not take its \
                             path: {}; podssh session stop {name} ends it",
                            podssh_ws::text::said(e)
                        ));
                    }
                    return 0;
                }
                // The child ended before it was ready: what it said, and its code.
                Ok(None) | Err(_) => {
                    pass_on(&mut said, err, Duration::from_secs(5)).await;
                    return match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
                        Ok(Ok(status)) => status.code().unwrap_or(podssh_ssh::EXIT_FAILURE),
                        _ => podssh_ssh::EXIT_FAILURE,
                    };
                }
            },
            line = said.next_line(), if said_open => match line {
                Ok(Some(line)) => {
                    let _ = writeln!(err, "{line}");
                }
                _ => said_open = false,
            },
            () = tokio::time::sleep_until(deadline) => {
                child.kill();
                let _ = writeln!(
                    err,
                    "podssh session: the session was not ready within {} s, and is stopped",
                    timeout.as_secs_f32()
                );
                return EX_TEMPFAIL;
            }
        }
    }
}

/// How long `start` waits for a session that may be there already.
const ASK_WAIT: Duration = Duration::from_secs(5);

/// Copy the child's lines to `err`, until its stderr ends or `limit`.
async fn pass_on(said: &mut Lines<BufReader<Output>>, err: &mut dyn Write, limit: Duration) {
    let copy = async {
        while let Ok(Some(line)) = said.next_line().await {
            let _ = writeln!(err, "{line}");
        }
    };
    let _ = tokio::time::timeout(limit, copy).await;
}

/// What the child writes on one of its streams.
type Output = Box<dyn AsyncRead + Unpin + Send>;

/// The session's podssh, from its start to its line of ready.
///
/// It stays in this process's session until it is ready (T-382): a password,
/// a passphrase or a host key is asked on this terminal, as `podssh ssh` asks
/// them, and Ctrl-C before ready reaches it too. It leaves the session at
/// ready ([`leave_terminal`]), so the terminal's hangup and its signals then
/// reach it no more. On Windows (T-383) it shares this console until then,
/// gets no window where there is none here, is in no job of the caller's, as a
/// job of Win32-OpenSSH's session that ends would end it, and holds no handle
/// but its own ([`crate::detach::outside`]).
struct Daemon {
    stdout: Option<Output>,
    stderr: Option<Output>,
    #[cfg(windows)]
    child: std::sync::Arc<crate::detach::outside::Away>,
    #[cfg(not(windows))]
    child: tokio::process::Child,
}

#[cfg(not(windows))]
impl Daemon {
    fn start(cmd: std::process::Command, _: &mut dyn Write) -> std::io::Result<Daemon> {
        use std::process::Stdio;
        let mut cmd = tokio::process::Command::from(cmd);
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let stdout = child.stdout.take().map(|out| Box::new(out) as Output);
        let stderr = child.stderr.take().map(|out| Box::new(out) as Output);
        Ok(Daemon { stdout, stderr, child })
    }

    async fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        self.child.wait().await
    }

    fn kill(&mut self) {
        let _ = self.child.start_kill();
    }
}

#[cfg(windows)]
impl Daemon {
    fn start(mut cmd: std::process::Command, err: &mut dyn Write) -> std::io::Result<Daemon> {
        use crate::detach::outside::{self, Stream};
        use std::os::windows::io::OwnedHandle;
        let ((stdout, out), (stderr, said)) = (std::io::pipe()?, std::io::pipe()?);
        let streams = [Stream::Null, Stream::Given(out.into()), Stream::Given(said.into())];
        let flags = podssh_ssh::terminal::child_console_flags();
        let child = outside::start(&mut cmd, streams, flags, &mut |line| {
            let _ = writeln!(err, "podssh session: note: {line}");
        })?;
        let read = |from: std::io::PipeReader| {
            Some(Box::new(tokio::fs::File::from_std(OwnedHandle::from(from).into())) as Output)
        };
        Ok(Daemon { stdout: read(stdout), stderr: read(stderr), child: child.into() })
    }

    async fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        let child = self.child.clone();
        tokio::task::spawn_blocking(move || child.wait()).await.map_err(std::io::Error::other)?
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

/// Just before its line of ready, a daemon that `start` runs leaves the
/// starter's session and terminal (T-382): `setsid`, and SIGHUP ignored, as
/// a session's leader that a terminal would still reach. Before the line,
/// so that no signal of the terminal reaches it once `start` has gone.
#[cfg(unix)]
pub(super) fn leave_terminal() {
    // SAFETY: setsid has no precondition (a group's leader, which this
    // child is not, would only see it fail); the action of one signal.
    unsafe {
        libc::setsid();
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
}

/// On Windows it frees the console that it shared (T-383): the console's
/// Ctrl-C and its close reach it no more.
#[cfg(windows)]
pub(super) fn leave_terminal() {
    // SAFETY: FreeConsole only detaches this process from its console.
    unsafe { windows_sys::Win32::System::Console::FreeConsole() };
}

#[cfg(not(any(unix, windows)))]
pub(super) fn leave_terminal() {}

/// After its line of ready, a daemon that `start` runs writes nothing more
/// on stdout and stderr: `start` has gone, and a program that reads them to
/// their end would wait for the daemon. Both go to the null device.
#[cfg(unix)]
pub(super) fn leave() {
    use std::os::fd::AsRawFd;
    let Ok(null) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/null") else { return };
    for fd in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
        // SAFETY: dup2 of an open file onto a standard descriptor of this
        // process; a failure leaves that descriptor as it was.
        unsafe { libc::dup2(null.as_raw_fd(), fd) };
    }
}

#[cfg(windows)]
pub(super) fn leave() {
    use std::os::windows::io::IntoRawHandle;
    use windows_sys::Win32::System::Console::{SetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
    for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        let Ok(null) = std::fs::OpenOptions::new().write(true).open("NUL") else { continue };
        // SAFETY: the handle of NUL, open for the process's life as its
        // standard handle; the standard library writes through the handle of
        // the moment. The pipe's handle stays open, and nothing writes to it.
        unsafe { SetStdHandle(which, null.into_raw_handle()) };
    }
}

#[cfg(not(any(unix, windows)))]
pub(super) fn leave() {}

/// The daemon reads no stdin: its input comes from `send`. Stdin goes to
/// the null device first, so that a `serve` started on a terminal does not
/// take that terminal for its session's: no raw mode, no escape, no ZMODEM.
#[cfg(unix)]
pub(super) fn no_stdin() {
    use std::os::fd::AsRawFd;
    let Ok(null) = std::fs::File::open("/dev/null") else { return };
    // SAFETY: dup2 of an open file onto this process's stdin; a failure
    // leaves stdin as it was.
    unsafe { libc::dup2(null.as_raw_fd(), libc::STDIN_FILENO) };
}

#[cfg(windows)]
pub(super) fn no_stdin() {
    use std::os::windows::io::IntoRawHandle;
    use windows_sys::Win32::System::Console::{SetStdHandle, STD_INPUT_HANDLE};
    let Ok(null) = std::fs::File::open("NUL") else { return };
    // SAFETY: the handle of NUL, open for the process's life as its stdin.
    unsafe { SetStdHandle(STD_INPUT_HANDLE, null.into_raw_handle()) };
}

#[cfg(not(any(unix, windows)))]
pub(super) fn no_stdin() {}
