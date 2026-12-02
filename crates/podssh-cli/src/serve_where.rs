//! Where `podssh serve` finds what its host gives it: the peer of its stdin,
//! the default `authorized_keys`, and whether a path is in a directory that a
//! reboot empties. Apart from `serve.rs` so that each file stays short.

use std::path::{Path, PathBuf};

/// The address of the client where stdin is a TCP socket (an inetd or a
/// socket of systemd, as `sshd -i` takes one), for the `from=` of a key
/// line; None for a pipe, which a ProxyCommand and the relay give.
#[cfg(unix)]
pub(crate) fn peer_of_stdin() -> Option<std::net::IpAddr> {
    use std::os::fd::FromRawFd;
    // SAFETY: descriptor 0 is open for the whole run, and ManuallyDrop
    // never closes it; getpeername on a pipe fails with ENOTSOCK.
    let stdin = std::mem::ManuallyDrop::new(unsafe { std::net::TcpStream::from_raw_fd(0) });
    stdin.peer_addr().ok().map(|addr| addr.ip().to_canonical())
}

#[cfg(not(unix))]
pub(crate) fn peer_of_stdin() -> Option<std::net::IpAddr> {
    None
}

/// `~/.ssh/authorized_keys`, as sshd reads it; none with no home.
pub(crate) fn default_file() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let home = var("HOME").or_else(|| if cfg!(windows) { var("USERPROFILE") } else { None })?;
    Some(PathBuf::from(home).join(".ssh").join("authorized_keys"))
}

/// Whether `path` is in a directory that a reboot or a logout empties.
pub(crate) fn temporary(path: &Path) -> bool {
    let mut places = vec![std::env::temp_dir(), PathBuf::from("/tmp"), PathBuf::from("/dev/shm")];
    places.extend(std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()).map(PathBuf::from));
    places.iter().any(|place| path.starts_with(place))
}
