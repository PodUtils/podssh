//! The notices of macOS: a routing socket, which each user may read. Where it
//! is refused, or breaks, the look every two seconds is left: it sees a sleep.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use tokio::io::unix::AsyncFd;
use tokio::io::Interest;

use super::{route_message, Heard};

/// The task that reads the socket ends with it.
pub(super) struct Notices(Option<tokio::task::JoinHandle<()>>);

impl Drop for Notices {
    fn drop(&mut self) {
        if let Some(task) = &self.0 {
            task.abort();
        }
    }
}

pub(super) fn start(heard: &'static Heard) -> Notices {
    let socket = open().and_then(|socket| AsyncFd::with_interest(socket, Interest::READABLE)).ok();
    Notices(socket.map(|socket| tokio::spawn(read(socket, heard))))
}

fn open() -> std::io::Result<OwnedFd> {
    // SAFETY: plain calls on a descriptor that this function owns.
    unsafe {
        let raw = libc::socket(libc::PF_ROUTE, libc::SOCK_RAW, 0);
        if raw < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let socket = OwnedFd::from_raw_fd(raw);
        let flags = libc::fcntl(raw, libc::F_GETFL);
        if libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) < 0
            || flags < 0
            || libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(socket)
    }
}

async fn read(socket: AsyncFd<OwnedFd>, heard: &'static Heard) {
    let mut message = [0u8; 2048];
    loop {
        let Ok(mut ready) = socket.readable().await else { return };
        let got = ready.try_io(|socket| {
            // SAFETY: the buffer is this function's, and as long as it says.
            let n = unsafe { libc::read(socket.as_raw_fd(), message.as_mut_ptr().cast(), message.len()) };
            usize::try_from(n).map_err(|_| std::io::Error::last_os_error())
        });
        match got {
            Ok(Ok(0)) => return,
            Ok(Ok(n)) => {
                if let Some(came) = route_message::read(&message[..n]) {
                    heard.network(came);
                }
            }
            // More came than the socket holds: some of it may be of interest.
            Ok(Err(e)) if e.raw_os_error() == Some(libc::ENOBUFS) => heard.network(true),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Ok(Err(_)) => return,
            Err(_) => {}
        }
    }
}
