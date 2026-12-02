//! The process of serve's helper (T-1074), from its fork to its end: it
//! keeps nothing of serve but its end of the socketpair, says that it is
//! ready, then starts each program that a request asks for and tells its
//! pid and, later, its end. One thread, no runtime: a poll of its socket
//! and of a pidfd of each child, with a tick where the kernel has no pidfd.
//!
//! It ends when serve does: its parent's death kills it
//! (`PR_SET_PDEATHSIG`), the end of its socket ends it, and a request that
//! comes after serve is gone (its parent is another) is not run. It leads
//! a session of its own and ignores a hangup, a Ctrl-C and a stop, so that
//! a signal of serve's group or terminal (a reload of serve by `pkill
//! -HUP`) ends serve first, never the helper under a serve that goes on;
//! each program that it starts gets each signal's default action back.

use std::ffi::OsStr;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, Stdio};

use super::codec::{self, Reply, Request, Session, MAX_REQUEST};
use super::sys;

/// The most programs that one helper runs at once; one more is refused
/// with `EAGAIN`, as a fork would be.
pub const MAX_CHILDREN: usize = 1024;

/// How often a child with no pidfd is looked at, in ms.
const TICK_MS: libc::c_int = 200;

/// A program that runs, and where its end goes.
struct Kid {
    child: Child,
    /// The request's socket; None once serve stopped reading it.
    reply: Option<OwnedFd>,
    /// Readable when the child ends (Linux 5.3); else the tick looks.
    pidfd: Option<OwnedFd>,
}

/// The helper, in the child of the fork: it never returns, and ends by
/// `_exit`, so nothing of serve's (its buffers, its handlers) runs twice.
/// A panic ends it by `_exit(70)` in the hook, before the release's abort,
/// so that no core of serve's memory is written.
pub(super) fn run(sock: OwnedFd, parent: libc::pid_t) -> ! {
    std::panic::set_hook(Box::new(|_| {
        // SAFETY: _exit ends this process at once.
        unsafe { libc::_exit(70) }
    }));
    let code = serve(sock, parent);
    // SAFETY: _exit ends this process at once, as a child of fork must.
    unsafe { libc::_exit(code) }
}

/// The start, then the loop; the exit code.
fn serve(sock: OwnedFd, parent: libc::pid_t) -> libc::c_int {
    let sock = match prepare(sock, parent) {
        Ok(sock) => sock,
        Err((sock, why)) => {
            let mut said = b"F".to_vec();
            said.extend_from_slice(why.as_bytes());
            sys::send_now(sock.as_raw_fd(), &said);
            return 1;
        }
    };
    if !sys::send_now(sock.as_raw_fd(), b"R") {
        return 1;
    }
    let mut kids: Vec<Kid> = Vec::new();
    let mut buf = vec![0u8; MAX_REQUEST + 1];
    loop {
        let mut polled = vec![libc::pollfd { fd: sock.as_raw_fd(), events: libc::POLLIN, revents: 0 }];
        polled.extend(
            kids.iter()
                .filter_map(|kid| kid.pidfd.as_ref())
                .map(|fd| libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLIN, revents: 0 }),
        );
        let wait = if kids.iter().any(|kid| kid.pidfd.is_none()) { TICK_MS } else { -1 };
        // SAFETY: a list of pollfd of this frame, of its length.
        let n = unsafe { libc::poll(polled.as_mut_ptr(), polled.len() as libc::nfds_t, wait) };
        if n == -1 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return 1;
        }
        reap(&mut kids);
        if n > 0 && polled[0].revents != 0 && !take(&sock, &mut buf, &mut kids, parent) {
            return 0;
        }
    }
}

