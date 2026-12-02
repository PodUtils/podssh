//! The host certificate of `podssh serve` (`--host-certificate FILE`,
//! T-1078): an OpenSSH certificate of the host key, signed by a CA that a
//! client names in a `@cert-authority` line of its `known_hosts`. russh
//! offers it beside the plain key to a client that asks for its algorithm,
//! and the key signs the exchange as before. It is checked at the start, so
//! that no client meets one that cannot hold: a host certificate of this
//! host key, signed with no SHA-1, whose CA's signature verifies, not
//! expired.

use russh::keys::ssh_key::certificate::CertType;
use russh::keys::{Algorithm, Certificate, HashAlg, PublicKey};

use crate::hostcert::stamp;

/// The most principals that serve's line names.
const SHOWN: usize = 8;

/// Why a certificate that its CA signed with `ssh-rsa` is refused, a user's
/// or a host's.
pub(super) const SHA1_CA: &str = "the CA signed the certificate with ssh-rsa, whose SHA-1 OpenSSH refuses since 8.2 \
     (CASignatureAlgorithms): sign it again with rsa-sha2-512, or with an Ed25519 CA";

/// Whether the CA signed `cert` with RSA and SHA-1 (`ssh-rsa`).
pub(super) fn signed_with_sha1(cert: &Certificate) -> bool {
    cert.signature().algorithm() == Algorithm::Rsa { hash: None }
}

/// The certificate of `text` for the host key `key` at `now` (seconds
/// since 1970), with a line for serve's log that names its CA, its names
/// and its end; Err is one line of why it cannot be offered.
pub fn host_certificate(text: &str, key: &PublicKey, now: u64) -> Result<(Certificate, String), String> {
    let text = text.trim();
    let cert = Certificate::from_openssh(text).map_err(|e| {
        if PublicKey::from_openssh(text).is_ok() {
            "a public key, not a certificate: sign the host key's .pub with ssh-keygen -s CA -h -n NAME (or podssh \
             keygen) and give the -cert.pub that it writes"
                .to_string()
        } else {
            format!("not an OpenSSH certificate ({})", podssh_ws::text::said(&e))
        }
    })?;
    if cert.cert_type() != CertType::Host {
        return Err("a user certificate, not a host certificate: sign the host key with -h".into());
    }
    if cert.public_key() != key.key_data() {
        return Err(format!(
            "the certificate of the key {}, not of the host key {}",
            cert.public_key().fingerprint(HashAlg::Sha256),
            key.fingerprint(HashAlg::Sha256)
        ));
    }
    if signed_with_sha1(&cert) {
        return Err(SHA1_CA.into());
    }
    if cert.verify_signature().is_err() {
        return Err("the CA's signature over the certificate does not verify".into());
    }
    let (after, before) = (cert.valid_after(), cert.valid_before());
    if now >= before {
        return Err(format!(
            "the certificate expired at {}, and this host's clock says {}: each client that trusts its CA would \
             refuse it",
            stamp(before),
            stamp(now)
        ));
    }
    let named = cert.valid_principals();
    let names = if named.is_empty() {
        "each host name".to_string()
    } else {
        let first: Vec<String> = named.iter().take(SHOWN).map(|p| format!("{p:?}")).collect();
        let more = if named.len() > SHOWN { format!(" and {} more", named.len() - SHOWN) } else { String::new() };
        format!("{}{more}", first.join(", "))
    };
    let ca = cert.signature_key().fingerprint(HashAlg::Sha256);
    let mut line = format!("host certificate of the CA {ca} for {names}, valid to {}", stamp(before));
    if now < after {
        line.push_str(&format!(
            "; it is not valid before {}, and a client refuses it until then (this host's clock says {})",
            stamp(after),
            stamp(now)
        ));
    }
    Ok((cert, line))
}
