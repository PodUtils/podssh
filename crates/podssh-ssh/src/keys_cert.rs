//! The user certificates of a login (T-1100), as OpenSSH's client offers
//! them: each of `CertificateFile`, and with none, `KEY-cert.pub` beside
//! each key file. A certificate goes before the plain key that it holds, in
//! its own algorithm (`*-cert-v01@openssh.com`), signed by that key, so that
//! a server that lets in a CA's certificates alone takes it. One that is not
//! a user's or not valid now is said in one line and not offered; one whose
//! key no key here holds is said once the keys run out. A child of `keys`,
//! as it keeps the same record of what was offered.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use russh::client::Handle;
use russh::keys::ssh_key::certificate::CertType;
use russh::keys::ssh_key::public::KeyData;
use russh::keys::{Certificate, PrivateKey, PublicKey};

use super::PublicKeys;
use crate::algorithms::UserKeys;
use crate::answer::within;
use crate::auth::Step;
use crate::handler::Client;
use crate::hostcert::stamp;
use crate::log::Log;
use crate::rsa_key::{RsaSigner, SignError};

/// How far a server's clock may run ahead of this host's: a certificate
/// that starts within it is offered, as `podssh serve` takes it 60 s early.
/// Its end has no such grace, as the server's check of it has none.
pub(crate) const SKEW: u64 = 60;

/// The most bytes of a certificate file: a certificate line is some hundreds
/// of bytes, and a larger file is no certificate.
const MOST: u64 = 64 * 1024;

/// The most characters of a certificate's ID in a line: the CA wrote it.
const ID_SHOWN: usize = 64;

/// A certificate of `CertificateFile`, and whether a key took it up.
struct Listed {
    path: PathBuf,
    cert: Certificate,
    paired: bool,
}

/// The certificates of a login, each offered or said once.
pub(super) struct Certs {
    listed: Vec<Listed>,
    /// No `CertificateFile`: `KEY-cert.pub` beside each key file is read,
    /// as OpenSSH reads it only then.
    beside: bool,
    /// The `-cert.pub` files read so far, each once.
    read_beside: Vec<PathBuf>,
    /// Each certificate offered, or said and passed over.
    done: Vec<Certificate>,
    /// `PubkeyAcceptedAlgorithms` and `RequiredRSASize`: a certificate whose
    /// name they refuse is passed over.
    accepted: UserKeys,
}

impl Certs {
    /// The certificates of `files`; each file that cannot be used is said.
    /// One that is not there is said at -v alone: a `CertificateFile` of a
    /// `Host *` block names a file that most hosts lack.
    pub(super) fn read(files: &[PathBuf], accepted: UserKeys, log: &Log) -> Certs {
        let mut listed = Vec::new();
        for path in files {
            if !path.exists() {
                log.verbose(&format!("no certificate file at {}", path.display()));
                continue;
            }
            match read_certificate(path) {
                Ok(cert) => listed.push(Listed { path: path.clone(), cert, paired: false }),
                Err(why) => log.info(&format!("could not use the certificate file {}: {why}", path.display())),
            }
        }
        Certs { listed, beside: files.is_empty(), read_beside: Vec::new(), done: Vec::new(), accepted }
    }

    /// Whether `KEY-cert.pub` beside a key file is read.
    pub(super) fn beside(&self) -> bool {
        self.beside
    }

    /// The next certificate of the key `key` to offer, with where it came
    /// from: those of `CertificateFile`, in their order, then the
    /// `-cert.pub` beside `file`, the key file of `key` if one is known.
    /// `None`: none is left, and the plain key goes next.
    pub(super) fn next_for(
        &mut self,
        file: Option<&Path>,
        key: &KeyData,
        now: u64,
        log: &Log,
    ) -> Option<(String, Certificate)> {
        loop {
            let found = self.listed.iter_mut().find(|l| !l.paired && l.cert.public_key() == key);
            let Some(item) = found else { break };
            item.paired = true;
            let (from, cert) = (item.path.display().to_string(), item.cert.clone());
            if self.take(&from, &cert, now, log) {
                return Some((from, cert));
            }
        }
        if !self.beside {
            return None;
        }
        let file = file?;
        let mut name = file.as_os_str().to_owned();
        name.push("-cert.pub");
        let path = PathBuf::from(name);
        if self.read_beside.contains(&path) {
            return None;
        }
        self.read_beside.push(path.clone());
        if !path.exists() {
            log.debug(&format!("no certificate file at {}", path.display()));
            return None;
        }
        let from = path.display().to_string();
        let cert = match read_certificate(&path) {
            Ok(cert) => cert,
            Err(why) => {
                log.info(&format!("could not use the certificate file {from}: {why}"));
                return None;
            }
        };
        if cert.public_key() != key {
            log.info(&format!(
                "did not offer the certificate {from} ({}): it is of the key {}, not of the key of {}",
                shown(&cert),
                key_of(&cert),
                file.display()
            ));
            return None;
        }
        self.take(&from, &cert, now, log).then_some((from, cert))
    }

    /// Whether `cert`, from `from`, goes out now: not offered before, a
    /// name that the list takes, a user's, valid now. One that is not is
    /// said once: the list's refusal at -v, as a key's.
    pub(super) fn take(&mut self, from: &str, cert: &Certificate, now: u64, log: &Log) -> bool {
        if self.done.contains(cert) {
            return false;
        }
        self.done.push(cert.clone());
        if let Some(why) = self.accepted.refuses_certificate(cert) {
            log.verbose(&format!("skipped the certificate {from} ({}): {why}", shown(cert)));
            return false;
        }
        match usable(cert, now) {
            Ok(()) => true,
            Err(why) => {
                log.info(&format!("did not offer the certificate {from} ({}): {why}", shown(cert)));
                false
            }
        }
    }

