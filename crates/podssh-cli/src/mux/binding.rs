//! A live keyed master identifies its authenticated destination to each client.
use podssh_ssh::algorithms::Kind;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::frame::{self, Op, Why};
use crate::exitmap::sysexits::EX_USAGE;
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
    pub(crate) fn new(key: &str, resolved: &mut Resolved) -> Result<Self, Refusal> {
        let opts = &mut resolved.options;
        let exec = match &resolved.transport {
            Transport::Exec(program) => Some(&program.words),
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
            // Compare what the handshake permits, including defaults and the RSA floor.
            opts.algorithms.list(Kind::HostKey),
            opts.algorithms.list(Kind::CaSignature),
            opts.algorithms.rsa_floor(),
            &opts.host_key_fingerprints,
            &opts.user_known_hosts,
            &opts.global_known_hosts,
        );
        hash.update(serde_json::to_vec(&policy).map_err(|_| Refusal::config("cannot encode the mux trust settings"))?);
        if opts.methods.is_empty() {
            hash.update(b"destination none");
        }
        if opts.jump_options.first().is_some_and(|hop| hop.methods.is_empty()) {
            hash.update(b"first hop none");
        }
        if let Transport::Exec(program) = &resolved.transport {
            if !program.env.is_empty() || program.env_file.is_some() {
                hash.update(
                    serde_json::to_vec(&(&program.env, &program.env_file))
                        .map_err(|_| Refusal::config("cannot encode the dial environment"))?,
                );
            }
            for hop in &opts.jump_options {
                let dest = &hop.destination;
                let route = (&dest.host, dest.port, &hop.user, dest.tls, &hop.host_key_fingerprints);
                hash.update(serde_json::to_vec(&route).map_err(|_| Refusal::config("cannot encode the jump"))?);
            }
        }
        if let Some(command) = &opts.known_hosts_command {
            hash.update(command.given());
        }
        if strict {
            hash.update(podssh_ssh::hostkey::Pin::snapshot(opts).map_err(Refusal::config)?);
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
    pub(super) fn admits(&self, key: &str, destination: Option<&str>) -> bool {
        if key != self.key {
            return false;
        }
        let Some(destination) = destination else { return true };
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

#[cfg(unix)]
pub(super) fn refusal(err: &mut dyn std::io::Write) -> i32 {
    let _ = writeln!(err, "podssh mux: {MISMATCH}");
    podssh_ssh::EXIT_FAILURE
}

/// The version of a request that says for which mux it is.
const GUARDED: u64 = 2;

/// `op` for the engine that serves `key`, and that is logged in to
/// `destination` where one is named. `list` knows no key and gives none: the
/// engine then says who it is, and does nothing else.
pub(super) fn request(key: Option<&str>, destination: Option<&str>, op: &Op) -> Vec<u8> {
    json!({"schema": GUARDED, "key": key, "destination": destination, "request": frame::request_value(op)})
        .to_string()
        .into_bytes()
}

/// The op of a request to the engine of `host`, or the exit code and the
/// words of the refusal. It is judged before anything is done for it.
pub(super) fn opened(body: &[u8], host: &str, binding: Option<&Binding>) -> Result<Op, (i32, Why)> {
    let usage = |why: String| (EX_USAGE, Why::new(why, "usage", "usage"));
    let value: Option<Value> = serde_json::from_slice(body).ok();
    let guarded = value.as_ref().filter(|v| v["schema"] == GUARDED);
    let Some(guarded) = guarded else {
        // A client of version 1 names no mux, so it gets none that has a handle.
        return if binding.is_none() { frame::parse_request(body).map_err(usage) } else { Err(mismatch()) };
    };
    let op = frame::parse_request(guarded["request"].to_string().as_bytes());
    let admitted = match (guarded.get("key"), guarded.get("destination"), binding) {
        (Some(Value::Null), Some(Value::Null), _) => matches!(op, Ok(Op::Check | Op::Status)),
        (Some(Value::String(key)), Some(Value::Null), None) => key == host,
        (Some(Value::String(key)), Some(Value::Null), Some(b)) => key == host && b.admits(key, None),
        (Some(Value::String(key)), Some(Value::String(to)), Some(b)) => key == host && b.admits(key, Some(to)),
        _ => false,
    };
    if admitted {
        op.map_err(usage)
    } else {
        Err(mismatch())
    }
}

fn mismatch() -> (i32, Why) {
    (podssh_ssh::EXIT_FAILURE, Why::new(MISMATCH, "config_bad", "refused"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bound() -> Binding {
        Binding {
            key: "lease".into(),
            alias: "build".into(),
            host: "10.0.0.7".into(),
            user: "ann".into(),
            port: 2222,
            trust: [7; 32],
        }
    }

    /// Who gets what from an engine with a handle and from one without.
    #[test]
    fn a_request_reaches_only_the_mux_that_it_names() {
        let v1 = |op: &Op| frame::request(op);
        let to = |key: &str, dest: Option<&str>, op: &Op| request(Some(key), dest, op);
        let stop = Op::Stop;
        #[rustfmt::skip]
        let rows = [
            // (the request, taken with the handle, taken with none)
            (v1(&stop), false, true),
            (v1(&Op::Check), false, true),
            (to("lease", None, &stop), true, true),
            (to("LEASE", None, &stop), false, false),
            (to("other", None, &stop), false, false),
            (to("lease", Some("build"), &stop), true, false),
            (to("lease", Some("ann@build:2222"), &stop), true, false),
            (to("lease", Some("ann@10.0.0.7:2222"), &stop), true, false),
            (to("lease", Some("bob@build"), &stop), false, false),
            (to("lease", Some("build:22"), &stop), false, false),
            (to("lease", Some("BUILD"), &stop), false, false),
            (request(None, None, &Op::Check), true, true),
            (request(None, None, &stop), false, false),
            (request(None, Some("build"), &Op::Check), false, false),
            (json!({"schema": 2, "request": {"schema": 1, "op": "stop"}}).to_string().into_bytes(), false, false),
            (json!({"schema": 2, "key": "lease", "request": {"schema": 1, "op": "stop"}}).to_string().into_bytes(), false, false),
        ];
        let binding = bound();
        for (body, keyed, plain) in rows {
            let text = String::from_utf8_lossy(&body);
            for (binding, wanted) in [(Some(&binding), keyed), (None, plain)] {
                let got = opened(&body, "lease", binding);
                assert_eq!(got.is_ok(), wanted, "{text}, a handle: {}", binding.is_some());
                if let Err((code, why)) = got {
                    assert_eq!((code, why.text.as_str(), why.kind.as_str()), (255, MISMATCH, "refused"), "{text}");
                }
            }
        }
        for body in [&b"{"[..], br#"{"schema":3,"op":"stop"}"#] {
            assert_eq!(opened(body, "lease", None).unwrap_err().0, EX_USAGE);
        }
    }
}
