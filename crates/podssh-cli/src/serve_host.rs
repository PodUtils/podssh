//! The host key of `podssh serve` at its start: its lines for the client's
//! `known_hosts` (T-107), and its certificate of `--host-certificate FILE`
//! (T-1078), which serve offers beside the key to a client that trusts its
//! CA by a `@cert-authority` line. A certificate that cannot be offered (a
//! file that does not read, a user certificate, one of another key, one
//! whose CA's signature does not verify, one that expired) refuses the
//! start (78), before any client meets it.

use std::io::Write;
use std::path::Path;

use podssh_relay::cache::{self, Others};
use podssh_ssh::russh::keys::{Certificate, PrivateKey};

use crate::relay_settings::Refusal;
use crate::serve::{temporary, ServeArgs};

/// The host key's fingerprint and its file, for the client's
/// `known_hosts`; a warning when the file may not outlive a reboot, as a
/// new key would then meet each client's old one.
pub(crate) fn say_key(err: &mut dyn Write, key: &PrivateKey, path: &Path, made: bool) {
    let fingerprint = podssh_ssh::known_hosts::fingerprint(key.public_key());
    let now = if made { ", made now" } else { "" };
    let _ = writeln!(err, "podssh serve: host key {fingerprint} ({}{now})", path.display());
    if podssh_ssh::tpm::host::is_stand_in(key) {
        let _ = writeln!(err, "podssh serve: the host key is sealed to the TPM, which signs each key exchange");
    }
    if temporary(path) {
        let _ = writeln!(
            err,
            "podssh serve: {} is in a temporary directory: a reboot can take it, and each client then meets a new \
             host key; --host-key FILE keeps it where you choose",
            path.display()
        );
    }
    if let Some(note) = cache::places().kept_note(path) {
        let _ = writeln!(err, "podssh serve: {note}");
    }
}

/// The certificate of `--host-certificate`, checked against the host key
/// `key` and said in one line; None without the flag.
pub(crate) fn certificate(
    args: &ServeArgs,
    key: &PrivateKey,
    err: &mut dyn Write,
) -> Result<Option<Certificate>, Refusal> {
    let Some(file) = args.host_certificate.as_deref() else { return Ok(None) };
    let named = |why: String| Refusal::config(format!("--host-certificate {file}: {why}"));
    // A certificate is public, as the host key's .pub is.
    let text = match cache::read_own(Path::new(file), Others::Read) {
        Ok(Some(text)) => text,
        Ok(None) => return Err(named("no such file".into())),
        Err(why) => return Err(Refusal::config(format!("--host-certificate {why}"))),
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (cert, line) = podssh_ssh::server::host_certificate(&text, key.public_key(), now).map_err(named)?;
    let _ = writeln!(err, "podssh serve: {line}");
    Ok(Some(cert))
}
