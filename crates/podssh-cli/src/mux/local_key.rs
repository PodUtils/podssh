//! The key of the SSH server that a mux of the engine is on its local stream
//! (#459), and the known_hosts file that pins it for stock `ssh`. Both stand
//! in the directory of the sockets and the locks, which this user alone can
//! enter: one key for each installation, made once.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use podssh_ssh::keygen::{generate, KeyKind};
use podssh_ssh::russh::keys::PrivateKey;
use podssh_ssh::warm::host_block::known_hosts_line;
use podssh_ws::text::said;

use super::local::{self, Site};
use super::place;

/// The name of the key in the known_hosts file.
pub(super) const ALIAS: &str = "podssh-mux";
const KEY: &str = "ssh_host_key";
const KNOWN: &str = "known_hosts";

/// Where the key of the muxes of `site` is: beside the locks. `host` is any
/// one of them.
pub(super) fn directory(site: &Site, host: &str) -> Result<PathBuf, String> {
    let lock = local::turn_place(site, &place::key(host))?;
    lock.parent().map(PathBuf::from).ok_or_else(|| format!("{} is in no directory", lock.display()))
}

/// The known_hosts file in `dir`.
pub(super) fn known_hosts(dir: &Path) -> PathBuf {
    dir.join(KNOWN)
}

/// The key of `dir`, made where there is none, with its known_hosts beside
/// it; else the line that says why there is none.
pub(super) fn keep(dir: &Path) -> Result<PrivateKey, String> {
    let path = dir.join(KEY);
    if path.symlink_metadata().is_err() {
        make(dir, &path)?;
    }
    let text = zeroize::Zeroizing::new(podssh_relay::cache::read_private(&path)?);
    let key = podssh_ssh::key_file::decode(&text, None)
        .map_err(|e| format!("{} is not a private key: {}", path.display(), said(&e)))?;
    let line = known_hosts_line(ALIAS, key.public_key())?;
    let known = known_hosts(dir);
    if std::fs::read_to_string(&known).ok().as_deref() != Some(&*line) {
        podssh_relay::cache::replace_private(&known, line.as_bytes(), 0o600, false)
            .map_err(|e| format!("{}: {}", known.display(), said(&e)))?;
    }
    Ok(key)
}

/// A new key at `path`, whole from its first moment there. Two muxes that
/// start at once make one each, and the second finds the first's in place.
fn make(dir: &Path, path: &Path) -> Result<(), String> {
    let key = generate(KeyKind::Ed25519, ALIAS)?;
    let text = key.to_openssh(Default::default()).map_err(|e| format!("the local host key: {}", said(&e)))?;
    let new = dir.join(format!(".{KEY}.{:016x}", rand::random::<u64>()));
    let made = podssh_relay::cache::create_new_private(&new).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        match std::fs::hard_link(&new, path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
            // A file system with no links: the last rename wins, and each
            // mux reads the file after it.
            Err(_) if path.symlink_metadata().is_err() => std::fs::rename(&new, path),
            linked => linked,
        }
    });
    let _ = std::fs::remove_file(&new);
    made.map_err(|e| format!("{}: {}", path.display(), said(&e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muxes_that_start_at_once_have_one_key_and_its_known_hosts() {
        let dir = std::env::temp_dir().join(format!("podssh-mux-key-{:016x}", rand::random::<u64>()));
        podssh_relay::cache::private_dir(&dir).unwrap();
        let keys: Vec<PrivateKey> = std::thread::scope(|scope| {
            let runs: Vec<_> = (0..8).map(|_| scope.spawn(|| keep(&dir).unwrap())).collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        assert!(keys.iter().all(|key| key.public_key() == keys[0].public_key()), "one key for all");
        let line = known_hosts_line(ALIAS, keys[0].public_key()).unwrap();
        assert_eq!(std::fs::read_to_string(known_hosts(&dir)).unwrap(), line);
        // A file that somebody changed is put right; a key that is none says so.
        std::fs::write(known_hosts(&dir), "x").unwrap();
        keep(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(known_hosts(&dir)).unwrap(), line);
        std::fs::write(dir.join(KEY), "x").unwrap();
        assert!(keep(&dir).unwrap_err().contains("is not a private key"));
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names.len(), 2, "nothing else is left: {names:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
