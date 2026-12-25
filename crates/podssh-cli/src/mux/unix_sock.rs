//! The local side of a mux of the engine on Unix: `HOME/run/KEY.sock`, or,
//! where that is too long for the address of a socket, a name made of two
//! digests in `/tmp/podssh-UID/mux-homes`. The directory has mode 0700 and
//! belongs to this user, the socket has mode 0600, and each end reads the
//! other's user from the kernel. A socket that nobody serves is replaced;
//! one that answers is left alone. Two starts at once take turns before
//! either gets here (`turn.rs`).

use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use tokio::net::{UnixListener, UnixStream};

use super::local::{not_ours, Home, Site};
use super::place::{digest, short_dir};

/// The short place's directory.
const SHORT: &str = "mux-homes";

/// The stream of a client.
pub(super) type ClientStream = UnixStream;

fn euid() -> u32 {
    // SAFETY: geteuid reads the process's own id and cannot fail.
    unsafe { libc::geteuid() }
}

fn home(site: &Site) -> io::Result<&Home> {
    match site {
        Site::Home(home) => Ok(home),
        Site::Own => Err(io::Error::new(io::ErrorKind::Unsupported, "a mux of the engine has a home on this system")),
    }
}

/// The key of `host` in a socket's name. Where a file system folds case, the
/// second of two names finds the first one's socket, whose engine refuses it.
pub(super) fn key(host: &str) -> String {
    super::place::key(host)
}

/// The socket of the mux of `key`.
pub(super) fn place(site: &Site, key: &str) -> io::Result<String> {
    let home = home(site)?;
    let path = home.run().join(format!("{key}.sock"));
    // The address holds the path and its NUL.
    if path.as_os_str().len() < crate::pipe::unix::SUN_PATH {
        return Ok(path.display().to_string());
    }
    let short = short_dir(SHORT).join(format!("{}{:016x}.sock", home.tag(), digest(key.as_bytes())));
    Ok(short.display().to_string())
}

/// The path that the turn's lock of `key` stands beside.
pub(super) fn turn_place(site: &Site, key: &str) -> Result<PathBuf, String> {
    let home = home(site).map_err(|e| podssh_ws::text::said(&e))?;
    Ok(home.run().join(format!("{key}.sock")))
}

/// Each socket of the home: the key (of a short name, the name) and the
/// place.
pub(super) fn all(site: &Site) -> io::Result<Vec<(String, String)>> {
    let home = home(site)?;
    let mut found = Vec::new();
    for (dir, start) in [(home.run(), String::new()), (short_dir(SHORT), home.tag())] {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            if let Some(key) = name.strip_suffix(".sock").filter(|key| key.starts_with(&start)) {
                found.push((key.to_string(), entry.path().display().to_string()));
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The socket at `place` as a client, once its server is known to run as
/// this user.
pub(super) async fn connect(place: &str) -> io::Result<ClientStream> {
    let stream = UnixStream::connect(place).await?;
    let uid = stream.peer_cred()?.uid();
    if uid != euid() {
        return Err(not_ours(place, &format!("uid {uid}")));
    }
    Ok(stream)
}

/// [`connect`] with no runtime, for a client that copies with threads.
pub(super) fn connect_now(place: &str) -> io::Result<std::os::unix::net::UnixStream> {
    let stream = std::os::unix::net::UnixStream::connect(place)?;
    let uid = peer_uid(&stream)?;
    if uid != euid() {
        return Err(not_ours(place, &format!("uid {uid}")));
    }
    Ok(stream)
}

/// The user of the program at the other end, as the kernel knows it.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn peer_uid(stream: &std::os::unix::net::UnixStream) -> io::Result<u32> {
    use std::os::fd::AsRawFd;
    // SAFETY: a ucred of zeros is a value of its type.
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let into = (&mut cred as *mut libc::ucred).cast();
    // SAFETY: the descriptor is open, and `into` holds `len` bytes.
    match unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, into, &mut len) } {
        0 => Ok(cred.uid),
        _ => Err(io::Error::last_os_error()),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn peer_uid(stream: &std::os::unix::net::UnixStream) -> io::Result<u32> {
    use std::os::fd::AsRawFd;
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: the descriptor is open, and the two values are this frame's.
    match unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } {
        0 => Ok(uid),
        _ => Err(io::Error::last_os_error()),
    }
}

/// The socket of a daemon. Its file goes with it, while it is still its own:
/// a daemon that took the name over has put another there.
pub(super) struct Listener {
    inner: UnixListener,
    path: PathBuf,
    /// The device and the number of the file that was made here.
    file: Option<(u64, u64)>,
}

fn file_of(path: &Path) -> Option<(u64, u64)> {
    std::fs::symlink_metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

impl Drop for Listener {
    fn drop(&mut self) {
        if self.file.is_some() && file_of(&self.path) == self.file {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl Listener {
    /// Listen at `place` for the mux of `host`: the exit code and the line
    /// when a program serves it already, or this host allows no socket.
    pub(super) fn first(place: &str, _host: &str) -> Result<Listener, (i32, String)> {
        let path = PathBuf::from(place);
        if let Some(dir) = path.parent() {
            podssh_relay::cache::private_dir(dir).map_err(|e| {
                let why = format!("{}: {}", dir.display(), podssh_ws::text::said(&e));
                (crate::exitmap::sysexits::EX_CONFIG, why)
            })?;
        }
        let inner = crate::pipe::listen::control_socket(place)?;
        let file = file_of(&path);
        Ok(Listener { inner, path, file })
    }

    /// The next client of this user; another user's is closed, and `say` has
    /// the line.
    pub(super) async fn accept(&mut self, say: &mut (dyn FnMut(&str) + Send)) -> io::Result<UnixStream> {
        loop {
            let (stream, _) = self.inner.accept().await?;
            match stream.peer_cred() {
                Ok(cred) if cred.uid() == euid() => return Ok(stream),
                Ok(cred) => say(&format!("closed a client of uid {}: this mux is for uid {}", cred.uid(), euid())),
                Err(e) => say(&format!("closed a client whose user is not known: {}", podssh_ws::text::said(&e))),
            }
        }
    }
}
