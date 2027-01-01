//! The first key of a run and, for a strict keyed master, the records
//! against which that key must authenticate.
use std::sync::{Arc, Mutex};

use russh::keys::ssh_key::PublicKey;
use sha2::{Digest, Sha256};

use super::command::Program;
use super::Policy;
use crate::known_hosts::{self, Entry, Lookup, Unreadable};
use crate::options::Options;

/// The destination's host key for one run of podssh, so that each new
/// connection of the run (a copy that continues after a drop) meets the key
/// of the first or fails: `known_hosts` alone takes any key that it lists.
#[derive(Debug, Clone, Default)]
pub struct Pin {
    first: Arc<Mutex<Option<String>>>,
    snapshot: Option<Arc<Snapshot>>,
}

impl Pin {
    /// Keep `fingerprint` when nothing is kept yet; else it must be the kept
    /// one.
    pub fn admit(&self, fingerprint: &str) -> Result<(), String> {
        let mut kept = self.first.lock().unwrap_or_else(|e| e.into_inner());
        match kept.as_deref() {
            None => {
                *kept = Some(fingerprint.to_string());
                Ok(())
            }
            Some(first) if first == fingerprint => Ok(()),
            Some(first) => Err(format!(
                "the host key changed during this run: {first} at the first connection, {fingerprint} now. \
                 Refusing to connect."
            )),
        }
    }
}

/// Keep just the matching records, never an unbounded copy of every file.
/// The portless fallback and the CA checks must see the same bytes too.
#[derive(Debug)]
struct Snapshot {
    name: String,
    entries: Vec<Entry>,
    bare: Vec<Entry>,
}

impl Pin {
    /// Bind the destination's strict host-key check to the very bytes
    /// digested for a repeated mux start. Missing and empty files differ.
    pub fn snapshot(opts: &mut Options) -> Result<[u8; 32], String> {
        let name = crate::run::hop_key_name(&opts.destination, true, opts);
        let mut entries = Vec::new();
        let mut bare = Vec::new();
        let mut hash = Sha256::new();
        for path in opts.user_known_hosts.iter().chain(&opts.global_known_hosts) {
            match known_hosts::read_file(path).map_err(|why| format!("{}: {why}", path.display()))? {
                Some(raw) => {
                    hash.update([1]);
                    hash.update(Sha256::digest(&raw));
                    entries.extend(known_hosts::parse_entries(path, &raw, &name));
                    if let Some(host) = known_hosts::without_port(&name) {
                        bare.extend(known_hosts::parse_entries(path, &raw, host));
                    }
                }
                None => hash.update([0]),
            }
        }
        let pin = opts.host_key_pin.get_or_insert_with(Self::default);
        pin.snapshot = Some(Arc::new(Snapshot { name, entries, bare }));
        Ok(hash.finalize().into())
    }
}

impl Policy {
    /// The policy of one login, by the options of its hop.
    pub(crate) fn of(name: String, is_destination: bool, opts: &crate::options::Options) -> Policy {
        Policy {
            name,
            strict: opts.strict_host_key_checking,
            user_files: opts.user_known_hosts.clone(),
            no_user_file: opts.no_user_known_hosts,
            global_files: opts.global_known_hosts.clone(),
            batch_mode: opts.batch_mode,
            pin: if is_destination { opts.host_key_pin.clone() } else { None },
            fingerprints: opts.host_key_fingerprints.clone(),
            // A jump hop is reached over the same road as the first hop.
            direct_road: opts.direct_road,
            program: Program::of(opts),
        }
    }

    /// The entries of `name`: of the files, or of the snapshot in their place,
    /// then of the program, as OpenSSH puts them.
    fn scan(&self, name: &str) -> (Vec<Entry>, Vec<Unreadable>) {
        let (mut entries, unreadable) = self.recorded(name);
        entries.extend_from_slice(self.told_of(name));
        (entries, unreadable)
    }

    fn recorded(&self, name: &str) -> (Vec<Entry>, Vec<Unreadable>) {
        if let Some(snapshot) = self.pin.as_ref().and_then(|p| p.snapshot.as_ref()) {
            let entries = if name == snapshot.name {
                snapshot.entries.clone()
            } else if known_hosts::without_port(&snapshot.name) == Some(name) {
                snapshot.bare.clone()
            } else {
                Vec::new()
            };
            return (entries, Vec::new());
        }
        let files: Vec<_> = self.user_files.iter().chain(&self.global_files).cloned().collect();
        known_hosts::scan(&files, name)
    }

    pub(crate) fn entries(&self, name: &str) -> Vec<Entry> {
        self.scan(name).0
    }

    pub(super) fn lookup(&self, name: &str, key: &PublicKey) -> (Lookup, Vec<Unreadable>) {
        let (entries, unreadable) = self.scan(name);
        (known_hosts::judge(&entries, key), unreadable)
    }
}
