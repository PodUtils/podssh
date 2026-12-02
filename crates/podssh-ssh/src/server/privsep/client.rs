//! serve's side of its helper (T-1074): a request with its descriptors,
//! the helper's first reply within [`FIRST_WAIT`], then the child as a
//! process that serve waits for by its socket: its pidfd for a kill, its
//! pipes, and its end. Nothing here blocks serve's runtime: the request is
//! sent with no wait, and each reply is read by the runtime.

use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, Interest};
use tokio::time::Instant;

use super::codec::{Reply, Session, REPLY};
use super::{sys, Helper, Spec};

/// How long the helper may take to start one program: its exec, and the
/// move of a pty's child into a scope (T-122), which takes 3 s at most.
/// Past it the helper counts as stuck: it is stopped, and marked down.
pub const FIRST_WAIT: Duration = Duration::from_secs(10);

/// How often a request that found the helper's socket full tries again.
const RETRY: Duration = Duration::from_millis(20);

/// A writer of a child's stdin, and a reader of its stdout or stderr.
pub type Writer = Box<dyn AsyncWrite + Send + Unpin>;
pub type Reader = Box<dyn AsyncRead + Send + Unpin>;

/// What serve and its thread that watches the helper share.
#[derive(Debug, Default)]
pub(super) struct State {
    /// The helper ended, or was stopped: each later start says so at once.
    pub(super) down: AtomicBool,
    /// serve stopped it, or ends: the watcher says nothing of its end.
    pub(super) quiet: AtomicBool,
}

/// The helper's socket, shared by each session of the process.
pub(super) struct Control {
    sock: OwnedFd,
    pid: libc::pid_t,
    /// The helper's pidfd, where the kernel has one, for its stop.
    pidfd: Option<OwnedFd>,
    required: bool,
    state: Arc<State>,
}

impl Control {
    pub(super) fn new(
        sock: OwnedFd,
        pid: libc::pid_t,
        pidfd: Option<OwnedFd>,
        required: bool,
        state: Arc<State>,
    ) -> Control {
        Control { sock, pid, pidfd, required, state }
    }

    /// Mark the helper down and stop it: it did not answer, or is gone.
    /// The watcher reaps it and says nothing more; the caller's line says why.
    fn give_up(&self) {
        self.state.quiet.store(true, Ordering::SeqCst);
        if self.state.down.swap(true, Ordering::SeqCst) {
            return;
        }
        match &self.pidfd {
            Some(pidfd) => {
                let _ = sys::pidfd_signal(pidfd, libc::SIGKILL);
            }
            // SAFETY: kill of this process's own child, which the watcher
            // had not reaped: it marks it down first.
            None => unsafe {
                libc::kill(self.pid, libc::SIGKILL);
            },
        }
    }
}

impl Drop for Control {
    /// serve is done with it: its end is no news. The socket closes after
    /// this, and the helper ends at its end.
    fn drop(&mut self) {
        self.state.quiet.store(true, Ordering::SeqCst);
    }
}

/// The standard files of a program: three new pipes, or a pty's slave.
#[derive(Debug, Clone, Copy)]
pub enum Ends<'a> {
    Pipes,
    Tty(BorrowedFd<'a>),
}

/// Why a start by the helper failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The helper is gone, or was stopped as stuck: a start may run in
    /// serve instead, said.
    Down(String),
    /// This start failed, as a start in serve would: its words.
    Start(String),
}

fn said(e: &io::Error) -> String {
    podssh_ws::text::said(e)
}

impl Helper {
    /// The helper's pid, for serve's line.
    pub fn pid(&self) -> u32 {
        self.control.pid as u32
    }

    /// Whether `--privsep require` asked for it: a helper that is gone then
    /// fails each start.
    pub fn required(&self) -> bool {
        self.control.required
    }

    /// Whether a kill of a session reaches its process by a pidfd; else by
    /// its pid, which the helper may have freed (a kernel before 5.3).
    pub fn has_pidfd(&self) -> bool {
        self.control.pidfd.is_some()
    }

    /// Start `spec` by the helper on `ends`, held for a scope by `hold`
    /// (the child's two ends of `scope::Moving`), and wait for its first
    /// reply, within [`FIRST_WAIT`]. Within a runtime: the child's socket
    /// and pipes are its. A helper that is gone, or stuck, is marked down.
    pub async fn spawn(&self, spec: &Spec, ends: Ends<'_>, hold: Option<(RawFd, RawFd)>) -> Result<Child, Failure> {
        if self.control.state.down.load(Ordering::SeqCst) {
            return Err(Failure::Down("serve's helper ended earlier in this run".into()));
        }
        let started = self.ask(spec, ends, hold).await;
        if let Err(Failure::Down(_)) = &started {
            self.control.give_up();
        }
        started
    }

