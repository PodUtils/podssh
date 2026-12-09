//! A program of `podssh serve` on a pty (T-110): the pty granted to a
//! channel, its size from the request and each `window-change`, and the
//! child with the slave as its standard files and its controlling terminal.
//!
//! The master's output goes to the channel as data: on a pty, stdout and
//! stderr are one stream, as under sshd. The client's data goes to the
//! master. A read of the master that fails with EIO is the end of the
//! output (each slave is closed), not an error.

use std::ffi::OsString;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::Path;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::task::{ready, Context, Poll};

use russh::{ChannelId, Pty};
use tokio::io::unix::AsyncFd;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::sync::watch;

use super::channel::{Open, Program};
use super::child::{pump_told, spec, Running};
use super::frames::FIRST_VIEW;
use super::predict::Teller;
use super::privsep::Spec;
use super::pty::{self, Pair};
use super::share_told::Ticks;
use super::share_view::{open_hub, Tee, Telling};
#[cfg(target_os = "linux")]
use super::spawned::say;
use super::spawned::Spawned;
use super::start::Extras;
use crate::terminal::Size;

/// A pty granted to a channel, until its program starts; then its master
/// stays here for `window-change`.
pub(super) struct Granted {
    master: Arc<AsyncFd<OwnedFd>>,
    /// The slave, held until the child has its copies.
    slave: Option<OwnedFd>,
    name: String,
    /// Whether `name` is the slave's path, for `SSH_TTY`.
    path: bool,
    term: String,
    /// The size of the request, where a shared shell's seats start (T-837).
    size: Size,
}

impl Granted {
    /// Take the probe's `pair` for a request of `term`, `size` and `modes`.
    /// `Err` is why the pty cannot serve, and the request is refused.
    pub(super) fn new(pair: Pair, term: &str, size: Size, modes: &[(Pty, u32)]) -> Result<Granted, String> {
        let Pair { master, slave, name, path } = pair;
        // A mode that the kernel refuses is passed over, as sshd does.
        pty::set_modes(slave.as_raw_fd(), modes)
            .map_err(|e| format!("{name}: its modes: {}", podssh_ws::text::said(&e)))?;
        pty::set_size(master.as_raw_fd(), size)
            .map_err(|e| format!("{name}: its size: {}", podssh_ws::text::said(&e)))?;
        nonblocking(&master).map_err(|e| format!("{name}: {}", podssh_ws::text::said(&e)))?;
        // SAFETY: the AsyncFd owns the master, which stays open and the same
        // until the AsyncFd drops it.
        let master = unsafe { AsyncFd::register(master) }.map_err(|e| format!("{name}: {}", e.into_parts().1))?;
        Ok(Granted { master: Arc::new(master), slave: Some(slave), name, path, term: pty::term_of(term), size })
    }

    /// The size of the request, which a kept shell that the channel joins
    /// takes (T-159).
    pub(super) fn size(&self) -> Size {
        self.size
    }

    /// A new size (`window-change`); the kernel tells the child's
    /// foreground group with SIGWINCH.
    pub(super) fn resize(&self, size: Size) {
        let _ = pty::set_size(self.master.get_ref().as_raw_fd(), size);
    }
}

