//! The listener of a process of a home, for this user alone. A new process
//! makes it aside and then publishes it in one step, so an address that was
//! published leads to somebody at each moment, also in a take-over: on Unix
//! by a rename over the old socket, on Windows as one more instance of the
//! pipe's name. The process that is replaced goes on accepting until the
//! new one said that it has the name.

use std::io;
use std::path::Path;

use super::wire::Duplex;

#[cfg(unix)]
pub use unix::{connect, Door};
#[cfg(windows)]
pub use win::{connect, Door};

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    use std::path::PathBuf;

    use super::*;

    pub struct Door {
        listener: tokio::net::UnixListener,
        path: PathBuf,
        /// The file of the socket: a path alone may name another's by now.
        id: (u64, u64),
        published: bool,
    }

    fn id(path: &Path) -> io::Result<(u64, u64)> {
        std::fs::symlink_metadata(path).map(|m| (m.dev(), m.ino()))
    }

    impl Door {
        /// Listen at a new name beside `address`; `publish` gives it that.
        pub fn make(address: &Path) -> io::Result<Door> {
            if let Some(dir) = address.parent() {
                podssh_relay::cache::private_dir(dir)?;
            }
            let path = address.with_extension(format!("{:08x}", rand::random::<u32>()));
            let shown = path.to_string_lossy().into_owned();
            let listener = crate::pipe::listen::control_socket(&shown).map_err(|(_, line)| io::Error::other(line))?;
            let id = id(&path)?;
            Ok(Door { listener, path, id, published: false })
        }

        pub fn publish(&mut self, address: &Path) -> io::Result<()> {
            std::fs::rename(&self.path, address)?;
            self.path = address.to_path_buf();
            self.published = true;
            Ok(())
        }

        /// Whether the published name still leads here: a cleaner of /tmp
        /// may have removed the socket, or another process took the name.
        pub fn intact(&self) -> bool {
            self.published && id(&self.path).is_ok_and(|now| now == self.id)
        }

        /// Keep the backlog, but direct no new client here. A takeover has
        /// already replaced the path with the next process's socket.
        pub fn last_clients(&mut self) {
            if self.intact() {
                let _ = std::fs::remove_file(&self.path);
            }
        }

        /// The next client of this user; another user's is closed.
        pub async fn accept(&mut self) -> io::Result<Box<dyn Duplex>> {
            loop {
                let (stream, _) = self.listener.accept().await?;
                if ours(&stream)? {
                    return Ok(Box::new(stream));
                }
            }
        }
    }

    impl Drop for Door {
        fn drop(&mut self) {
            if id(&self.path).is_ok_and(|now| now == self.id) {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }

    fn ours(stream: &tokio::net::UnixStream) -> io::Result<bool> {
        // SAFETY: geteuid cannot fail.
        Ok(stream.peer_cred()?.uid() == unsafe { libc::geteuid() })
    }

    pub async fn connect(address: &Path) -> io::Result<Box<dyn Duplex>> {
        let stream = tokio::net::UnixStream::connect(address).await?;
        if !ours(&stream)? {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "another user serves this socket"));
        }
        Ok(Box::new(stream))
    }

    /// Remove each socket in `dir` that nobody serves and that was never
    /// published: what a process that died in its start left.
    pub fn sweep(dir: &Path) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let aside = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.len() == 8 && e.bytes().all(|b| b.is_ascii_hexdigit()));
            let socket = entry.file_type().is_ok_and(|t| t.is_socket());
            if aside && socket && std::os::unix::net::UnixStream::connect(&path).is_err() {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

#[cfg(unix)]
pub use unix::sweep;

#[cfg(not(unix))]
pub fn sweep(_: &Path) {}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::mux::win_pipe::{self, Listener};

    pub struct Door {
        listener: Option<Listener>,
        name: String,
    }

    impl Door {
        /// The pipe is made by `publish`: an instance of the name takes
        /// clients from its first moment.
        pub fn make(address: &Path) -> io::Result<Door> {
            Ok(Door { listener: None, name: address.to_string_lossy().into_owned() })
        }

        /// An instance of the name, beside those of a process that is being
        /// replaced; that these are this user's is checked first.
        pub fn publish(&mut self, _: &Path) -> io::Result<()> {
            self.listener = Some(Listener::beside(&self.name)?);
            Ok(())
        }

        pub fn intact(&self) -> bool {
            self.listener.is_some()
        }

        /// Another process has the name: no instance is made any more. Both
        /// have instances of one name until then, and Windows gives a client
        /// to either.
        pub fn last_clients(&mut self) {
            if let Some(listener) = &mut self.listener {
                listener.last_clients();
            }
        }

        pub async fn accept(&mut self) -> io::Result<Box<dyn Duplex>> {
            match &mut self.listener {
                Some(listener) => Ok(Box::new(listener.accept(&mut |_| {}).await?)),
                None => std::future::pending().await,
            }
        }
    }

    pub async fn connect(address: &Path) -> io::Result<Box<dyn Duplex>> {
        Ok(Box::new(win_pipe::connect(&address.to_string_lossy()).await?))
    }
}

#[cfg(not(any(unix, windows)))]
mod none {
    use super::*;

    pub struct Door;

    fn no<T>() -> io::Result<T> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "this system has neither a Unix socket nor a named pipe"))
    }

    impl Door {
        pub fn make(_: &Path) -> io::Result<Door> {
            no()
        }
        pub fn publish(&mut self, _: &Path) -> io::Result<()> {
            no()
        }
        pub fn intact(&self) -> bool {
            false
        }
        pub fn last_clients(&mut self) {}
        pub async fn accept(&mut self) -> io::Result<Box<dyn Duplex>> {
            no()
        }
    }

    pub async fn connect(_: &Path) -> io::Result<Box<dyn Duplex>> {
        no()
    }
}
#[cfg(not(any(unix, windows)))]
pub use none::{connect, Door};