    async fn ask(&self, spec: &Spec, ends: Ends<'_>, hold: Option<(RawFd, RawFd)>) -> Result<Child, Failure> {
        let deadline = Instant::now() + FIRST_WAIT;
        let session = match ends {
            Ends::Pipes => Session::Own,
            Ends::Tty(_) => Session::Tty,
        };
        let bytes = spec
            .request(session, hold.is_some())
            .encode()
            .map_err(|refused| Failure::Start(format!("serve's helper takes no such start: {refused}")))?;
        let failed = |what: &str, e: io::Error| Failure::Start(format!("{what}: {}", said(&e)));
        let (mine, theirs) = sys::socketpair(libc::SOCK_STREAM).map_err(|e| failed("no socket for the helper", e))?;
        let mut kept = None;
        let mut theirs_too: Vec<OwnedFd> = Vec::new();
        let stdio = match ends {
            Ends::Tty(slave) => [slave.as_raw_fd(); 3],
            Ends::Pipes => {
                let (in_r, in_w) = sys::pipe().map_err(|e| failed("no pipe", e))?;
                let (out_r, out_w) = sys::pipe().map_err(|e| failed("no pipe", e))?;
                let (err_r, err_w) = sys::pipe().map_err(|e| failed("no pipe", e))?;
                let raw = [in_r.as_raw_fd(), out_w.as_raw_fd(), err_w.as_raw_fd()];
                theirs_too.extend([in_r, out_w, err_w]);
                kept = Some((in_w, out_r, err_r));
                raw
            }
        };
        let mut fds = vec![theirs.as_raw_fd()];
        fds.extend(stdio);
        fds.extend(hold.map(|(tell, wait)| [tell, wait]).into_iter().flatten());
        send(&self.control.sock, &bytes, &fds, deadline).await?;
        // The helper holds its own copies now: a pipe's end held here too
        // would never let the child's reader see its end.
        drop((theirs, theirs_too));
        sys::set_nonblocking(&mine).map_err(|e| failed("the helper's socket", e))?;
        let reply = tokio::net::UnixStream::from_std(std::os::unix::net::UnixStream::from(mine))
            .map_err(|e| failed("the helper's socket", e))?;
        let (first, pidfd) = match tokio::time::timeout_at(deadline, first_reply(&reply)).await {
            Ok(answered) => answered?,
            Err(_) => {
                let secs = FIRST_WAIT.as_secs();
                return Err(Failure::Down(format!("serve's helper did not answer within {secs} s, and was stopped")));
            }
        };
        match first {
            Reply::Started(pid) => child_of(pid, pidfd, reply, kept).map_err(|e| {
                // A child whose end nobody could read is not left running.
                // SAFETY: kill with a pid that the helper just started,
                // where it came with no pidfd.
                match &e.1 {
                    Some(pidfd) => {
                        let _ = sys::pidfd_signal(pidfd, libc::SIGKILL);
                    }
                    None => unsafe {
                        libc::kill(pid as libc::pid_t, libc::SIGKILL);
                    },
                }
                failed("the child's ends", e.0)
            }),
            Reply::Failed(errno) => {
                Err(Failure::Start(crate::server::shell::not_started(&io::Error::from_raw_os_error(errno))))
            }
            Reply::Refused => Err(Failure::Start("serve's helper refused the start".into())),
            Reply::Exited(_) => Err(Failure::Start("serve's helper told an end before a start".into())),
        }
    }
}

/// Send the request with no wait: a socket with no room tries again until
/// `deadline`, past which the helper counts as stuck.
async fn send(sock: &OwnedFd, bytes: &[u8], fds: &[RawFd], deadline: Instant) -> Result<(), Failure> {
    loop {
        let e = match sys::send_with_fds(sock.as_raw_fd(), bytes, fds, true) {
            Ok(()) => return Ok(()),
            Err(e) => e,
        };
        if e.kind() == io::ErrorKind::WouldBlock {
            if Instant::now() >= deadline {
                let secs = FIRST_WAIT.as_secs();
                return Err(Failure::Down(format!("serve's helper took no request within {secs} s, and was stopped")));
            }
            tokio::time::sleep(RETRY).await;
            continue;
        }
        let words = format!("serve's helper: {}", said(&e));
        let gone = matches!(e.raw_os_error(), Some(libc::EPIPE | libc::ECONNRESET | libc::ENOTCONN));
        return Err(if gone { Failure::Down(words) } else { Failure::Start(words) });
    }
}

