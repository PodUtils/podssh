//! The application-layer delegated credential of a cover name (#225,
//! T-765 and T-766): the server issues it after a client authenticated, and
//! both ends check it against the operator's pinned key, the same name, its
//! window and the TLS exporter of the connection.
//!
//! It is not RFC 9345 and it is not a TLS delegated credential. There is no
//! CertificateVerify, no certificate extension and no wire format of a TLS
//! handshake: the credential travels as JSON after the handshake, and the TLS
//! stack still authenticates the certificate of the name.
//!
//! The issuer key is Ed25519 and operator-held: the relay is configured with
//! its public half, pinned, and an attacker who holds only the certificate
//! cannot mint a credential the relay accepts. The relay checks each
//! credential on the live upgrade, against the pinned key, the name, the
//! window, the exporter and the set of signatures it has already spent. A
//! wrong key, a wrong name, an expired credential and a replayed one are each
//! refused by name. The certificate alone proves nothing about the credential:
//! the exporter binding ties it to the one connection.

use ed25519_dalek::{SigningKey, VerifyingKey};
use pod_cover::{Credential, CredentialError};
// The wire forms and the issuer key's files are pod-cover's (T-1243); the
// re-export keeps each caller's path.
pub use pod_cover::wire::{
    decode, decode_wire, decode_with_issuer, encode, encode_wire, encode_with_issuer, issuer_signing_key,
    parse_issuer_seed, parse_verifying_key, subject_key, CREDENTIAL_HEADER, EXPORTER_CONTEXT, EXPORTER_LABEL,
};
use rustls::{ClientConnection, ServerConnection};

/// The exporter of the server's handshake, 32 bytes.
pub fn server_exporter(conn: &ServerConnection) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    conn.export_keying_material(&mut out, EXPORTER_LABEL, Some(EXPORTER_CONTEXT)).ok()?;
    Some(out)
}

/// The exporter of the client's handshake, 32 bytes.
pub fn client_exporter(conn: &ClientConnection) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    conn.export_keying_material(&mut out, EXPORTER_LABEL, Some(EXPORTER_CONTEXT)).ok()?;
    Some(out)
}

/// The public half that the relay pins, from the operator's signing key.
pub fn issuer_verifying_key(signing: &SigningKey) -> VerifyingKey {
    signing.verifying_key()
}

/// Check `credential` against the pinned operator key `key`, the name
/// `chain_name`, the instant `now` and the exporter of the connection.
/// A different issuer or name, a window that does not hold `now`, another
/// exporter and another key are each refused by name.
pub fn verify(
    credential: &Credential,
    chain_name: &str,
    key: &VerifyingKey,
    exporter: &[u8],
    now: i64,
) -> Result<(), CredentialError> {
    credential.verify(chain_name, now, Some(exporter), key)
}

// The client's request of a credential and the upgrade that carries it are
// pod-relay's `cover` (T-1265); the server's side and these forms stay here
// for the relay role.

#[cfg(test)]
#[path = "delegated_tests.rs"]
mod tests;
