//! The system calls of serve's helper (T-1074), Linux's: a socketpair, a
//! datagram with descriptors beside it, the close of each descriptor but
//! one, a pidfd, and the capability sets of the calling thread.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

use super::codec::MAX_FDS;

/// The numbers of `pidfd_send_signal` (Linux 5.1), `pidfd_open` (Linux
/// 5.3) and `close_range` (Linux 5.9), the same on each architecture since
/// 5.1, where a C library of a static build need not name them. Elsewhere
/// (MIPS) none is asked.
#[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
const SYS_PIDFD_SEND_SIGNAL: libc::c_long = 424;
#[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
const SYS_PIDFD_OPEN: libc::c_long = 434;
#[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
const SYS_CLOSE_RANGE: libc::c_long = 436;

/// Room for the header of a control message and [`MAX_FDS`] descriptors,
/// aligned as `cmsghdr` must be.
#[repr(C, align(8))]
struct Space([u8; 128]);

fn last() -> io::Error {
    io::Error::last_os_error()
}

/// A pair of connected sockets of `kind`, each closed at an exec.
pub fn socketpair(kind: libc::c_int) -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [-1; 2];
    // SAFETY: socketpair fills two descriptors, each owned once below.
    if unsafe { libc::socketpair(libc::AF_UNIX, kind | libc::SOCK_CLOEXEC, 0, fds.as_mut_ptr()) } == -1 {
        return Err(last());
    }
    // SAFETY: both descriptors are new and owned by nothing else.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// A pipe, its read end first, each end closed at an exec.
pub fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [-1; 2];
    // SAFETY: pipe2 fills two descriptors, each owned once below.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } == -1 {
        return Err(last());
    }
    // SAFETY: both descriptors are new and owned by nothing else.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// Send `bytes` as one datagram on `sock`, with `fds` beside it; a peer
/// that is gone is an error, never a SIGPIPE. With `now`, a socket with no
/// room is `WouldBlock`, never a wait.
pub fn send_with_fds(sock: RawFd, bytes: &[u8], fds: &[RawFd], now: bool) -> io::Result<()> {
    if fds.len() > MAX_FDS {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "more descriptors than a request takes"));
    }
    let mut space = Space([0; 128]);
    // SAFETY: the header points at `bytes`, `fds` and `space`, which live
    // through the call; the control message fits in `space`, whose
    // alignment is cmsghdr's.
    unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        let mut iov = libc::iovec { iov_base: bytes.as_ptr() as *mut libc::c_void, iov_len: bytes.len() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        if !fds.is_empty() {
            let size = std::mem::size_of_val(fds) as u32;
            msg.msg_control = space.0.as_mut_ptr().cast();
            msg.msg_controllen = libc::CMSG_SPACE(size) as _;
            let cmsg = libc::CMSG_FIRSTHDR(&msg);
            (*cmsg).cmsg_level = libc::SOL_SOCKET;
            (*cmsg).cmsg_type = libc::SCM_RIGHTS;
            (*cmsg).cmsg_len = libc::CMSG_LEN(size) as _;
            std::ptr::copy_nonoverlapping(fds.as_ptr().cast::<u8>(), libc::CMSG_DATA(cmsg), size as usize);
        }
        loop {
            let flags = if now { libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT } else { libc::MSG_NOSIGNAL };
            let sent = libc::sendmsg(sock, &msg, flags);
            if sent >= 0 {
                if sent as usize == bytes.len() {
                    return Ok(());
                }
                return Err(io::Error::new(io::ErrorKind::WriteZero, "a part of the datagram was sent"));
            }
            let e = last();
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
        }
    }
}

/// One datagram received on `sock` into `buf`.
pub struct Received {
    /// Its bytes in `buf`; 0 is the end of the peer.
    pub len: usize,
    /// Its descriptors, each closed at an exec and when dropped.
    pub fds: Vec<OwnedFd>,
    /// The kernel cut its bytes (`MSG_TRUNC`) or its descriptors
    /// (`MSG_CTRUNC`: more than [`MAX_FDS`], the rest closed).
    pub cut: bool,
}

