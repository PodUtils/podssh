//! Where a mux of the engine listens, and its two ends: byte streams between
//! programs of one user of this host. On Unix a socket, mode 0600 in a
//! directory of mode 0700 (`unix_sock.rs`); on Windows a named pipe whose
//! access list holds this user alone (`win_pipe.rs`). Each system gives the
//! same names: a [`Listener`], [`connect`], [`all`], [`key`] and
//! [`turn_place`]. Each end checks that the other runs as this user.
//!
//! **A home** ([`Home`]) is one installation: a directory, whose name goes
//! into the name of each socket and pipe, so that two homes never meet.

use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
pub(super) use super::unix_sock::{all, connect, key, place, turn_place, ClientStream, Listener};
#[cfg(windows)]
pub(super) use super::win_pipe::{all, connect, key, place, turn_place, ClientStream, Listener};

use super::place::digest;

/// The variable that names a home, as `--home` does.
pub(super) const HOME_ENV: &str = "PODSSH_MUX_HOME";
/// The directory of a home that holds what runs: sockets and locks.
const RUN: &str = "run";
/// Those of what its logins keep, and of the logs of its muxes.
const CACHE: &str = "cache";
const LOG: &str = "log";

/// Which muxes a command speaks of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Site {
    /// Those of this user with no home: the pipes of Windows.
    #[cfg_attr(unix, allow(dead_code))]
    Own,
    Home(Home),
}

/// An installation: its directory, by its real name, and a digest of that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Home {
    dir: PathBuf,
    tag: u64,
}

impl Home {
    /// The home at `dir`, which must be there.
    pub(super) fn find(dir: &Path) -> io::Result<Home> {
        let dir = std::fs::canonicalize(dir)?;
        if !dir.is_dir() {
            return Err(io::Error::new(io::ErrorKind::NotADirectory, "it is not a directory"));
        }
        let tag = digest(dir.as_os_str().as_encoded_bytes());
        Ok(Home { dir, tag })
    }

    /// The home at `dir`, made when it is missing, and closed to other users
    /// where the sockets and the locks are.
    pub(super) fn make(dir: &Path) -> io::Result<Home> {
        podssh_relay::cache::make_dirs(dir)?;
        let home = Home::find(dir)?;
        podssh_relay::cache::private_dir(&home.run())?;
        Ok(home)
    }

    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// The directory of the sockets and the locks.
    pub(super) fn run(&self) -> PathBuf {
        self.dir.join(RUN)
    }

    pub(super) fn cache(&self) -> PathBuf {
        self.dir.join(CACHE)
    }

    pub(super) fn log(&self) -> PathBuf {
        self.dir.join(LOG)
    }

    /// 16 hex digits that stand for this home in a name.
    pub(super) fn tag(&self) -> String {
        format!("{:016x}", self.tag)
    }
}

/// The error of a server that runs as somebody else.
pub(super) fn not_ours(place: &str, who: &str) -> io::Error {
    let why = format!("{place} is served by {who} of another user, which gets no command");
    io::Error::new(io::ErrorKind::PermissionDenied, why)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home has one name however it is written, and two homes have two; a
    /// home that is missing is an error to a client, and is made by a start.
    #[test]
    fn a_home_is_known_by_its_real_directory() {
        let base = std::env::temp_dir().join(format!("podssh-mux-home-{:016x}", rand::random::<u64>()));
        podssh_relay::cache::private_dir(&base).unwrap();
        let (one, two) = (base.join("one"), base.join("two"));
        assert_eq!(Home::find(&one).unwrap_err().kind(), io::ErrorKind::NotFound);
        let made = Home::make(&one).unwrap();
        assert!(made.run().is_dir());
        // Windows takes `two/..` away before it looks; Unix looks for `two`.
        let through_a_missing_one = Home::find(&base.join("two/../one")).ok();
        assert_eq!(through_a_missing_one, cfg!(windows).then(|| made.clone()));
        let other = Home::make(&two).unwrap();
        assert_eq!(Home::find(&two.join("..").join("one")).unwrap(), made);
        let site = |home: &Home| place(&Site::Home(home.clone()), "example.org").unwrap();
        assert_ne!(site(&made), site(&other), "two homes, one host");
        assert_eq!(site(&made), site(&Home::find(&one).unwrap()));
        let _ = std::fs::remove_dir_all(&base);
    }
}
