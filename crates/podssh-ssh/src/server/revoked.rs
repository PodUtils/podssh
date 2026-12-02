//! The revoked keys of `podssh serve` (`--revoked-keys FILE`, T-1078,
//! T-1101), as sshd's `RevokedKeys` names them: no key of the list logs in,
//! as a plain key, as a certificate's key or as the CA of a certificate.
//!
//! The file is either of two forms. The binary KRL that `ssh-keygen -k`
//! writes (OpenSSH's PROTOCOL.krl), known by its first bytes, is read by
//! `revoked_krl.rs`. Any other file is text, one entry a line, in the words
//! of the KRL spec that `ssh-keygen -k` reads (ssh-keygen(1), "KEY
//! REVOCATION LISTS"): a public key or a certificate line as it stands, or
//! with `key:`, `sha1:` or `sha256:` before it; `hash: SHA256:...`, a key by
//! its fingerprint; `serial: N` or `serial: N-M`, certificates by their
//! serial; `id: ID`, certificates by their key ID. A serial and an ID of the
//! text hold for the certificates of each CA, where ssh-keygen names one CA
//! for them: a list here can refuse more than a KRL, never less. A KRL keeps
//! the CA of each, or each CA where it names none, as sshd reads it.
//!
//! Both forms fill one set. A line or a section that cannot be read refuses
//! the whole file: a list that dropped one would let that key in.

use std::collections::{HashMap, HashSet};

use russh::keys::ssh_encoding::Encode;
use russh::keys::ssh_key::public::KeyData;
use russh::keys::ssh_key::Certificate;
use russh::keys::PublicKey;
use sha1::Sha1;
use sha2::{Digest, Sha256};

#[path = "revoked_krl.rs"]
mod krl;

/// The first bytes of a binary KRL (OpenSSH's PROTOCOL.krl).
pub const KRL_MAGIC: &[u8] = b"SSHKRL\n\0";

/// The largest file of revoked keys read, text or KRL: a list of a large
/// fleet fits, and a file that is not one ends at a bound.
pub const MAX_FILE: u64 = 16 << 20;

/// The most entries that one file may hold, each a key, a hash, a range of
/// serials or a key ID: a bitmap of a KRL cannot then grow into more memory
/// than the file names.
pub const MAX_ENTRIES: usize = 1 << 20;

/// The key of the rules of each CA in [`Revoked`]'s map.
const EACH_CA: Option<Vec<u8>> = None;

/// Whether `bytes` are a binary KRL.
pub fn is_krl(bytes: &[u8]) -> bool {
    bytes.starts_with(KRL_MAGIC)
}

/// The keys and certificates that no login may use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Revoked {
    /// Plain keys, each as its blob on the wire, as a KRL holds them.
    keys: HashSet<Vec<u8>>,
    /// The SHA-1 and SHA-256 hashes of the blobs of plain keys.
    sha1: HashSet<Vec<u8>>,
    sha256: HashSet<Vec<u8>>,
    /// Certificates by serial and key ID, under the blob of their CA's key;
    /// under None, of each CA.
    certs: HashMap<Option<Vec<u8>>, CertRules>,
    /// The entries read, against [`MAX_ENTRIES`].
    entries: usize,
    /// What the reader passed over, a line each, for serve's log.
    notes: Vec<String>,
    /// Where the list came from, for serve's log.
    source: String,
}

/// The certificates of one CA, or of each, that no login may use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CertRules {
    /// Ranges of serials, each end in it.
    serials: Vec<(u64, u64)>,
    ids: HashSet<String>,
}

impl Revoked {
    /// Read the file of `source` (its name in each line): a binary KRL, or
    /// a text list in UTF-8. Err refuses the whole file, in one line.
    pub fn read(bytes: &[u8], source: &str) -> Result<Revoked, String> {
        if bytes.len() as u64 > MAX_FILE {
            return Err(format!("{source} holds more than the {} MiB that podssh serve reads", MAX_FILE >> 20));
        }
        if is_krl(bytes) {
            return krl::parse(bytes, source);
        }
        let text = std::str::from_utf8(bytes).map_err(|e| {
            format!(
                "{source} is neither a binary KRL of ssh-keygen -k nor a text list in UTF-8 (byte {} is not UTF-8)",
                e.valid_up_to() + 1
            )
        })?;
        Revoked::parse(text, source)
    }