fn nonblocking(fd: &OwnedFd) -> io::Result<()> {
    // SAFETY: fcntl on a descriptor held open; only the flags change.
    unsafe {
        let flags = libc::fcntl(fd.as_raw_fd(), libc::F_GETFL);
        if flags == -1 || libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Start `program` on the pty of `open`, and the task that serves it to its
/// end. `TERM` is the request's and `SSH_TTY` names the slave, as sshd sets
/// them.
pub(super) async fn spawn(
    open: &mut Open,
    id: ChannelId,
    shell: &Path,
    program: Program<'_>,
    env: Vec<(OsString, OsString)>,
) -> Result<(), String> {
    let Some(granted) = open.pty.as_mut() else { return Err("no pty on this channel".into()) };
    let Some(slave) = granted.slave.take() else { return Err("a program ran on this pty already".into()) };
    let env = super::env::with_tty(env, &granted.term, granted.path.then_some(granted.name.as_str()));
    // A login shell that may be kept (T-159) knows its id, so that an
    // attach from inside it is refused; with --share it is not kept. With
    // frames (T-303) the shell's model is kept with it (`kept_frames.rs`).
    let kept = open.offer.is_none();
    let kept_id = open.keeper.as_ref().filter(|_| kept).and_then(|_| super::kept_ask::new_id());
    let env = match kept_id.as_deref() {
        Some(id) => super::kept_ask::with_id(env, id),
        None => env,
    };
    // A login shell whose client asked for agent forwarding has its own
    // socket (T-1166).
    let env = match open.extras.agent.as_ref() {
        Some(relay) => super::agent_relay::with_agent(env, relay.path()),
        None => env,
    };
    let mut spec = spec(shell, &program, env)?;
    // The shell's start files of the marks (T-120), for a login shell.
    if let Some(files) = open.extras.marks.as_ref() {
        files.mark(&mut spec);
    }
    let name = granted.name.clone();
    let spawned = on_tty(&spec, &slave, &name, &open.extras).await;
    // Each copy of the slave in this process closes now, or the master
    // never sees the end of the child's output.
    drop(slave);
    let mut child = spawned?;
    let running = Running::take(open, id, &mut child)?;
    // The socket serves from here, to the client of this channel; a kept
    // shell moves it to each client that attaches (`kept.rs`).
    if let Some(relay) = open.extras.agent.as_ref() {
        relay.set_operator(Some(open.handle.clone()));
        relay.start();
    }
    let Some(granted) = open.pty.as_ref() else { return Err("no pty on this channel".into()) };
    let (master, size) = (granted.master.clone(), granted.size);
    let (exited_tx, exited) = watch::channel(false);
    let to = running.writer();
    // The message of the day comes before the child's first byte (T-119):
    // the pty's own output is read after it. Its newlines are CR LF already.
    let motd = std::io::Cursor::new(open.extras.motd.take().unwrap_or_default());
    // With --share, the login shell's input goes through the lease and its
    // output to each seat too (T-837), with the reports of each seat that
    // asked, made by this pump after the output that it read (T-896); else
    // straight, as before.
    let mut framing = None;
    let output = match open.offer.take() {
        Some(shares) => {
            let fd = master.clone();
            let resize = move |size| {
                let _ = pty::set_size(fd.get_ref().as_raw_fd(), size);
            };
            let pty_of = master.clone();
            let flags = Box::new(move || super::predict::master_flags(&pty_of));
            let telling = Telling { flags, at_read: false, owner: &running.write };
            let owner = open_hub(open, &shares, Box::new(Master(master.clone())), Box::new(resize), size, telling);
            open.give_stdin(owner.writer());
            // With frames (T-303), the owner's screen goes as the frames of
            // the shell's model, which the tee feeds, and its channel gets
            // no byte of the output; the owner's view answers on the pty.
            let to: super::share_view::Screen = match open.frames.clone() {
                Some(frames) => {
                    let out = running.writer_of(crate::frames::EXT);
                    let reports = open.predict.then(|| running.writer_of(crate::predict::EXT));
                    let answers = Master(master.clone());
                    framing = Some(tokio::spawn(frames.run_epoch(FIRST_VIEW, out, answers, reports)));
                    Box::new(tokio::io::sink())
                }
                None => Box::new(to),
            };
            let tee = Tee::new(to, owner.hub.clone());
            let ticks = Teller::Shared(Ticks(owner.hub.clone()));
            tokio::spawn(pump_told(motd.chain(Master(master)), tee, exited, Some(ticks)))
        }
        None => {
            if let (Some(keeper), Some(id)) = (open.keeper.take(), kept_id) {
                let marks = open.extras.marks.take();
                super::kept_run::start(open, &keeper, id, running, (master, child), motd, marks);
                return Ok(());
            }
            if let Some(frames) = open.frames.clone() {
                // The screen as frames, where the client asked (T-303): the
                // pump feeds serve's model of the screen, and a second task
                // sends the frames. It is waited for after the pump, so the
                // last frame comes before the program's status. Local
                // echo's reports, where asked too, go in the frames' queue,
                // each after the frame of the output read before it.
                let reporter =
                    open.predict.then(|| super::predict::Reporter::to(Box::pin(frames.reports()), master.clone()));
                match reporter.as_ref() {
                    Some(r) => open.give_stdin(Box::new(r.applying(Master(master.clone())))),
                    None => open.give_stdin(Box::new(Master(master.clone()))),
                }
                let out = running.writer_of(crate::frames::EXT);
                let reports = open.predict.then(|| running.writer_of(crate::predict::EXT));
                framing = Some(tokio::spawn(frames.clone().run_told(out, Master(master.clone()), reports)));
                let teller = reporter.map(Teller::Own);
                tokio::spawn(pump_told(motd.chain(Master(master)), frames.sink(), exited, teller))
            } else {
                // Local echo's reports, where the client asked for them (T-160).
                let reporter = open.predict.then(|| super::predict::Reporter::new(&running.write, master.clone()));
                match reporter.as_ref() {
                    Some(r) => open.give_stdin(Box::new(r.applying(Master(master.clone())))),
                    None => open.give_stdin(Box::new(Master(master.clone()))),
                }
                tokio::spawn(pump_told(motd.chain(Master(master)), to, exited, reporter.map(Teller::Own)))
            }
        }
    };
    // The files of the marks and the agent's socket go when the session does.
    let (marks, agent, closed) = (open.extras.marks.take(), open.extras.agent.take(), open.closed.clone());
    tokio::spawn(async move {
        let pumps = [Some(output), framing].into_iter().flatten().collect();
        running.finish(child, pumps, exited_tx, closed).await;
        drop((marks, agent));
    });
    Ok(())
}

/// Start `spec` on the pty's `slave` (named `name`), in a session of its
/// own whose controlling terminal is the slave: by serve's helper where
/// there is one (T-1074), else here. Where systemd is there, the child
/// waits for its move into a scope of its own before its exec (T-122).
/// `Err` is the line for the client's stderr.
async fn on_tty(spec: &Spec, slave: &OwnedFd, name: &str, extras: &Extras) -> Result<Spawned, String> {
    #[cfg(target_os = "linux")]
    if let Some(helper) = extras.helper.as_ref() {
        let moving = moving(extras);
        let hold = moving.as_ref().map(super::scope::Moving::ends);
        let ends = super::privsep::Ends::Tty(std::os::fd::AsFd::as_fd(slave));
        let started = helper.spawn(spec, ends, hold).await;
        if let Some(Err(why)) = moving.map(super::scope::Moving::finish) {
            say(extras, &format!("the session stays in serve's own cgroup: {why}"));
        }
        if let Some(spawned) = super::spawned::by_helper(started, helper, &spec.program, extras) {
            return spawned;
        }
    }
    let _ = extras;
    let mut cmd = spec.command();
    let copy = |what: &str| slave.try_clone().map_err(|e| format!("{name}: {what}: {}", podssh_ws::text::said(&e)));
    cmd.stdin(Stdio::from(copy("stdin")?)).stdout(Stdio::from(copy("stdout")?)).stderr(Stdio::from(copy("stderr")?));
    // A session of its own whose controlling terminal is the slave: Ctrl-C
    // on the pty reaches the child's foreground group, and a hangup its
    // session. std puts the standard files in place before this runs.
    // SAFETY: signal, sigprocmask, setsid and ioctl are async-signal-safe
    // and touch no memory of the parent.
    unsafe {
        cmd.pre_exec(|| {
            super::child::default_signals();
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            if libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    #[cfg(target_os = "linux")]
    let moving = moving(extras);
    #[cfg(target_os = "linux")]
    if let Some(moving) = moving.as_ref() {
        moving.arm(&mut cmd);
    }
    let spawned = cmd.spawn();
    #[cfg(target_os = "linux")]
    if let Some(Err(why)) = moving.map(super::scope::Moving::finish) {
        say(extras, &format!("the session stays in serve's own cgroup: {why}"));
    }
    // Each copy of the slave in the command closes with it.
    drop(cmd);
    let child = spawned.map_err(|e| format!("{}: {}", spec.program.display(), super::shell::not_started(&e)))?;
    Ok(Spawned::Local(child))
}

/// The hold of the child for its move into a scope (T-122), where the
/// probe found systemd. A hold that cannot be made starts the child where
/// serve is, with one line.
#[cfg(target_os = "linux")]
fn moving(extras: &Extras) -> Option<super::scope::Moving> {
    let tool = extras.scope.clone()?;
    match super::scope::Hold::new(tool).and_then(super::scope::Hold::start) {
        Ok(moving) => Some(moving),
        Err(why) => {
            say(extras, &format!("the session stays in serve's own cgroup: {why}"));
            None
        }
    }
}

/// The master, read and written without blocking.
pub(super) struct Master(pub(super) Arc<AsyncFd<OwnedFd>>);

impl AsyncRead for Master {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        loop {
            let mut guard = ready!(self.0.poll_read_ready(cx))?;
            let unfilled = buf.initialize_unfilled();
            let read = guard.try_io(|fd| {
                // SAFETY: the buffer is valid for its length, and the
                // descriptor is held open by the AsyncFd.
                let n = unsafe { libc::read(fd.get_ref().as_raw_fd(), unfilled.as_mut_ptr().cast(), unfilled.len()) };
                if n < 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(n as usize)
                }
            });
            match read {
                Ok(Ok(n)) => {
                    buf.advance(n);
                    return Poll::Ready(Ok(()));
                }
                // Each slave is closed: the end of the output.
                Ok(Err(e)) if e.raw_os_error() == Some(libc::EIO) => return Poll::Ready(Ok(())),
                Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => continue,
                Ok(Err(e)) => return Poll::Ready(Err(e)),
                Err(_would_block) => continue,
            }
        }
    }
}

impl AsyncWrite for Master {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        loop {
            let mut guard = ready!(self.0.poll_write_ready(cx))?;
            let written = guard.try_io(|fd| {
                // SAFETY: the bytes are valid for their length, and the
                // descriptor is held open by the AsyncFd.
                let n = unsafe { libc::write(fd.get_ref().as_raw_fd(), data.as_ptr().cast(), data.len()) };
                if n < 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(n as usize)
                }
            });
            match written {
                Ok(Ok(n)) => return Poll::Ready(Ok(n)),
                Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => continue,
                Ok(Err(e)) => return Poll::Ready(Err(e)),
                Err(_would_block) => continue,
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    /// A pty has no half-close: the client's EOF ends its writing alone,
    /// and the output goes on, as under sshd.
    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
