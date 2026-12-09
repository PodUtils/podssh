//! The name that `podssh up` takes when it is given none (T-1181): the
//! member of the net held here whose key is one of this host's node keys.
//! `serve NAME` keeps its key in `node-NAME.key`, so a key found under
//! `node-LABEL.key` that the document names for LABEL is this host's name.
//! No key is made here: a host with no key says how to get one.

use std::path::PathBuf;

use podssh_relay::identity::{file, KeyName, PublicKey};

use crate::net::store;
use crate::relay_settings::Refusal;

/// The most key files read: a cache holds a few, never thousands.
const MOST: usize = 64;

/// A node key kept on this host, as the label of its file and the key.
pub(crate) type Kept = (String, PublicKey);

/// The node keys in `dirs`, `node-LABEL.key` each, sorted by label; a file
/// that cannot be read is no key of ours and is skipped.
pub(crate) fn kept_in(dirs: &[PathBuf]) -> Vec<Kept> {
    let mut found: Vec<Kept> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten().take(MOST * 16) {
            let name = entry.file_name();
            let Some(label) = name.to_str().and_then(|n| n.strip_prefix("node-")?.strip_suffix(".key")) else {
                continue;
            };
            // The first directory that has a label wins, as a key is read.
            if label.is_empty() || found.iter().any(|(l, _)| l == label) || found.len() >= MOST {
                continue;
            }
            if let Ok(Some(identity)) = file::existing(&file::Place::File(entry.path())) {
                found.push((label.to_string(), identity.public()));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The one name of `members` (name and key) that one of `kept` stands for;
/// else the one line that says why not (64).
pub(crate) fn pick(net: &str, members: &[(String, KeyName)], kept: &[Kept]) -> Result<String, Refusal> {
    let named: Vec<&str> = members
        .iter()
        .filter(|(name, key)| kept.iter().any(|(label, mine)| label == name && key.matches(mine)))
        .map(|(name, _)| name.as_str())
        .collect();
    match (named.as_slice(), kept) {
        ([one], _) => Ok((*one).to_string()),
        ([], []) => Err(Refusal::usage(format!(
            "up with no NAME: this host has no node key yet; give NAME (podssh up NAME makes the key and shows it), \
             then the owner of the net {net} runs podssh net add NAME KEY"
        ))),
        ([], keys) => {
            let shown: Vec<String> = keys.iter().take(3).map(|(label, key)| format!("{label} {}", key.hex())).collect();
            Err(Refusal::usage(format!(
                "up with no NAME: no member of the net {net} has a key kept on this host (keys here: {}); give NAME, \
                 or the owner runs podssh net add NAME KEY with one of them",
                shown.join(", ")
            )))
        }
        (many, _) => Err(Refusal::usage(format!(
            "up with no NAME: this host's keys name {} members of the net {net} ({}); give NAME",
            many.len(),
            many.join(", ")
        ))),
    }
}

/// This host's name in the net held here, for a run with no NAME.
pub(crate) fn from_net() -> Result<String, Refusal> {
    let held =
        match store::held() {
            Ok(Some(held)) => held,
            Ok(None) => return Err(Refusal::usage(
                "up with no NAME reads this host's name from the net's document, and none is held here: give NAME, or \
                 take the owner's document first (podssh net join)",
            )),
            Err(why) => return Err(Refusal::usage(format!("up with no NAME: the net's document: {why}; give NAME"))),
        };
    let doc = &held.signed.doc;
    let members: Vec<(String, KeyName)> = doc.members.iter().map(|m| (m.name.clone(), m.key.clone())).collect();
    pick(&doc.name, &members, &kept_in(&podssh_relay::cache::read_dirs()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use podssh_relay::identity::Identity;

    fn key(seed: u8) -> PublicKey {
        Identity::from_seed(&[seed; 32]).public()
    }

    /// One rule: the member whose key is kept under its own name, and a
    /// line with the keys' hex where there is none.
    #[test]
    fn a_name_comes_from_the_key_kept_here() {
        let member = |name: &str, seed: u8| (name.to_string(), KeyName::Key(key(seed)));
        let members = vec![member("w1", 1), member("w2", 2)];
        let kept = |label: &str, seed: u8| (label.to_string(), key(seed));
        let hex9 = key(9).hex();
        let table: Vec<(Vec<Kept>, Result<&str, &str>)> = vec![
            (vec![kept("w2", 2)], Ok("w2")),
            (vec![kept("other", 9), kept("w1", 1)], Ok("w1")),
            (vec![], Err("no node key yet")),
            (vec![kept("w1", 9)], Err(hex9.as_str())),
            (vec![kept("other", 1)], Err("no member of the net home")),
            (vec![kept("w1", 1), kept("w2", 2)], Err("2 members")),
        ];
        for (keys, want) in table {
            match (pick("home", &members, &keys), want) {
                (Ok(got), Ok(name)) => assert_eq!(got, name),
                (Err(refusal), Err(says)) => {
                    assert_eq!(refusal.code, crate::exit_codes::EXIT_USAGE);
                    assert!(refusal.message.contains(says), "{says}: {}", refusal.message);
                    assert!(!refusal.message.contains('\n'));
                }
                (got, want) => panic!("{want:?}: {:?}", got.map_err(|r| r.message)),
            }
        }
    }

    /// Key files are found by their name, and a file that is no key or has
    /// another name is skipped.
    #[test]
    fn the_keys_of_a_directory_are_read_by_their_file_names() {
        let dir = std::env::temp_dir().join(format!("podssh-t1181-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let seed = [7u8; 32];
        let hex: String = seed.iter().map(|b| format!("{b:02x}")).collect();
        let write = |name: &str, body: &str| {
            let path = dir.join(name);
            std::fs::write(&path, body).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            }
        };
        write("node-w7.key", &format!("{hex}\n"));
        write("node-bad.key", "not a key\n");
        write("client.key", &format!("{hex}\n"));
        let kept = kept_in(std::slice::from_ref(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(kept, vec![("w7".to_string(), Identity::from_seed(&seed).public())]);
    }
}