    /// Read the list of `source` (its name in each line). Err names the
    /// line that cannot be read; the whole list is then refused.
    pub fn parse(text: &str, source: &str) -> Result<Revoked, String> {
        if is_krl(text.as_bytes()) {
            return Revoked::read(text.as_bytes(), source);
        }
        let mut revoked = Revoked::empty(source);
        for (i, line) in text.lines().enumerate() {
            revoked.line(line.trim()).map_err(|why| format!("{source}, line {}: {why}", i + 1))?;
        }
        Ok(revoked)
    }

    fn empty(source: &str) -> Revoked {
        Revoked { source: source.to_string(), ..Revoked::default() }
    }

    fn line(&mut self, line: &str) -> Result<(), String> {
        if line.is_empty() || line.starts_with('#') {
            return Ok(());
        }
        // A key line holds no `:` before its comment, so a word of the
        // spec is the text before the first one; anything else is a key.
        if let Some((word, rest)) = line.split_once(':') {
            let rest = rest.trim();
            match word.trim().to_ascii_lowercase().as_str() {
                "serial" => {
                    let (low, high) = serials(rest)?;
                    return self.add_serials(&EACH_CA, low, high);
                }
                "id" if rest.is_empty() => return Err("id: names no key ID".into()),
                "id" => return self.add_id(&EACH_CA, rest.to_string()),
                "key" | "sha1" | "sha256" => return self.add_key(key(rest)?),
                "hash" => return self.add_sha256(hash(rest)?),
                _ => {}
            }
        }
        self.add_key(key(line)?)
    }

    /// Count one entry more; Err past [`MAX_ENTRIES`].
    fn count(&mut self) -> Result<(), String> {
        if self.entries >= MAX_ENTRIES {
            return Err(format!("more than {MAX_ENTRIES} entries, the most that podssh serve reads in one file"));
        }
        self.entries += 1;
        Ok(())
    }

    /// A plain key, as its blob on the wire.
    fn add_key(&mut self, blob: Vec<u8>) -> Result<(), String> {
        self.count()?;
        self.keys.insert(blob);
        Ok(())
    }

    /// The SHA-1 hash of a plain key's blob.
    fn add_sha1(&mut self, hash: Vec<u8>) -> Result<(), String> {
        self.count()?;
        self.sha1.insert(hash);
        Ok(())
    }

    /// The SHA-256 hash of a plain key's blob.
    fn add_sha256(&mut self, hash: Vec<u8>) -> Result<(), String> {
        self.count()?;
        self.sha256.insert(hash);
        Ok(())
    }

    /// The rules of the CA `ca` (None: of each CA), made where none are, for
    /// one entry more.
    fn cert_rules(&mut self, ca: &Option<Vec<u8>>) -> Result<&mut CertRules, String> {
        self.count()?;
        // The CA's blob is copied once, when its rules are made.
        if !self.certs.contains_key(ca) {
            self.certs.insert(ca.clone(), CertRules::default());
        }
        self.certs.get_mut(ca).ok_or_else(|| "the rules of a CA were lost".to_string())
    }

    /// Certificates of `ca` (None: of each CA) whose serial is in low..=high.
    fn add_serials(&mut self, ca: &Option<Vec<u8>>, low: u64, high: u64) -> Result<(), String> {
        self.cert_rules(ca)?.serials.push((low, high));
        Ok(())
    }

    /// Certificates of `ca` (None: of each CA) with the key ID `id`.
    fn add_id(&mut self, ca: &Option<Vec<u8>>, id: String) -> Result<(), String> {
        self.cert_rules(ca)?.ids.insert(id);
        Ok(())
    }

    /// Why `key` may not log in, or None: it, or its hash, is listed.
    pub fn key(&self, key: &KeyData) -> Option<String> {
        self.listed(key, "the key")
    }

