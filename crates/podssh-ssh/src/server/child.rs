//! The program of a session channel of `podssh serve` (T-108): a command as
//! `SHELL -c COMMAND`, or the shell as a login shell, on three pipes (or on
//! a pty, T-110: `pty_child.rs`), in a session of its own, run as the user that runs serve; its output to the
//! channel, then its end: `exit-status` or `exit-signal`, EOF, close. Where
//! serve has its helper, the helper starts it, with no `NoNewPrivs` (T-1074).
//!
//! Starting the user's shell is what the client asked for (rule 3 of
//! `AGENTS.md`): no preload, no shim, no helper.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use russh::server::{Handle, Msg};
use russh::{ChannelId, ChannelWriteHalf};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::watch;
use tokio::time::Instant;

use super::channel::{Open, Program};
use super::privsep::Spec;
use super::spawned::Spawned;

/// After the child ends, how long its pipes may stay silent before they
/// are left: a job that it put in the background can hold them open.
pub const QUIET: Duration = Duration::from_secs(2);

/// After the child ends, the longest its pipes are read at all. What a
/// child left in a pipe is at most the pipe's buffer, so this bounds a
/// background job that writes on, not the output of the child.
pub const AFTER_EXIT: Duration = Duration::from_secs(30);

/// The size of each read of the child's output.
const CHUNK: usize = 32 * 1024;

/// The arguments of `shell` for `program`: argv\[0\] is the shell's name, with
/// a dash for a login shell, as sshd and login(1) give it.
fn argv(shell: &Path, program: &Program<'_>) -> Result<(OsString, Vec<OsString>), String> {
    let name = shell.file_name().map_or_else(|| shell.as_os_str().to_os_string(), |n| n.to_os_string());
    match program {
        Program::Command(command) => {
            if command.contains(&0) {
                return Err("the command holds a NUL byte, which no program takes".into());
            }
            Ok((name, vec!["-c".into(), std::ffi::OsStr::from_bytes(command).to_os_string()]))
        }
        Program::Login => {
            let mut login = OsString::from("-");
            login.push(name);
            Ok((login, Vec::new()))
        }
    }
}

/// The start of `program` with `shell` in `env`, in its working
/// directory, as either path takes it: `Spec::command` here, with its
/// standard files and its session the caller's.
pub(super) fn spec(shell: &Path, program: &Program<'_>, env: Vec<(OsString, OsString)>) -> Result<Spec, String> {
    let (arg0, args) = argv(shell, program)?;
    let cwd = super::env::workdir(&env);
    Ok(Spec { program: shell.to_path_buf(), arg0, args, env, cwd })
}

/// Start `spec` on three pipes in a session of its own: by serve's helper
/// where there is one (T-1074), else here. `Err` is the line for the
/// client's stderr.
pub(super) async fn piped(spec: &Spec, extras: &super::start::Extras) -> Result<Spawned, String> {
    #[cfg(target_os = "linux")]
    if let Some(helper) = extras.helper.as_ref() {
        let started = helper.spawn(spec, super::privsep::Ends::Pipes, None).await;
        if let Some(spawned) = super::spawned::by_helper(started, helper, &spec.program, extras) {
            return spawned;
        }
    }
    let _ = extras;
    let mut cmd = spec.command();
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    own_session(&mut cmd);
    let child = cmd.spawn().map_err(|e| format!("{}: {}", spec.program.display(), super::shell::not_started(&e)))?;
    Ok(Spawned::Local(child))
}