/// What the helper keeps of serve: its socket alone, on a number above 2,
/// with the null device on 0, 1 and 2; no capability; `NoNewPrivs` off.
/// `Err` is why it cannot serve, with the socket to say it on.
fn prepare(sock: OwnedFd, parent: libc::pid_t) -> Result<OwnedFd, (OwnedFd, String)> {
    // SAFETY: prctl with integers, and getppid, which cannot fail.
    unsafe {
        let zero: libc::c_ulong = 0;
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong, zero, zero, zero);
        if libc::getppid() != parent {
            return Err((sock, "serve ended as its helper started".into()));
        }
        libc::prctl(libc::PR_SET_NAME, c"podssh-helper".as_ptr() as libc::c_ulong, zero, zero, zero);
        // Out of serve's group and terminal: their signals miss it.
        libc::setsid();
        // A child that serve's start ignored would be reaped by nobody.
        libc::signal(libc::SIGCHLD, libc::SIG_DFL);
        for signal in sys::IGNORED {
            libc::signal(signal, libc::SIG_IGN);
        }
    }
    if let Err(e) = sys::no_core() {
        return Err((sock, format!("setrlimit(RLIMIT_CORE): {}", podssh_ws::text::said(&e))));
    }
    // The socket above 2, so that the null device can take 0, 1 and 2.
    let sock = if sock.as_raw_fd() < 3 {
        // SAFETY: F_DUPFD_CLOEXEC makes a new descriptor, owned once.
        let moved = unsafe { libc::fcntl(sock.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 3) };
        if moved == -1 {
            return Err((sock, format!("its socket: {}", podssh_ws::text::said(&io::Error::last_os_error()))));
        }
        drop(sock);
        // SAFETY: the descriptor is new and owned by nothing else.
        unsafe { <OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(moved) }
    } else {
        sock
    };
    sys::close_others(sock.as_raw_fd());
    if let Err(why) = null_on_standard_files() {
        return Err((sock, why));
    }
    if let Err(e) = sys::clear_capabilities() {
        return Err((sock, format!("capset: {}", podssh_ws::text::said(&e))));
    }
    match sys::no_new_privs() {
        Ok(false) => Ok(sock),
        Ok(true) => Err((sock, "the helper has NoNewPrivs".into())),
        Err(e) => Err((sock, format!("prctl(PR_GET_NO_NEW_PRIVS): {}", podssh_ws::text::said(&e)))),
    }
}

/// The null device on 0, 1 and 2: serve's stdin and stdout may be the
/// connection of `--stdio`, and nothing of it may stay here.
fn null_on_standard_files() -> Result<(), String> {
    // SAFETY: open of a C string; dup2 and close of numbers of this process.
    unsafe {
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC);
        if null == -1 {
            return Err(format!("/dev/null: {}", podssh_ws::text::said(&io::Error::last_os_error())));
        }
        for target in 0..3 {
            if target != null && libc::dup2(null, target) == -1 {
                return Err(format!("dup2: {}", podssh_ws::text::said(&io::Error::last_os_error())));
            }
        }
        if null > 2 {
            libc::close(null);
        }
    }
    Ok(())
}

/// Take one request from `sock`. False when serve is gone: the end of the
/// socket, or a parent that is not serve.
fn take(sock: &OwnedFd, buf: &mut [u8], kids: &mut Vec<Kid>, parent: libc::pid_t) -> bool {
    let got = match sys::recv_with_fds(sock.as_raw_fd(), buf) {
        Ok(got) => got,
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => return true,
        Err(_) => return false,
    };
    if got.len == 0 && got.fds.is_empty() {
        return false;
    }
    // SAFETY: getppid cannot fail.
    if unsafe { libc::getppid() } != parent {
        return false;
    }
    let mut fds = got.fds.into_iter();
    // A request with no socket for its reply is dropped: nobody waits.
    let Some(reply) = fds.next() else { return true };
    let _ = sys::set_nonblocking(&reply);
    let rest: Vec<OwnedFd> = fds.collect();
    let checked = codec::decode(&buf[..got.len.min(buf.len())])
        .and_then(|request| codec::fits(&request, 1 + rest.len(), got.cut).map(|()| request));
    let request = match checked {
        Ok(request) => request,
        Err(_) => {
            sys::send_now(reply.as_raw_fd(), &Reply::Refused.encode());
            return true;
        }
    };
    if kids.len() >= MAX_CHILDREN {
        sys::send_now(reply.as_raw_fd(), &Reply::Failed(libc::EAGAIN).encode());
        return true;
    }
    match spawn(&request, rest) {
        Ok(child) => {
            let pid = child.id();
            let pidfd = sys::pidfd_open(pid);
            // The pidfd goes with the pid, so that serve signals this
            // process and never one that took its pid after the reap.
            let given: Vec<RawFd> = pidfd.iter().map(|fd| fd.as_raw_fd()).collect();
            let told = sys::send_with_fds(reply.as_raw_fd(), &Reply::Started(pid).encode(), &given, true).is_ok();
            if !told {
                // serve stopped waiting: no program runs for nobody.
                // SAFETY: kill of this process's own child, not yet reaped.
                unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
            }
            kids.push(Kid { child, reply: told.then_some(reply), pidfd });
        }
        Err(e) => {
            sys::send_now(reply.as_raw_fd(), &Reply::Failed(e.raw_os_error().unwrap_or(libc::EIO)).encode());
        }
    }
    true
}