    /// Why `key` is listed, named `what` in the line, or None. A key that
    /// cannot be encoded to be checked is refused.
    fn listed(&self, key: &KeyData, what: &str) -> Option<String> {
        // A certificate is checked by its plain key, as sshd checks it.
        let key = key.certificate().map_or(key, Certificate::public_key);
        let Ok(blob) = key.encode_vec() else {
            return Some(format!("{what} cannot be encoded to check it against the revoked keys of {}", self.source));
        };
        if self.keys.contains(&blob) {
            return Some(format!("{what} is in the revoked keys of {}", self.source));
        }
        if self.sha256.contains(Sha256::digest(&blob).as_slice()) {
            return Some(format!("{what}'s fingerprint is in the revoked keys of {}", self.source));
        }
        self.sha1
            .contains(Sha1::digest(&blob).as_slice())
            .then(|| format!("{what}'s SHA-1 hash is in the revoked keys of {}", self.source))
    }

    /// Why `cert` may not log in, or None: its key, its CA, its serial or
    /// its key ID is listed; a serial or an ID for its CA, or for each CA.
    pub fn certificate(&self, cert: &Certificate) -> Option<String> {
        if let Some(why) = self.listed(cert.public_key(), "the key") {
            return Some(why);
        }
        if let Some(why) = self.listed(cert.signature_key(), "its CA") {
            return Some(why);
        }
        let mut rules = vec![self.certs.get(&EACH_CA)];
        // The CA encoded above, in `listed`; a failure there refused it.
        if let Ok(ca) = cert.signature_key().encode_vec() {
            rules.push(self.certs.get(&Some(ca)));
        }
        let serial = cert.serial();
        for rules in rules.into_iter().flatten() {
            if rules.ids.contains(cert.key_id()) {
                return Some(format!("its key ID {:?} is in the revoked keys of {}", cert.key_id(), self.source));
            }
            if rules.serials.iter().any(|(low, high)| (*low..=*high).contains(&serial)) {
                return Some(format!("its serial {serial} is in the revoked keys of {}", self.source));
            }
        }
        None
    }

    /// What the reader passed over, a line each (a KRL's signature, an
    /// extension that is not critical), for serve's log.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// How many entries the list holds.
    pub fn len(&self) -> usize {
        self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A public key, or the key of a certificate line, as its blob.
fn key(text: &str) -> Result<Vec<u8>, String> {
    let key = match (PublicKey::from_openssh(text), Certificate::from_openssh(text)) {
        (Ok(key), _) => key.key_data().clone(),
        (_, Ok(cert)) => cert.public_key().clone(),
        _ => {
            return Err(
                "not a public key, a certificate, or a serial:, id:, key: or hash: line of ssh-keygen's KRL spec"
                    .into(),
            )
        }
    };
    key.encode_vec().map_err(|e| format!("the key cannot be encoded: {}", podssh_ws::text::said(&e)))
}

/// `N` or `N-M`, each a serial of 0 to 2^64-1, the first not past the second.
fn serials(text: &str) -> Result<(u64, u64), String> {
    let number = |s: &str| {
        let s = s.trim();
        s.parse::<u64>()
            .ok()
            .filter(|_| s.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| format!("serial: {s:?} is not a serial of 0 to 18446744073709551615"))
    };
    let (low, high) = match text.split_once('-') {
        Some((low, high)) => (number(low)?, number(high)?),
        None => {
            let one = number(text)?;
            (one, one)
        }
    };
    if low > high {
        return Err(format!("serial: {low}-{high} is a range whose start is past its end"));
    }
    Ok((low, high))
}

/// `SHA256:BASE64`, as `ssh-keygen -l` prints a fingerprint: its 32 bytes.
fn hash(text: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let body = text.strip_prefix("SHA256:").unwrap_or_default();
    let alphabet = |b: u8| b.is_ascii_alphanumeric() || b == b'+' || b == b'/';
    // The decoder also refuses a last character whose spare bits are set.
    let decoded = if body.len() == 43 && body.bytes().all(alphabet) {
        base64::engine::general_purpose::STANDARD_NO_PAD.decode(body).ok().filter(|bytes| bytes.len() == 32)
    } else {
        None
    };
    decoded.ok_or_else(|| {
        format!("hash: {text:?} is not a fingerprint SHA256:... of 43 characters, as ssh-keygen -l prints")
    })
}

#[cfg(test)]
#[path = "revoked_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "revoked_krl_tests.rs"]
mod krl_tests;

// Unix's, as serve is: OpenSSH's ssh-keygen writes the KRLs.
#[cfg(all(test, unix))]
#[path = "revoked_openssh_tests.rs"]
mod openssh_tests;
