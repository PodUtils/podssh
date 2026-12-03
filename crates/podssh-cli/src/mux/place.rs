//! Where the mux of a host listens (T-1082). On Unix: `KEY.sock` in the
//! directory `mux` of the first directory of the cache that podssh can make
//! private (mode 0700), as the sockets of `podssh session` are kept; a client
//! looks for KEY in each directory of the cache, in its order. On Windows: the
//! named pipe `\\.\pipe\podssh-mux-USER-KEY`, USER a digest of this user's
//! SID, so that two users' pipes of one host have two names; the pipe's
//! access list and the check of each end keep another user out.
//!
//! KEY is the host as the command line names it, when that is a plain name
//! (letters, digits, `.`, `_`, `-` and `@`, 64 at most, not first a `.` or a
//! `-`); else its plain part, cut to 32, and a digest of the whole, so that
//! `ssh://u@h:2222` and `u@h` have two masters.

/// The longest key that is the host itself.
pub const KEY_MOST: usize = 64;
/// The plain part of a key with a digest.
const KEPT: usize = 32;

/// FNV-1a of 64 bits: a short name for bytes that are no plain name. A
/// collision would only share a name, which the ends check anyway.
pub fn digest(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn plain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'@')
}

/// The key of `host`: the host, or its plain part and a digest.
pub fn key(host: &str) -> String {
    let bytes = host.as_bytes();
    let fits = !bytes.is_empty()
        && bytes.len() <= KEY_MOST
        && bytes.iter().all(|&b| plain(b))
        && !host.starts_with('.')
        && !host.starts_with('-');
    if fits {
        return host.to_string();
    }
    let kept: String = bytes.iter().take(KEPT).map(|&b| if plain(b) { char::from(b) } else { '_' }).collect();
    // A first `.` or `-` would hide the file, or read as a flag.
    let kept = kept.trim_start_matches(['.', '-']);
    format!("{kept}+{:016x}", digest(bytes))
}

#[cfg(unix)]
pub use unix::*;

#[cfg(unix)]
mod unix {
    use std::path::{Path, PathBuf};

    use crate::relay_settings::Refusal;

    /// The directory of the masters, in each directory of the cache.
    const DIR: &str = "mux";

    fn dirs() -> Vec<PathBuf> {
        podssh_relay::cache::candidate_dirs().into_iter().map(|dir| dir.join(DIR)).collect()
    }

    fn file(dir: &Path, key: &str) -> PathBuf {
        dir.join(format!("{key}.sock"))
    }

    /// The socket of `host`'s master, as a client finds it: the first
    /// directory that holds its file.
    pub fn find(host: &str) -> Option<PathBuf> {
        let key = super::key(host);
        dirs().iter().map(|dir| file(dir, &key)).find(|path| path.symlink_metadata().is_ok())
    }

    /// Where a new master of `host` listens: the first directory that podssh
    /// can make private and whose path fits the address of a socket.
    pub fn new(host: &str) -> Result<PathBuf, Refusal> {
        let dirs = dirs();
        if dirs.is_empty() {
            return Err(Refusal::config(format!(
                "{} is none, so podssh keeps no file between runs, and a mux has no place for its socket",
                podssh_relay::cache::DIR_ENV
            )));
        }
        let key = super::key(host);
        let mut why = Vec::new();
        for dir in &dirs {
            let path = file(dir, &key);
            // The address holds the path and its NUL.
            if path.as_os_str().len() >= crate::pipe::unix::SUN_PATH {
                why.push(format!("{}: too long for the address of a socket", path.display()));
                continue;
            }
            match podssh_relay::cache::private_dir(dir) {
                Ok(()) => return Ok(path),
                Err(e) => why.push(format!("{}: {}", dir.display(), podssh_ws::text::said(&e))),
            }
        }
        Err(Refusal::config(format!("no directory takes the mux's socket: {}", why.join("; "))))
    }

    /// A master's socket: its key and its path.
    pub type Socket = (String, PathBuf);
    /// A directory that could not be read, and why.
    pub type Unread = (String, String);

    /// Each master's socket of the cache's directories: its key and its
    /// path, once each key, sorted; and each directory that could not be
    /// read, with why. A directory that is not there holds none.
    pub fn all() -> (Vec<Socket>, Vec<Unread>) {
        let (mut found, mut unreadable): (Vec<Socket>, Vec<Unread>) = (Vec::new(), Vec::new());
        for dir in dirs() {
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    unreadable.push((dir.display().to_string(), podssh_ws::text::said(&e)));
                    continue;
                }
            };
            for entry in entries.flatten() {
                let Ok(name) = entry.file_name().into_string() else { continue };
                let Some(key) = name.strip_suffix(".sock") else { continue };
                if !found.iter().any(|(k, _)| k == key) {
                    found.push((key.to_string(), entry.path()));
                }
            }
        }
        found.sort();
        (found, unreadable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain host is its own key; another gets a plain part and a digest,
    /// so two hosts that differ in a byte that is not plain get two keys.
    #[test]
    fn a_key_is_the_host_or_its_plain_part_and_a_digest() {
        for host in ["example.org", "podtest@127.0.0.1", "web-1", "a_b"] {
            assert_eq!(key(host), host);
        }
        for (host, start) in [
            ("ssh://u@h:2222", "ssh___u@h_2222+"),
            ("[::1]:22", "___1__22+"),
            ("-oProxyCommand=x", "oProxyCommand_x+"),
            ("..", "+"),
            ("", "+"),
        ] {
            let k = key(host);
            assert!(k.starts_with(start), "{host}: {k}");
            assert!(k.bytes().all(|b| plain(b) || b == b'+'), "{host}: {k}");
            assert!(!k.starts_with(['.', '-']), "{host}: {k}");
        }
        assert_ne!(key("u@h:22"), key("u@h:23"));
        assert_ne!(key("a:b"), key("a_b"));
        let long = "h".repeat(KEY_MOST + 1);
        assert_eq!(key(&long).len(), KEPT + 1 + 16);
    }
}
