//! The start of serve's helper (T-1074): probed first (rule 1 of
//! `AGENTS.md`), then forked before serve gives up its privileges and
//! before its runtime makes threads, and ready, or not, within
//! [`READY_WAIT`].

use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::client::{Control, State};
use super::{helper, sys, Helper};
use crate::server::Say;

/// How long the helper may take to say that it is ready.
pub const READY_WAIT: Duration = Duration::from_secs(2);

fn said(e: &io::Error) -> String {
    podssh_ws::text::said(e)
}

/// Fork the helper of the sessions. With `required` (`--privsep
/// require`), a helper that is gone later fails each start; else a start
/// runs in serve, and a line says so. A thread of serve reaps the helper,
/// and says on `say` when it ends while serve runs. `Err` is why no helper
/// runs, the words of serve's one line.
pub fn start(required: bool, say: Option<Say>) -> Result<Helper, String> {
    // SAFETY: geteuid has no precondition and cannot fail.
    if unsafe { libc::geteuid() } == 0 {
        return Err("serve runs as root, whose sessions would each hold every capability: run serve as a user of its \
                    own"
            .into());
    }
    match sys::no_new_privs() {
        Ok(false) => {}
        Ok(true) => {
            return Err("this process started with NoNewPrivs (a unit's NoNewPrivileges=yes, a container's \
                        no-new-privileges), which no child of it can lose"
                .into());
        }
        Err(e) => return Err(format!("prctl(PR_GET_NO_NEW_PRIVS): {}", said(&e))),
    }
    let (ours, theirs) =
        sys::socketpair(libc::SOCK_SEQPACKET).map_err(|e| format!("no socketpair for the helper: {}", said(&e)))?;
    // SAFETY: getpid has no precondition and cannot fail.
    let parent = unsafe { libc::getpid() };
    // SAFETY: the child runs the helper alone and ends by _exit: it never
    // returns into this frame. The process has its first thread, which
    // waits on a channel and holds no lock, and this one (`main.rs`); the
    // C library takes its allocator's locks across the fork.
    match unsafe { libc::fork() } {
        -1 => Err(format!("fork: {}", said(&io::Error::last_os_error()))),
        0 => helper::run(theirs, parent),
        pid => {
            drop(theirs);
            // The helper's pidfd before anything can reap it: a stop of it
            // later reaches it alone.
            let pidfd = sys::pidfd_open(pid as u32);
            let state = Arc::new(State::default());
            match ready(&ours).and_then(|()| watch(pid, required, state.clone(), say)) {
                Ok(()) => Ok(Helper { control: Arc::new(Control::new(ours, pid, pidfd, required, state)) }),
                Err(why) => {
                    // SAFETY: kill and waitpid of this process's own child,
                    // which no watcher reaps.
                    unsafe {
                        libc::kill(pid, libc::SIGKILL);
                        libc::waitpid(pid, std::ptr::null_mut(), 0);
                    }
                    Err(why)
                }
            }
        }
    }
}

/// The helper's first datagram: `R` when it is ready, `F` and the reason
/// when it cannot serve; nothing within [`READY_WAIT`] is a refusal too.
fn ready(sock: &OwnedFd) -> Result<(), String> {
    let deadline = Instant::now() + READY_WAIT;
    let mut buf = [0u8; 256];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("the helper did not say that it was ready within {} s", READY_WAIT.as_secs()));
        }
        let mut poll = libc::pollfd { fd: sock.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one pollfd of this frame.
        let n = unsafe { libc::poll(&mut poll, 1, left.as_millis().clamp(1, 60_000) as libc::c_int) };
        if n <= 0 {
            continue;
        }
        // SAFETY: a buffer of this frame, valid for its length.
        let got = unsafe { libc::recv(sock.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
        return match (got, buf.first()) {
            (1.., Some(b'R')) => Ok(()),
            (1.., Some(b'F')) => Err(String::from_utf8_lossy(&buf[1..got as usize]).into_owned()),
            (0, _) => Err("the helper ended at its start".into()),
            (-1, _) if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted => continue,
            (-1, _) => Err(format!("the helper's socket: {}", said(&io::Error::last_os_error()))),
            _ => Err("the helper's first word was not ready".into()),
        };
    }
}

/// A thread of serve that waits for the helper's end: it reaps it, marks
/// it down, and says one line unless serve stopped it or ends. It starts
/// before serve gives up its privileges, so it gives up its own first
/// (`NoNewPrivs`, no capability), and the start waits for that: no thread
/// of serve keeps one (`harden::give_up_at` reads each).
fn watch(pid: libc::pid_t, required: bool, state: Arc<State>, say: Option<Say>) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let watcher = move || {
        let confined = sys::set_no_new_privs().and_then(|()| sys::clear_capabilities());
        let failed = confined.is_err();
        let _ = tx.send(confined.map_err(|e| said(&e)));
        if failed {
            return;
        }
        let mut status = 0;
        let rc = loop {
            // SAFETY: waitpid of this process's own child, into a frame's int.
            let rc = unsafe { libc::waitpid(pid, &mut status, 0) };
            if rc != -1 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                break rc;
            }
        };
        state.down.store(true, Ordering::SeqCst);
        if state.quiet.load(Ordering::SeqCst) {
            return;
        }
        let how = if rc == -1 {
            "is gone".to_string()
        } else if libc::WIFSIGNALED(status) {
            format!("was killed by signal {}", libc::WTERMSIG(status))
        } else {
            format!("ended with status {}", libc::WEXITSTATUS(status))
        };
        let then = if required {
            "each session start fails from now on (--privsep require)"
        } else {
            "each session starts in serve from now on, with NoNewPrivs"
        };
        if let Some(Say(say)) = say.as_ref() {
            say(&format!("serve's helper (pid {pid}) {how}: {then}"));
        }
    };
    std::thread::Builder::new()
        .name("podssh-helper-watch".into())
        .spawn(watcher)
        .map_err(|e| format!("no thread to watch the helper: {}", said(&e)))?;
    match rx.recv_timeout(READY_WAIT) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(why)) => Err(format!("the thread that watches the helper kept its privileges: {why}")),
        Err(_) => Err("the thread that watches the helper did not start".into()),
    }
}
