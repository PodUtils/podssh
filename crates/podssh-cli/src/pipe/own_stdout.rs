//! This process's stdout as an end of a pipe: its shutdown is an end that the
//! reader sees. tokio's own does nothing, so a reader of `podssh pipe` waited
//! for ever for the end of a connection that was gone, as long as it kept
//! podssh's stdin open: a mux or OpenSSH whose ProxyCommand podssh is.

use std::io;
use std::pin::Pin;
use std::task::{ready, Context, Poll};

use tokio::io::AsyncWrite;

use crate::flushing::Flushing;

pub(super) struct OwnStdout {
    inner: Flushing<tokio::io::Stdout>,
    closed: bool,
}

pub(super) fn stdout() -> OwnStdout {
    OwnStdout { inner: crate::flushing::stdout(), closed: false }
}

impl AsyncWrite for OwnStdout {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(Pin::new(&mut self.inner).poll_flush(cx))?;
        if !std::mem::replace(&mut self.closed, true) {
            close();
        }
        Poll::Ready(Ok(()))
    }
}

/// End the stdout of this process. The null device takes its place, so that
/// its number is never another file's. A socket's other direction, which may
/// be this process's stdin, goes on.
#[cfg(unix)]
fn close() {
    use std::os::fd::AsRawFd;
    let Ok(null) = std::fs::OpenOptions::new().write(true).open("/dev/null") else { return };
    // SAFETY: calls on this process's own descriptors; on what is no socket
    // the first one fails and changes nothing.
    unsafe {
        libc::shutdown(libc::STDOUT_FILENO, libc::SHUT_WR);
        libc::dup2(null.as_raw_fd(), libc::STDOUT_FILENO);
    }
}

/// The same on Windows, for a pipe: a console has no end to say. Rust reads
/// the standard handle at each write, and takes none as a sink.
#[cfg(windows)]
fn close() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_PIPE};
    use windows_sys::Win32::System::Console::{GetStdHandle, SetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
    // SAFETY: the standard handles of this process; the one that is closed is
    // taken out of its place first, and is not stderr's too.
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if out.is_null() || GetFileType(out) != FILE_TYPE_PIPE || out == GetStdHandle(STD_ERROR_HANDLE) {
            return;
        }
        SetStdHandle(STD_OUTPUT_HANDLE, std::ptr::null_mut());
        CloseHandle(out);
    }
}

#[cfg(not(any(unix, windows)))]
fn close() {}