/// Receive one datagram on `sock`: room for `buf.len()` bytes and
/// [`MAX_FDS`] descriptors; each descriptor that came is owned by the
/// result, so a request refused later closes them all.
pub fn recv_with_fds(sock: RawFd, buf: &mut [u8]) -> io::Result<Received> {
    let mut space = Space([0; 128]);
    // SAFETY: the header points at `buf` and `space`, which live through
    // the call; each descriptor read from the control message is new to
    // this process (SCM_RIGHTS) and owned once.
    unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        let mut iov = libc::iovec { iov_base: buf.as_mut_ptr().cast(), iov_len: buf.len() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = space.0.as_mut_ptr().cast();
        msg.msg_controllen = libc::CMSG_SPACE((MAX_FDS * std::mem::size_of::<RawFd>()) as u32) as _;
        let n = loop {
            let n = libc::recvmsg(sock, &mut msg, libc::MSG_CMSG_CLOEXEC);
            if n >= 0 {
                break n as usize;
            }
            let e = last();
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
        };
        let mut fds = Vec::new();
        let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
        while !cmsg.is_null() {
            if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SCM_RIGHTS {
                let data = libc::CMSG_DATA(cmsg);
                let bytes = ((*cmsg).cmsg_len as usize).saturating_sub(libc::CMSG_LEN(0) as usize);
                for i in 0..bytes / std::mem::size_of::<RawFd>() {
                    let mut fd: RawFd = -1;
                    std::ptr::copy_nonoverlapping(
                        data.add(i * std::mem::size_of::<RawFd>()),
                        (&mut fd as *mut RawFd).cast::<u8>(),
                        std::mem::size_of::<RawFd>(),
                    );
                    if fd >= 0 {
                        fds.push(OwnedFd::from_raw_fd(fd));
                    }
                }
            }
            cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
        }
        let cut = msg.msg_flags & (libc::MSG_TRUNC | libc::MSG_CTRUNC) != 0;
        Ok(Received { len: n, fds, cut })
    }
}

/// Write `bytes` on a socket that is not waited on: a peer that is gone,
/// or that reads nothing, is an error, never a SIGPIPE or a wait.
pub fn send_now(sock: RawFd, bytes: &[u8]) -> bool {
    // SAFETY: a buffer of the caller's, valid for its length.
    let sent = unsafe { libc::send(sock, bytes.as_ptr().cast(), bytes.len(), libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT) };
    sent >= 0 && sent as usize == bytes.len()
}

/// Make `fd` non-blocking.
pub fn set_nonblocking(fd: &OwnedFd) -> io::Result<()> {
    // SAFETY: fcntl on a descriptor held open; only its flags change.
    unsafe {
        let flags = libc::fcntl(fd.as_raw_fd(), libc::F_GETFL);
        if flags == -1 || libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) == -1 {
            return Err(last());
        }
    }
    Ok(())
}

/// A pidfd of `pid`, a child of this process, which polls readable when it
/// ends; None on a kernel before 5.3, where the helper looks each tick.
pub fn pidfd_open(pid: u32) -> Option<OwnedFd> {
    #[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
    {
        let flags: libc::c_uint = 0;
        // SAFETY: pidfd_open takes a pid and flags, and returns a new
        // descriptor or -1.
        let fd = unsafe { libc::syscall(SYS_PIDFD_OPEN, pid as libc::pid_t, flags) };
        if fd >= 0 {
            // SAFETY: the descriptor is new and owned once.
            return Some(unsafe { OwnedFd::from_raw_fd(fd as RawFd) });
        }
    }
    let _ = pid;
    None
}

/// Close each descriptor of this process at 3 and above but `keep`:
/// `close_range` where the kernel has it, else each one that
/// `/proc/self/fd` lists, else each number up to the larger limit of open
/// files.
pub fn close_others(keep: RawFd) {
    #[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
    {
        let flags: libc::c_uint = 0;
        let range = |low: RawFd, high: libc::c_uint| {
            // SAFETY: close_range takes two numbers and flags; it closes
            // only descriptors of this process.
            (low as libc::c_uint) > high
                || unsafe { libc::syscall(SYS_CLOSE_RANGE, low as libc::c_uint, high, flags) } == 0
        };
        if keep >= 3 && range(3, (keep - 1) as libc::c_uint) && range(keep + 1, libc::c_uint::MAX) {
            return;
        }
    }
    let listed: Option<Vec<RawFd>> = std::fs::read_dir("/proc/self/fd")
        .ok()
        .map(|dir| dir.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect());
    let numbers: Vec<RawFd> = match listed {
        // The directory's own descriptor is listed too, and closed by now.
        Some(listed) => listed,
        None => {
            let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            // SAFETY: getrlimit fills a struct of this frame.
            let most = match unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } {
                // The larger limit: a descriptor may be open above a soft
                // limit that was lowered after it opened. No limit is 2^20.
                0 => {
                    let bound = |v: libc::rlim_t| if v == libc::RLIM_INFINITY { 1 << 20 } else { v };
                    bound(limit.rlim_cur).max(bound(limit.rlim_max)).min(RawFd::MAX as libc::rlim_t) as RawFd
                }
                _ => 1 << 20,
            };
            (3..most).collect()
        }
    };
    for fd in numbers.into_iter().filter(|fd| *fd >= 3 && *fd != keep) {
        // SAFETY: close of a number; one that is not open fails with EBADF.
        unsafe { libc::close(fd) };
    }
}

