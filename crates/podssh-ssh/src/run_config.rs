//! russh's configuration of a client for one hop: the lists of ssh_config's
//! keywords (T-505), the host-key algorithms that the known_hosts files and
//! `@cert-authority` lines ask for first, the compression of `-C`, the
//! keepalive and the window (out of `run.rs`, at its 500 lines).

use std::borrow::Cow;

use russh::client::Config;
use russh::keys::{Algorithm, HashAlg};
use russh::{Preferred, SshId};

use super::{MAX_CHANNELS, WINDOW};
use crate::hostkey::Policy;
use crate::known_hosts;
use crate::options::Options;

pub(super) fn client_config(opts: &Options, policy: &Policy) -> Config {
    let mut preferred = crate::algorithms::preferred();
    // The lists that the keywords gave, in place of russh's (T-505).
    crate::algorithms::restrict(&mut preferred, &opts.algorithms);
    // Host-key algorithms already recorded for this host go first, as in
    // OpenSSH, so a host known by its RSA key is not asked for an unknown
    // Ed25519 one. An RSA key is asked for with SHA-2 signatures, never SHA-1.
    // Within a list that HostKeyAlgorithms gave too, of each form: a key
    // that podssh knows is never passed over for one that it does not.
    let mut order: Vec<Algorithm> = Vec::new();
    for algorithm in known_hosts::algorithms(policy.entries(&policy.name)) {
        let wanted = match algorithm {
            Algorithm::Rsa { .. } => {
                vec![Algorithm::Rsa { hash: Some(HashAlg::Sha512) }, Algorithm::Rsa { hash: Some(HashAlg::Sha256) }]
            }
            other => vec![other],
        };
        for a in wanted {
            if preferred.key.contains(&a) && !order.contains(&a) {
                order.push(a);
            }
        }
    }
    if !order.is_empty() {
        for a in preferred.key.iter() {
            if !order.contains(a) {
                order.push(a.clone());
            }
        }
        preferred.key = Cow::Owned(order);
    }
    // A host that a `@cert-authority` line names is asked for a certificate
    // first, of each algorithm it may sign with but SHA-1 RSA (T-027); of
    // those that HostKeyAlgorithms names, when it gave a list (T-505).
    if crate::hostcert::trusted_with(|name| policy.entries(name), &policy.name) {
        let certs: Vec<Algorithm> = match &opts.algorithms.host_key {
            Some(list) => crate::algorithms::certificates(list),
            None => preferred
                .key
                .iter()
                .filter(|a| !matches!(a, Algorithm::Rsa { hash: None } | Algorithm::Dsa | Algorithm::Other(_)))
                .cloned()
                .collect(),
        };
        preferred.host_key_certificates = Cow::Owned(certs);
    }
    let first_kex_follows = guess(&mut preferred, opts, &policy.name);
    if opts.compression {
        preferred.compression =
            Cow::Owned(vec![russh::compression::ZLIB_LEGACY, russh::compression::ZLIB, russh::compression::NONE]);
    }
    Config {
        // RFC 4253, section 4.2: no `-` in the software version, as in `1.0.0-beta.1`.
        client_id: SshId::Standard(format!("SSH-2.0-podssh_{}", env!("CARGO_PKG_VERSION").replace('-', "_")).into()),
        keepalive_interval: opts.keepalive_interval,
        keepalive_max: opts.keepalive_max,
        inactivity_timeout: None,
        window_size: WINDOW,
        max_channels: MAX_CHANNELS,
        // The server's messages to podssh are no larger (T-670), so a window
        // held to a slow path's round trip carries a few of them.
        maximum_packet_size: crate::pace::PACKET,
        nodelay: true,
        preferred,
        first_kex_follows,
        ..Config::default()
    }
}

/// Whether the KEXINIT goes with the identification and the first packet of
/// the first key exchange behind it, as a guess (T-752): only where `name`'s
/// last KEXINIT named first a key exchange of the client's lists, which goes
/// first then unless KexAlgorithms gave the order, and the host key
/// algorithm that is the client's first; never when a certificate is asked
/// for first. sntrup761 by the name without a domain stays in its place: a
/// server that names it so first (OpenSSH 9.9) has ML-KEM too, which goes
/// before it. The older name is of servers that have no ML-KEM.
fn guess(preferred: &mut Preferred, opts: &Options, name: &str) -> bool {
    let last = crate::kex_first::last(&crate::kex_first::host_id(name));
    last.is_some_and(|(kex, key)| follow(preferred, opts.algorithms.kex.is_some(), &kex, &key))
}

/// [`guess`] for a host that named `kex` and `key` first; `given` where
/// KexAlgorithms gave the order. What was remembered moves a name of the
/// list to its front at most: it never adds one or takes one away.
pub(super) fn follow(preferred: &mut Preferred, given: bool, kex: &str, key: &str) -> bool {
    let Ok(kex) = russh::kex::Name::try_from(kex) else { return false };
    let first = kex != russh::kex::SNTRUP761X25519_SHA512;
    if first && !given && preferred.kex.contains(&kex) {
        let mut order = vec![kex];
        order.extend(preferred.kex.iter().filter(|k| **k != kex).cloned());
        preferred.kex = Cow::Owned(order);
    }
    preferred.host_key_certificates.is_empty()
        && preferred.kex.first() == Some(&kex)
        && preferred.key.first().is_some_and(|first| first.as_str() == key)
}