    /// Each certificate of `CertificateFile` that no key took up, said once
    /// when the keys run out.
    pub(super) fn say_unpaired(&mut self, log: &Log) {
        for item in self.listed.iter_mut().filter(|l| !l.paired) {
            item.paired = true;
            log.info(&format!(
                "did not offer the certificate {} ({}): no key file or agent key here holds its key {}",
                item.path.display(),
                shown(&item.cert),
                key_of(&item.cert)
            ));
        }
    }
}

/// Why `cert` is not offered at `now` (seconds since 1970); `Ok` when it is:
/// a user certificate whose start is at most [`SKEW`] ahead and whose end
/// has not come, as sshd checks it.
pub(crate) fn usable(cert: &Certificate, now: u64) -> Result<(), String> {
    if cert.cert_type() != CertType::User {
        return Err("a host certificate, not a user certificate".into());
    }
    let (after, before) = (cert.valid_after(), cert.valid_before());
    if now.saturating_add(SKEW) < after {
        return Err(format!("it is not valid before {}, and this host's clock says {}", stamp(after), stamp(now)));
    }
    if now >= before {
        return Err(format!("it expired at {}, and this host's clock says {}", stamp(before), stamp(now)));
    }
    Ok(())
}

/// The certificate of the text of a `-cert.pub` file; Err says what the
/// text is instead.
pub(crate) fn certificate_of(text: &str) -> Result<Certificate, String> {
    let text = text.trim();
    Certificate::from_openssh(text).map_err(|e| {
        if PublicKey::from_openssh(text).is_ok() {
            "a public key, not a certificate".to_string()
        } else {
            format!("not an OpenSSH certificate ({})", podssh_ws::text::said(&e))
        }
    })
}

/// The certificate of the file at `path`, read up to [`MOST`] bytes.
fn read_certificate(path: &Path) -> Result<Certificate, String> {
    let file = std::fs::File::open(path).map_err(|e| podssh_ws::text::said(&e))?;
    let mut text = String::new();
    file.take(MOST + 1).read_to_string(&mut text).map_err(|e| podssh_ws::text::said(&e))?;
    if text.len() as u64 > MOST {
        return Err(format!("larger than {} KiB, which no certificate is", MOST / 1024));
    }
    certificate_of(&text)
}

/// `cert` in a line: its key ID, bounded and quoted, and its serial.
pub(super) fn shown(cert: &Certificate) -> String {
    let id: String = cert.key_id().chars().take(ID_SHOWN).collect();
    format!("certificate ID {id:?}, serial {}", cert.serial())
}

/// The fingerprint of the key that `cert` holds.
fn key_of(cert: &Certificate) -> String {
    crate::known_hosts::fingerprint(&PublicKey::new(cert.public_key().clone(), ""))
}

/// The time now, in seconds since 1970; 0 on a clock before it.
pub(super) fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The line of a refusal that broke the exchange.
fn failed(e: &dyn std::fmt::Display) -> String {
    format!("public key authentication failed: {}", podssh_ws::text::said(e))
}

impl PublicKeys {
    /// The next certificate of the key file `path`, whose key is `key`,
    /// offered and signed by that key. `None`: none is left, or this one
    /// cannot be signed here, and the plain key goes next.
    pub(super) async fn try_file_certificate(
        &mut self,
        handle: &mut Handle<Client>,
        user: &str,
        path: &Path,
        key: &PrivateKey,
    ) -> Result<Option<Step>, String> {
        let public = key.public_key().clone();
        let Some((from, cert)) = self.certs.next_for(Some(path), public.key_data(), unix_now(), &self.log) else {
            return Ok(None);
        };
        let result = if public.algorithm().is_rsa() {
            // An RSA key signs through aws-lc-rs, never with SHA-1 (T-257).
            let hash = self.hash_for(handle, &public, true).await;
            if hash.is_none() {
                self.log.info(&format!("did not offer the certificate {from}: {}", SignError::Sha1));
                return Ok(None);
            }
            let mut signer = match RsaSigner::of(key) {
                Ok(signer) => signer,
                Err(why) => {
                    self.log.info(&format!("could not use the key file {}: {why}", path.display()));
                    return Ok(None);
                }
            };
            self.log.debug(&format!("offering the certificate {from} of the rsa key {}", path.display()));
            let call = handle.authenticate_certificate_with(user, cert, hash, &mut signer);
            within(self.limit, &self.host, "the publickey request", call).await?.map_err(|e| failed(&e))?
        } else {
            let kind = crate::known_hosts::key_type(&public);
            self.log.debug(&format!("offering the certificate {from} of the {kind} key {}", path.display()));
            let Ok(signer) = crate::rsa_key::russh_key(key.clone(), None) else { return Ok(None) };
            let call = handle.authenticate_openssh_cert(user, signer, cert);
            within(self.limit, &self.host, "the publickey request", call).await?.map_err(|e| failed(&e))?
        };
        self.last_cert = Some(self.offered.len());
        Ok(Some(Step::from(result)))
    }
}

#[cfg(test)]
#[path = "keys_cert_tests.rs"]
mod tests;
