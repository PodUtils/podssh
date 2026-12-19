//! A live keyed master identifies its authenticated destination to each client.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::relay_settings::Refusal;
use crate::ssh::resolve::{Resolved, Transport};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Binding {
    key: String,
    alias: String,
    host: String,
    user: String,
    port: u16,
    trust: [u8; 32],
}

impl Binding {
    pub(crate) fn new(key: &str, resolved: &Resolved) -> Result<Self, Refusal> {
        let opts = &resolved.options;
        let exec = match &resolved.transport {
            Transport::Exec(argv) => Some(argv),
            _ => None,
        };
        // Hash the admitted trust sources and the chosen road. Expose neither
        // a local helper's arguments nor the contents of known_hosts in a hello.
        let mut hash = Sha256::new();
        let strict = opts.strict_host_key_checking == podssh_ssh::StrictHostKeyChecking::Yes;
        let policy = (
            opts.strict_host_key_checking as u8,
            opts.destination.tls,
            opts.direct_road,
            &exec,
            &opts.host_key_alias,
            &opts.host_key_fingerprints,
            &opts.user_known_hosts,
            &opts.global_known_hosts,
        );
        hash.update(serde_json::to_vec(&policy).map_err(|_| Refusal::config("cannot encode the mux trust settings"))?);
        if strict {
            for pin in opts.user_known_hosts.iter().chain(&opts.global_known_hosts) {
                // Use the SSH reader's device, file type and size checks here too.
                match podssh_ssh::known_hosts::read_file(pin) {
                    Ok(Some(contents)) => {
                        hash.update([1]);
                        hash.update(Sha256::digest(contents));
                    }
                    Ok(None) => hash.update([0]),
                    Err(why) => return Err(Refusal::config(format!("{}: {why}", pin.display()))),
                }
            }
        }
        Ok(Self {
            key: key.to_owned(),
            alias: resolved.shown.host.clone(),
            host: opts.destination.host.clone(),
            user: opts.user.clone(),
            port: opts.destination.port,
            trust: hash.finalize().into(),
        })
    }

    /// A bare alias inherits the login and port of this particular master.
    /// An explicit login or port must agree. Only the alias admitted at
    /// startup and its resolved host are names for the destination.
    pub(super) fn admits(&self, key: &str, destination: &str) -> bool {
        if key != self.key {
            return false;
        }
        let (user, address) = destination.rsplit_once('@').map_or((None, destination), |(u, h)| (Some(u), h));
        if user.is_some_and(|u| u != self.user) {
            return false;
        }
        [&self.alias, &self.host].into_iter().any(|host| {
            let with_port =
                if host.contains(':') { format!("[{host}]:{}", self.port) } else { format!("{host}:{}", self.port) };
            address == host || address == with_port
        })
    }
}

pub(super) const MISMATCH: &str = "the mux handle and destination do not match the running master";

pub(super) fn refusal(err: &mut dyn std::io::Write) -> i32 {
    let _ = writeln!(err, "podssh mux: {MISMATCH}");
    podssh_ssh::EXIT_FAILURE
}
