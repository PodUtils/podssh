//! A stream to a port of a guest's vsock (AF_VSOCK), the way `podssh serve
//! --allow-vsock` opens a guest for a client's `-J` (T-1085, GitHub #373).
//! The kernel's socket, made non-blocking and polled by tokio; its read
//! half and its write half share the descriptor, so that each side of a
//! forward runs on its own. Linux's alone: elsewhere [`probe`] and
//! [`connect`] say that the system has no vsock.

use std::io;
use std::time::Duration;

/// Whether this host can open a vsock: a socket made and closed. `Err` is
/// why not, as the kernel said it (no module, or a family that a sandbox
/// refuses).
pub fn probe() -> io::Result<()> {
    imp::probe()
}

/// A stream to `port` of the guest `cid`, within `limit`.
pub async fn connect(cid: u32, port: u32, limit: Duration) -> io::Result<Stream> {
    imp::connect(cid, port, limit).await
}

pub use imp::Stream;
#[cfg(target_os = "linux")]
pub use imp::{ReadHalf, WriteHalf};

#[cfg(target_os = "linux")]
mod imp {
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
    use std::pin::Pin;
    use std::sync::Arc;
    use std::task::{ready, Context, Poll};
    use std::time::Duration;

    use tokio::io::unix::AsyncFd;
    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

    /// A connected stream of a vsock.
    #[derive(Debug)]
    pub struct Stream(Arc<AsyncFd<OwnedFd>>);

    /// The read half of a [`Stream`].
    #[derive(Debug)]
    pub struct ReadHalf(Arc<AsyncFd<OwnedFd>>);

    /// The write half of a [`Stream`]; its shutdown is the stream's
    /// half-close, as TCP's is.
    #[derive(Debug)]
    pub struct WriteHalf(Arc<AsyncFd<OwnedFd>>);

    impl Stream {
        /// Its two halves, each owned; the descriptor closes when both went.
        pub fn halves(self) -> (ReadHalf, WriteHalf) {
            (ReadHalf(self.0.clone()), WriteHalf(self.0))
        }
    }

    /// A new socket of a vsock stream, non-blocking, closed on exec.
    fn socket() -> io::Result<OwnedFd> {
        let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
        // SAFETY: socket(2) with constant arguments; the descriptor is owned below.
        let fd = unsafe { libc::socket(libc::AF_VSOCK, kind, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a new descriptor that nothing else owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    pub(super) fn probe() -> io::Result<()> {
        socket().map(drop)
    }

    /// The error that the socket keeps: that of its connect.
    fn kept_error(fd: RawFd) -> io::Result<i32> {
        let mut err: libc::c_int = 0;
        let mut len = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
        // SAFETY: getsockopt writes one int, of `len`'s size, into `err`.
        let rc = unsafe { libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_ERROR, (&raw mut err).cast(), &mut len) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(err)
    }

    pub(super) async fn connect(cid: u32, port: u32, limit: Duration) -> io::Result<Stream> {
        let fd = socket()?;
        // SAFETY: an all-zero sockaddr_vm is valid, and its padding must be zero.
        let mut addr: libc::sockaddr_vm = unsafe { std::mem::zeroed() };
        addr.svm_family = libc::AF_VSOCK as libc::sa_family_t;
        addr.svm_cid = cid;
        addr.svm_port = port;
        let size = std::mem::size_of::<libc::sockaddr_vm>() as libc::socklen_t;
        // SAFETY: `addr` is a sockaddr_vm of `size` bytes, alive for the call.
        let rc = unsafe { libc::connect(fd.as_raw_fd(), (&raw const addr).cast(), size) };
        let pending = rc != 0;
        if pending {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::EINPROGRESS) {
                return Err(e);
            }
        }
        // SAFETY: the AsyncFd owns the descriptor, which stays open and the
        // same until the AsyncFd drops it.
        let fd = unsafe { AsyncFd::register(fd) }.map_err(|e| e.into_parts().1)?;
        if pending {
            // The kernel ends a connect that no guest answers by its own
            // limit (2 s by default); this one holds where it does not.
            let ready = tokio::time::timeout(limit, fd.writable()).await;
            let Ok(ready) = ready else {
                let why = format!("no answer within {} s", limit.as_secs());
                return Err(io::Error::new(io::ErrorKind::TimedOut, why));
            };
            let _ready = ready?;
            match kept_error(fd.get_ref().as_raw_fd())? {
                0 => {}
                code => return Err(io::Error::from_raw_os_error(code)),
            }
        }
        Ok(Stream(Arc::new(fd)))
    }

    impl AsyncRead for ReadHalf {
        fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
            loop {
                let mut guard = ready!(self.0.poll_read_ready(cx))?;
                let unfilled = buf.initialize_unfilled();
                let read = guard.try_io(|fd| {
                    let raw = fd.get_ref().as_raw_fd();
                    // SAFETY: read into the initialized part of the buffer.
                    let n = unsafe { libc::read(raw, unfilled.as_mut_ptr().cast(), unfilled.len()) };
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
                    Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Ok(Err(e)) => return Poll::Ready(Err(e)),
                    // Not ready after all: wait again.
                    Err(_would_block) => continue,
                }
            }
        }
    }

    impl AsyncWrite for WriteHalf {
        fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
            loop {
                let mut guard = ready!(self.0.poll_write_ready(cx))?;
                let written = guard.try_io(|fd| {
                    let raw = fd.get_ref().as_raw_fd();
                    // SAFETY: send from the caller's bytes; MSG_NOSIGNAL, so that a
                    // gone peer is an error and never SIGPIPE.
                    let n = unsafe { libc::send(raw, data.as_ptr().cast(), data.len(), libc::MSG_NOSIGNAL) };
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

        /// The half-close: the guest reads its end, and its answer still
        /// comes. A stream that the guest ended is closed already.
        fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            // SAFETY: shutdown(2) on a descriptor that this half shares.
            if unsafe { libc::shutdown(self.0.get_ref().as_raw_fd(), libc::SHUT_WR) } != 0 {
                let e = io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::ENOTCONN) {
                    return Poll::Ready(Err(e));
                }
            }
            Poll::Ready(Ok(()))
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use std::io;
    use std::time::Duration;

    /// No stream: this system has no vsock.
    #[derive(Debug)]
    pub enum Stream {}

    fn none() -> io::Error {
        io::Error::new(io::ErrorKind::Unsupported, "AF_VSOCK is Linux's, and this system has none")
    }

    pub(super) fn probe() -> io::Result<()> {
        Err(none())
    }

    pub(super) async fn connect(_cid: u32, _port: u32, _limit: Duration) -> io::Result<Stream> {
        Err(none())
    }
}