/// `signal` to the process of `pidfd`, never to another that took its pid;
/// one that ended already is no error.
#[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
pub fn pidfd_signal(pidfd: &OwnedFd, signal: libc::c_int) -> io::Result<()> {
    let flags: libc::c_uint = 0;
    // SAFETY: pidfd_send_signal takes a descriptor, a signal number, no
    // siginfo and flags.
    let rc = unsafe {
        libc::syscall(SYS_PIDFD_SEND_SIGNAL, pidfd.as_raw_fd(), signal, std::ptr::null::<libc::siginfo_t>(), flags)
    };
    match rc {
        0 => Ok(()),
        _ if last().raw_os_error() == Some(libc::ESRCH) => Ok(()),
        _ => Err(last()),
    }
}

/// No pidfd here (MIPS).
#[cfg(any(target_arch = "mips", target_arch = "mips64"))]
pub fn pidfd_signal(pidfd: &OwnedFd, signal: libc::c_int) -> io::Result<()> {
    let _ = (pidfd, signal);
    Err(io::Error::from_raw_os_error(libc::ENOSYS))
}

/// The signals that the helper ignores for itself: a hangup, a Ctrl-C or a
/// stop of serve's group or terminal ends serve, which ends the helper.
pub const IGNORED: [libc::c_int; 6] =
    [libc::SIGHUP, libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGUSR1, libc::SIGUSR2];

/// Each signal's action back to its default, and an empty mask: a program
/// starts as from a login, whatever serve or the helper ignored. Safe
/// between a fork and an exec: `signal` and `sigprocmask` alone.
pub fn default_signals() {
    // Linux numbers its signals 1 to 64; SIGKILL, SIGSTOP and the C
    // library's own refuse, which changes nothing.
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

/// No core file of this process: a crash of the helper would write the
/// memory of serve that it copied at its fork.
pub fn no_core() -> io::Result<()> {
    let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: setrlimit reads a struct of this frame.
    match unsafe { libc::setrlimit(libc::RLIMIT_CORE, &none) } {
        0 => Ok(()),
        _ => Err(last()),
    }
}

/// `NoNewPrivs` on the calling thread.
pub fn set_no_new_privs() -> io::Result<()> {
    let (zero, one): (libc::c_ulong, libc::c_ulong) = (0, 1);
    // SAFETY: each argument is an integer of the width that prctl reads.
    match unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, one, zero, zero, zero) } {
        0 => Ok(()),
        _ => Err(last()),
    }
}

/// Whether the calling thread has `NoNewPrivs`, which no child can lose.
pub fn no_new_privs() -> io::Result<bool> {
    let zero: libc::c_ulong = 0;
    // SAFETY: each argument is an integer of the width that prctl reads.
    match unsafe { libc::prctl(libc::PR_GET_NO_NEW_PRIVS, zero, zero, zero, zero) } {
        -1 => Err(last()),
        n => Ok(n == 1),
    }
}

/// `_LINUX_CAPABILITY_VERSION_3`: two records of 32 bits for 64 capabilities.
const CAP_VERSION_3: u32 = 0x2008_0522;

// The kernel reads them; this code only writes them.
#[allow(dead_code)]
#[repr(C)]
struct CapHeader {
    version: u32,
    pid: libc::c_int,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CapData {
    effective: u32,
    permitted: u32,
    inheritable: u32,
}

/// Empty the effective, permitted and inheritable sets of the calling
/// thread, which also empties its ambient set; the bounding set stays, so
/// that a set-user-ID program of a session (sudo) gets its capabilities.
pub fn clear_capabilities() -> io::Result<()> {
    let mut header = CapHeader { version: CAP_VERSION_3, pid: 0 };
    let data = [CapData::default(); 2];
    // SAFETY: a header and two records of version 3, as capset(2) asks;
    // both live through the call, and the records are only read.
    match unsafe { libc::syscall(libc::SYS_capset, &mut header as *mut CapHeader, data.as_ptr()) } {
        0 => Ok(()),
        _ => Err(last()),
    }
}