/// Start `request` with its descriptors: stdin, stdout and stderr, then
/// the hold's two ends. Each copy here closes before this returns, so a
/// pty's master sees the end of its child, and a hold its child's.
fn spawn(request: &Request, fds: Vec<OwnedFd>) -> io::Result<Child> {
    let invalid = || io::Error::from_raw_os_error(libc::EINVAL);
    let mut fds = fds.into_iter();
    let (Some(stdin), Some(stdout), Some(stderr)) = (fds.next(), fds.next(), fds.next()) else {
        return Err(invalid());
    };
    let hold = match (request.hold, fds.next(), fds.next()) {
        (false, None, None) => None,
        (true, Some(tell), Some(wait)) => Some((tell, wait)),
        _ => return Err(invalid()),
    };
    let mut cmd = Command::new(os(&request.program));
    cmd.arg0(os(&request.arg0)).args(request.args.iter().map(|a| os(a)));
    cmd.env_clear().envs(request.vars.iter().map(|(k, v)| (os(k), os(v))));
    cmd.current_dir(os(&request.cwd));
    cmd.stdin(Stdio::from(stdin)).stdout(Stdio::from(stdout)).stderr(Stdio::from(stderr));
    let tty = request.session == Session::Tty;
    let held: Option<(RawFd, RawFd)> = hold.as_ref().map(|(tell, wait)| (tell.as_raw_fd(), wait.as_raw_fd()));
    // SAFETY: between the fork and the exec this calls signal,
    // sigprocmask, setsid, ioctl, getpid, write, read and close alone, each
    // async-signal-safe, on descriptors that this frame holds open until the
    // spawn returns.
    unsafe {
        cmd.pre_exec(move || {
            // Each signal as at a login: neither the helper's ignored ones,
            // nor the ones that serve's start ignored (nohup, `&`).
            sys::default_signals();
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            if tty && libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            if let Some((tell, wait)) = held {
                hold_here(tell, wait);
            }
            Ok(())
        });
    }
    let spawned = cmd.spawn();
    drop(cmd);
    drop(hold);
    spawned
}

fn os(bytes: &[u8]) -> &OsStr {
    OsStr::from_bytes(bytes)
}

/// The child, between its fork and its exec: its pid to serve's scope
/// (T-122, `scope.rs`), then a wait for serve's byte, or the end of the
/// pipe.
///
/// # Safety
/// Between a fork and an exec alone, on two open descriptors.
unsafe fn hold_here(tell: RawFd, wait: RawFd) {
    // SAFETY: the caller's contract; each call is async-signal-safe.
    unsafe {
        let pid = libc::getpid().to_ne_bytes();
        libc::write(tell, pid.as_ptr().cast(), pid.len());
        libc::close(tell);
        let mut byte = 0u8;
        // A signal's interruption reads again; a byte or the end goes on.
        loop {
            let read = libc::read(wait, (&mut byte as *mut u8).cast(), 1);
            if read != -1 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                break;
            }
        }
        libc::close(wait);
    }
}

/// Tell serve the end of each child that ended, and forget it.
fn reap(kids: &mut Vec<Kid>) {
    kids.retain_mut(|kid| {
        // A wait that fails has no status; 255 is OpenSSH's own.
        let status = match kid.child.try_wait() {
            Ok(None) => return true,
            Ok(Some(status)) => status.into_raw(),
            Err(_) => 255 << 8,
        };
        if let Some(reply) = kid.reply.as_ref() {
            sys::send_now(reply.as_raw_fd(), &Reply::Exited(status).encode());
        }
        false
    });
}