/// The helper's first reply on `reply`, with the child's pidfd where one
/// came beside it. Its end first is a helper that is gone.
async fn first_reply(reply: &tokio::net::UnixStream) -> Result<(Reply, Option<OwnedFd>), Failure> {
    let gone = |e: io::Error| Failure::Down(format!("serve's helper: {}", said(&e)));
    let mut got = [0u8; REPLY];
    let mut have = 0;
    let mut pidfd = None;
    while have < REPLY {
        reply.readable().await.map_err(gone)?;
        let read = reply.try_io(Interest::READABLE, || sys::recv_with_fds(reply.as_raw_fd(), &mut got[have..]));
        match read {
            Ok(r) if r.len == 0 => return Err(Failure::Down("serve's helper ended before it answered".into())),
            Ok(r) => {
                have += r.len;
                if pidfd.is_none() {
                    pidfd = r.fds.into_iter().next();
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(gone(e)),
        }
    }
    let wrong = |refused: super::codec::Refused| Failure::Start(format!("serve's helper answered wrong: {refused}"));
    let reply = Reply::decode(got).map_err(wrong)?;
    Ok((reply, pidfd))
}

/// The child `pid` that the helper started, with its pidfd, its socket
/// and, on pipes, serve's ends of them. `Err` gives the pidfd back, for
/// the kill.
fn child_of(
    pid: u32,
    pidfd: Option<OwnedFd>,
    reply: tokio::net::UnixStream,
    kept: Option<(OwnedFd, OwnedFd, OwnedFd)>,
) -> Result<Child, (io::Error, Option<OwnedFd>)> {
    let ends = || -> io::Result<(Option<Writer>, Option<Reader>, Option<Reader>)> {
        Ok(match kept {
            Some((in_w, out_r, err_r)) => {
                let writer: Writer = Box::new(tokio::net::unix::pipe::Sender::from_file(std::fs::File::from(in_w))?);
                let out: Reader = Box::new(tokio::net::unix::pipe::Receiver::from_file(std::fs::File::from(out_r))?);
                let err: Reader = Box::new(tokio::net::unix::pipe::Receiver::from_file(std::fs::File::from(err_r))?);
                (Some(writer), Some(out), Some(err))
            }
            None => (None, None, None),
        })
    };
    match ends() {
        Ok((stdin, stdout, stderr)) => {
            Ok(Child { pid, pidfd, reply, got: [0; REPLY], have: 0, status: None, stdin, stdout, stderr })
        }
        Err(e) => Err((e, pidfd)),
    }
}

/// A program that the helper started: not serve's child, so its end comes
/// on its socket, and a kill goes to its pidfd while it runs.
pub struct Child {
    pid: u32,
    /// The process itself, which its pid may stop naming once the helper
    /// reaps it; None on a kernel before 5.3.
    pidfd: Option<OwnedFd>,
    reply: tokio::net::UnixStream,
    /// The bytes of the reply of its end read so far, kept across a wait
    /// that a `select!` dropped.
    got: [u8; REPLY],
    have: usize,
    status: Option<ExitStatus>,
    pub stdin: Option<Writer>,
    pub stdout: Option<Reader>,
    pub stderr: Option<Reader>,
}

impl Child {
    /// Its pid while it runs, as tokio's `Child::id`.
    pub fn id(&self) -> Option<u32> {
        self.status.is_none().then_some(self.pid)
    }

    /// SIGKILL to it, unless its end was told: by its pidfd, so never to a
    /// process that took its pid; by its pid where there is no pidfd.
    pub fn start_kill(&mut self) -> io::Result<()> {
        if self.status.is_some() {
            return Ok(());
        }
        if let Some(pidfd) = &self.pidfd {
            return sys::pidfd_signal(pidfd, libc::SIGKILL);
        }
        // SAFETY: kill with a pid and a signal number.
        match unsafe { libc::kill(self.pid as libc::pid_t, libc::SIGKILL) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Its status, once the helper tells its end. Safe to cancel: each
    /// byte read is kept, and the next wait goes on from it.
    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        if let Some(status) = self.status {
            return Ok(status);
        }
        loop {
            if self.have == REPLY {
                return match Reply::decode(self.got) {
                    Ok(Reply::Exited(raw)) => {
                        let status = ExitStatus::from_raw(raw);
                        self.status = Some(status);
                        Ok(status)
                    }
                    _ => Err(io::Error::new(io::ErrorKind::InvalidData, "serve's helper told the end wrong")),
                };
            }
            let n = self.reply.read(&mut self.got[self.have..]).await?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "serve's helper ended before the child"));
            }
            self.have += n;
        }
    }
}
