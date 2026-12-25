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
//! `ssh://u@h:2222` and `u@h` have two masters. On Unix `KEY.host` beside
//! the socket keeps the host as `start` named it, for `list` (T-1114).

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

/// Whether `word` is a key as [`key`] makes them: a client may name a mux
/// by the key that a socket's name shows.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn is_key(word: &str) -> bool {
    let Some((kept, sum)) = word.rsplit_once('+') else { return false };
    kept.len() <= KEPT
        && kept.bytes().all(plain)
        && !kept.starts_with(['.', '-'])
        && sum.len() == 16
        && sum.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// The host that a file beside a socket of `key` names, when it is one
/// line whose key is `key`; else none, and the key stands for it.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn host_in(text: &str, key_of: &str) -> Option<String> {
    let host = text.strip_suffix('\n').unwrap_or(text);
    let fits = !host.is_empty() && !host.chars().any(char::is_control) && key(host) == key_of;
    fits.then(|| host.to_string())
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
        let mut dirs: Vec<PathBuf> =
            podssh_relay::cache::candidate_dirs().into_iter().map(|dir| dir.join(DIR)).collect();
        // Last, a short place of this user's: where each other one is too
        // long for a socket's address (macOS's TMPDIR, a deep home), the
        // address still fits. `private_dir` refuses it unless it is this
        // user's own, mode 0700. Only where the cache's places are on.
        let short = short_dir(DIR);
        if !dirs.is_empty() && !dirs.contains(&short) {
            dirs.push(short);
        }
        dirs
    }

    /// `/tmp/podssh-UID/NAME`: a socket's directory whose path stays short.
    pub fn short_dir(name: &str) -> PathBuf {
        // SAFETY: geteuid reads the process's own id and cannot fail.
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/tmp/podssh-{uid}")).join(name)
    }

    /// The most that a file of a host may hold: a host is a line.
    const HOST_MOST: u64 = 4096;

    fn file(dir: &Path, key: &str) -> PathBuf {
        dir.join(format!("{key}.sock"))
    }

    /// The file beside a socket that keeps its host's words.
    fn host_file(socket: &Path) -> PathBuf {
        socket.with_extension("host")
    }

    /// The socket of `host`'s master, as a client finds it: the first
    /// directory that holds its file. A key that `list` or a socket's name
    /// shows names its mux too.
    pub fn find(host: &str) -> Option<PathBuf> {
        let key = super::key(host);
        let mut keys = vec![key.clone()];
        if key != host && super::is_key(host) {
            keys.push(host.to_string());
        }
        let dirs = dirs();
        keys.iter().find_map(|key| dirs.iter().map(|dir| file(dir, key)).find(|path| path.symlink_metadata().is_ok()))
    }

    /// Keep `host` beside its master's socket, mode 0600, by a new file and
    /// a rename, so that `list` names it as `start` did. A file that cannot
    /// be written leaves `list` the key: the line says why.
    pub fn keep_host(socket: &Path, host: &str) -> Result<(), String> {
        let path = host_file(socket);
        podssh_relay::cache::replace_private(&path, format!("{host}\n").as_bytes(), 0o600, false)
            .map(|_| ())
            .map_err(|e| format!("{}: {}", path.display(), podssh_ws::text::said(&e)))
    }

    /// Remove the host's file of a socket that its master no longer serves.
    pub fn forget_host(socket: &Path) {
        let _ = std::fs::remove_file(host_file(socket));
        let _ = std::fs::remove_file(flags_file(socket));
    }

    /// Remove a dead master's socket and the files beside it; whether the
    /// socket is gone. A path that is no socket is left.
    pub fn forget(socket: &Path) -> bool {
        use std::os::unix::fs::FileTypeExt;
        let is_socket = socket.symlink_metadata().is_ok_and(|m| m.file_type().is_socket());
        let gone = is_socket && std::fs::remove_file(socket).is_ok();
        if gone {
            forget_host(socket);
        }
        gone
    }

    /// The file beside a socket that keeps the node's flags of its start
    /// (T-1156).
    fn flags_file(socket: &Path) -> PathBuf {
        socket.with_extension("flags")
    }

    /// Keep the node's flags of a start beside its socket, mode 0600; the
    /// same way as the host, and with the same line when it cannot.
    pub fn keep_flags(socket: &Path, line: &str) -> Result<(), String> {
        let path = flags_file(socket);
        podssh_relay::cache::replace_private(&path, line.as_bytes(), 0o600, false)
            .map(|_| ())
            .map_err(|e| format!("{}: {}", path.display(), podssh_ws::text::said(&e)))
    }

    /// The flags that the master at `socket` took, as its file keeps them;
    /// none where it keeps none or the file is unreadable.
    pub fn flags_of(socket: &Path) -> Option<String> {
        podssh_relay::cache::read_private_up_to(&flags_file(socket), HOST_MOST).ok()
    }

    /// The host of the socket of `key`, as its file keeps it; else the key.
    fn host_of(socket: &Path, key: &str) -> String {
        let read = podssh_relay::cache::read_private_up_to(&host_file(socket), HOST_MOST).ok();
        read.and_then(|text| super::host_in(&text, key)).unwrap_or_else(|| key.to_string())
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

    /// A master's socket: its host (else its key) and its path.
    pub type Socket = (String, PathBuf);
    /// A directory that could not be read, and why.
    pub type Unread = (String, String);

    /// Each master's socket of the cache's directories: its host as `start`
    /// named it (else its key) and its path, once each key, sorted; and each
    /// directory that could not be read, with why. A directory that is not
    /// there holds none. A host's file with no socket beside it is removed.
    pub fn all() -> (Vec<Socket>, Vec<Unread>) {
        let (mut found, mut unreadable): (Vec<Socket>, Vec<Unread>) = (Vec::new(), Vec::new());
        // The keys taken: a client takes the first directory's.
        let mut seen: Vec<String> = Vec::new();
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
                if let Some(key) = name.strip_suffix(".host").or_else(|| name.strip_suffix(".flags")) {
                    if file(&dir, key).symlink_metadata().is_err() {
                        let _ = std::fs::remove_file(entry.path());
                    }
                    continue;
                }
                let Some(key) = name.strip_suffix(".sock") else { continue };
                if !seen.iter().any(|k| k == key) {
                    seen.push(key.to_string());
                    found.push((host_of(&entry.path(), key), entry.path()));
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

    /// A key with a digest names its mux, as `list` and a socket's name
    /// show it; a host's file is taken only when it names its own key.
    #[test]
    fn a_key_names_its_mux_and_a_host_file_names_its_key() {
        let long = "h".repeat(KEY_MOST + 1);
        for (word, is) in [
            (key("ssh://u@h:2222"), true),
            (key(&long), true),
            ("example.org".to_string(), false),
            ("a+0123".to_string(), false),
            ("a+0123456789ABCDEF".to_string(), false),
            ("../x+0123456789abcdef".to_string(), false),
            ("-x+0123456789abcdef".to_string(), false),
        ] {
            assert_eq!(is_key(&word), is, "{word}");
        }
        for (text, of, host) in [
            ("ssh://u@h:2222\n", "ssh://u@h:2222", Some("ssh://u@h:2222")),
            ("example.org\n", "example.org", Some("example.org")),
            ("example.org", "example.org", Some("example.org")),
            // Another host's words, an empty file, a second line, a control byte.
            ("other.org\n", "example.org", None),
            ("", "", None),
            ("u@h\nu@h\n", "u@h", None),
            ("u@h\u{1b}", "u@h", None),
        ] {
            assert_eq!(host_in(text, &key(of)).as_deref(), host, "{text:?}");
        }
    }

    /// A file that is no socket stays, with the files beside it (T-1225).
    /// The case of a dead master's socket is the live check of T-1225: a
    /// test here may bind no listener (`scripts/check-repo.py`, check 6).
    #[cfg(unix)]
    #[test]
    fn a_plain_file_in_a_sockets_place_is_not_forgotten() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("podssh-mux-forget-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("p.sock");
        std::fs::write(&plain, "x").unwrap();
        std::fs::write(plain.with_extension("host"), "x\n").unwrap();
        assert!(!forget(&plain));
        assert!(plain.exists() && plain.with_extension("host").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