/// Start `program` with `shell` in `env` for the channel `open`, and the
/// task that serves it to its end: on the pty granted to the channel when
/// there is one (T-110), else on three pipes. `Err` is the line for the
/// client's stderr; the request then fails.
pub(super) async fn spawn(
    open: &mut Open,
    id: ChannelId,
    shell: &Path,
    program: Program<'_>,
    env: Vec<(OsString, OsString)>,
) -> Result<(), String> {
    if open.pty.is_some() {
        return super::pty_child::spawn(open, id, shell, program, env).await;
    }
    if let Some(grant) = open.line.as_ref() {
        #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
        if grant.notify {
            return super::notify::spawn(open, id, shell, program, env);
        }
        let _ = grant;
        return super::line::spawn(open, id, shell, program, env).await;
    }
    let mut child = piped(&spec(shell, &program, env)?, &open.extras).await?;
    let running = Running::take(open, id, &mut child)?;
    if let Some(stdin) = child.take_stdin() {
        open.give_stdin(stdin);
    }
    tokio::spawn(running.run(child, open.closed.clone()));
    Ok(())
}

/// The child leads a session and a process group of its own: a signal
/// request reaches each process that it starts, and none of them shares
/// serve's.
pub(super) fn own_session(cmd: &mut Command) {
    // SAFETY: signal, sigprocmask and setsid are async-signal-safe and touch
    // no memory of the parent; setsid fails only for a group's leader, which
    // a new child is not.
    unsafe {
        cmd.pre_exec(|| {
            default_signals();
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// Each signal's action back to its default, and an empty mask: a program
/// starts as from a login, as sshd starts it, whatever serve's own start
/// ignored (`nohup`, a `&` of a shell with no job control leaves SIGINT
/// and SIGQUIT ignored, and Ctrl-C would reach no shell of a client).
/// std empties the mask but keeps an ignored action. Safe between a fork
/// and an exec: `signal` and `sigprocmask` alone.
pub(super) fn default_signals() {
    // Linux numbers its signals 1 to 64, other systems fewer; SIGKILL,
    // SIGSTOP, the C library's own and a number past the last refuse,
    // which changes nothing.
    for signal in 1..=64 {
        // SAFETY: signal with SIG_DFL is async-signal-safe.
        unsafe { libc::signal(signal, libc::SIG_DFL) };
    }
    // SAFETY: an empty set of this frame; sigprocmask is async-signal-safe.
    unsafe {
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
    }
}

/// The program's side of the channel, once it runs.
pub(super) struct Running {
    pub(super) write: ChannelWriteHalf<Msg>,
    handle: Handle,
    id: ChannelId,
    group: Arc<AtomicI32>,
    /// The channel's counts, for the audit log (T-116).
    tally: Arc<super::audit::Tally>,
}

impl Running {
    /// Take the channel's writing half for `child`, and note its process
    /// group for the signal requests.
    pub(super) fn take(open: &mut Open, id: ChannelId, child: &mut Spawned) -> Result<Running, String> {
        let Some(write) = open.write.take() else {
            // A channel runs one program; the handler asks before it starts one.
            let _ = child.start_kill();
            return Err("a program runs on this channel already".into());
        };
        if let Some(pid) = child.id() {
            open.group.store(pid as i32, Ordering::SeqCst);
        }
        Ok(Running { write, handle: open.handle.clone(), id, group: open.group.clone(), tally: open.tally.clone() })
    }

    /// A writer of data to the client, each byte counted (T-116).
    pub(super) fn writer(&self) -> super::audit::Counted<impl AsyncWrite + Send + Unpin + 'static> {
        self.tally.count(self.write.make_writer())
    }

    /// A writer of extended data 1 (stderr), each byte counted.
    fn writer_ext(&self) -> super::audit::Counted<impl AsyncWrite + Send + Unpin + 'static> {
        self.tally.count(self.write.make_writer_ext(Some(1)))
    }

    /// A writer of extended data of the code `ext`, each byte counted: the
    /// frames of the pty's screen (T-303), which are its output.
    pub(super) fn writer_of(&self, ext: u32) -> super::audit::Counted<impl AsyncWrite + Send + Unpin + 'static> {
        self.tally.count(self.write.make_writer_ext(Some(ext)))
    }

    /// A program's side of a channel that joined it later: a kept shell's
    /// (T-159), whose end goes to the channel that has it then, and to that
    /// channel's counts (T-116).
    pub(super) fn of(
        write: ChannelWriteHalf<Msg>,
        handle: Handle,
        id: ChannelId,
        group: Arc<AtomicI32>,
        tally: Arc<super::audit::Tally>,
    ) -> Running {
        Running { write, handle, id, group, tally }
    }

    /// Its parts, for a shell that may be kept (T-159), which no channel owns.
    #[allow(clippy::type_complexity)]
    pub(super) fn into_parts(
        self,
    ) -> (ChannelWriteHalf<Msg>, Handle, ChannelId, Arc<AtomicI32>, Arc<super::audit::Tally>) {
        (self.write, self.handle, self.id, self.group, self.tally)
    }

    /// Pump stdout as data and stderr as extended data 1, then
    /// [`Running::finish`].
    async fn run(self, mut child: Spawned, closed: watch::Receiver<bool>) {
        let (exited_tx, exited) = watch::channel(false);
        let out = child.take_stdout().map(|p| tokio::spawn(pump(p, self.writer(), exited.clone())));
        let err = child.take_stderr().map(|p| tokio::spawn(pump(p, self.writer_ext(), exited)));
        let pumps: Vec<_> = [out, err].into_iter().flatten().collect();
        self.finish(child, pumps, exited_tx, closed).await;
    }

    /// While the child runs, its `pumps` copy its output; after it ends
    /// (told on `exited`), they read to the end within [`QUIET`] and
    /// [`AFTER_EXIT`]; then its status, EOF and close, in that order. A
    /// client that closes the channel first, or a connection that ends, ends
    /// the pumps and hangs up the child's group (T-117, T-118): the child
    /// meets closed pipes or a hung-up pty, and a SIGHUP, so that nothing of
    /// a session that is gone runs on in the cage unless it asked to
    /// (`nohup`). Its slot holds the group until it ends, for a stop.
    pub(super) async fn finish(
        self,
        mut child: Spawned,
        mut pumps: Vec<tokio::task::JoinHandle<()>>,
        exited: watch::Sender<bool>,
        mut closed: watch::Receiver<bool>,
    ) {
        let aborts: Vec<_> = pumps.iter().map(|p| p.abort_handle()).collect();
        let abort = || aborts.iter().for_each(|a| a.abort());
        let status = tokio::select! {
            status = child.wait() => status,
            () = turned(&mut closed) => {
                abort();
                let group = self.group.load(Ordering::SeqCst);
                super::stop::HANGUP.iter().for_each(|signal| super::stop::to_group(group, *signal));
                // Waited for, so that its slot is free when it ends.
                let _ = child.wait().await;
                self.group.store(0, Ordering::SeqCst);
                return;
            }
        };
        self.group.store(0, Ordering::SeqCst);
        let _ = exited.send(true);
        tokio::select! {
            () = drained_all(&mut pumps) => {}
            () = turned(&mut closed) => {
                abort();
                return;
            }
        }
        self.end(status).await;
    }

    /// The end of the channel: one of `exit-status` and `exit-signal`
    /// always comes before the close, so that a client never has to guess
    /// (T-026 reads it); then EOF and close.
    pub(super) async fn end(self, status: std::io::Result<ExitStatus>) {
        match status.as_ref().ok().and_then(ExitStatus::signal) {
            Some(number) => {
                let core = status.as_ref().is_ok_and(ExitStatus::core_dumped);
                let signal = crate::signals::from_number(number);
                self.tally.exited(super::audit::Exit::Signal(crate::signals::name(&signal)));
                let _ = self.handle.exit_signal_request(self.id, signal, core, String::new(), String::new()).await;
            }
            None => {
                // A wait that failed has no status; 255 is OpenSSH's own.
                let code = status.ok().and_then(|s| s.code()).unwrap_or(255);
                self.tally.exited(super::audit::Exit::Status(code as u32));
                let _ = self.write.exit_status(code as u32).await;
            }
        }
        let _ = self.write.eof().await;
        let _ = self.write.close().await;
    }
}

/// Wait until `flag` is true. A sender gone is an end too. The value is
/// copied out at once, as a borrow of a watch held across a wait would make
/// the task's future unsendable.
pub(super) async fn turned(flag: &mut watch::Receiver<bool>) {
    loop {
        let on = *flag.borrow_and_update();
        if on || flag.changed().await.is_err() {
            return;
        }
    }
}

/// Wait for each pump in turn.
async fn drained_all(pumps: &mut [tokio::task::JoinHandle<()>]) {
    for pump in pumps.iter_mut() {
        let _ = pump.await;
    }
}

/// Copy `pipe` to `to` until its end; after `exited` turns true, until a
/// silence of [`QUIET`] or [`AFTER_EXIT`] in all. A write that fails (the
/// channel is gone) ends it, and the dropped pipe tells the child.
pub(super) async fn pump(pipe: impl AsyncRead + Unpin, to: impl AsyncWrite + Unpin, exited: watch::Receiver<bool>) {
    pump_told(pipe, to, exited, None).await;
}

/// [`pump`], with local echo's reports after each write of output and when
/// one falls due (T-160): each report follows the output read before it.
pub(super) async fn pump_told(
    mut pipe: impl AsyncRead + Unpin,
    mut to: impl AsyncWrite + Unpin,
    mut exited: watch::Receiver<bool>,
    mut reporter: Option<super::predict::Teller>,
) {
    let mut buf = vec![0u8; CHUNK];
    let mut cut: Option<Instant> = None;
    loop {
        let read = match cut {
            Some(end) => {
                let until = (Instant::now() + QUIET).min(end);
                match tokio::time::timeout_at(until, pipe.read(&mut buf)).await {
                    Ok(read) => read,
                    Err(_) => return,
                }
            }
            None => {
                // When local echo's next report falls due: a write that
                // makes no output wakes it too.
                let due = reporter.as_ref().map(super::predict::Teller::falls_due);
                let reporting = due.is_some();
                tokio::select! {
                    // In this order: the child's end arms the cut at once,
                    // and a report never goes ahead of output that waits.
                    biased;
                    () = turned(&mut exited) => {
                        cut = Some(Instant::now() + AFTER_EXIT);
                        continue;
                    }
                    read = pipe.read(&mut buf) => read,
                    () = due_at(due), if reporting => {
                        told(&mut reporter).await;
                        continue;
                    }
                }
            }
        };
        match read {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if to.write_all(&buf[..n]).await.is_err() {
                    return;
                }
                told(&mut reporter).await;
            }
        }
    }
}

/// A report of local echo where one is due; a channel that is gone ends
/// the reports, not the output.
async fn told(reporter: &mut Option<super::predict::Teller>) {
    let gone = match reporter.as_mut() {
        Some(r) => r.tell().await.is_err(),
        None => false,
    };
    if gone {
        *reporter = None;
    }
}

/// Until `due` ends, or for ever with none.
pub(super) async fn due_at(due: Option<impl std::future::Future<Output = ()>>) {
    match due {
        Some(due) => due.await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_shell_has_a_dash_and_a_command_runs_with_dash_c() {
        let (arg0, args) = argv(Path::new("/bin/sh"), &Program::Login).unwrap();
        assert_eq!((arg0.as_os_str(), args.len()), (std::ffi::OsStr::new("-sh"), 0));
        let (arg0, args) = argv(Path::new("/bin/bash"), &Program::Command(b"echo hi")).unwrap();
        assert_eq!(arg0, OsString::from("bash"));
        assert_eq!(args, vec![OsString::from("-c"), OsString::from("echo hi")]);
        assert!(argv(Path::new("/bin/sh"), &Program::Command(b"a\0b")).is_err());
    }
}
