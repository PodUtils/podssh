//! The revoked keys of `podssh serve` (`--revoked-keys FILE`, T-1078), as
//! sshd's `RevokedKeys` names them: no key of the list logs in, as a plain
//! key, as a certificate's key or as the CA of a certificate.
//!
//! The file is text, one entry a line, in the words of the KRL spec that
//! `ssh-keygen -k` reads (ssh-keygen(1), "KEY REVOCATION LISTS"): a public
//! key or a certificate line as it stands, or with `key:`, `sha1:` or
//! `sha256:` before it; `hash: SHA256:...`, a key by its fingerprint;
//! `serial: N` or `serial: N-M`, certificates by their serial; `id: ID`,
//! certificates by their key ID. A serial and an ID hold for the
//! certificates of each CA, where ssh-keygen names one CA for them: a list
//! here can refuse more than a KRL, never less. A line that cannot be read
//! refuses the whole file: a list that dropped one would let that key in.
//! A binary KRL (`ssh-keygen -k` writes one) is refused with one line: serve
//! does not read that format yet.

use russh::keys::ssh_key::public::KeyData;
use russh::keys::ssh_key::{Certificate, HashAlg};
use russh::keys::PublicKey;

/// The first bytes of a binary KRL (OpenSSH's PROTOCOL.krl).
pub const KRL_MAGIC: &[u8] = b"SSHKRL\n\0";

/// Whether `bytes` are a binary KRL.
pub fn is_krl(bytes: &[u8]) -> bool {
    bytes.starts_with(KRL_MAGIC)
}

/// The line of a binary KRL at `source`.
pub fn krl_refused(source: &str) -> String {
    format!(
        "{source} is a binary KRL of ssh-keygen -k, which podssh serve does not read yet: give a text list of keys, \
         serial: and id: lines (podssh man serve, --revoked-keys)"
    )
}

/// The keys and certificates that no login may use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Revoked {
    keys: Vec<KeyData>,
    /// Fingerprints, `SHA256:...` as `ssh-keygen -l` prints them.
    hashes: Vec<String>,
    /// Ranges of serials, each end in it.
    serials: Vec<(u64, u64)>,
    ids: Vec<String>,
    /// Where the list came from, for serve's log.
    source: String,
}

impl Revoked {
    /// Read the list of `source` (its name in each line). Err names the
    /// line that cannot be read; the whole list is then refused.
    pub fn parse(text: &str, source: &str) -> Result<Revoked, String> {
        if is_krl(text.as_bytes()) {
            return Err(krl_refused(source));
        }
        let mut revoked = Revoked { source: source.to_string(), ..Revoked::default() };
        for (i, line) in text.lines().enumerate() {
            revoked.line(line.trim()).map_err(|why| format!("{source}, line {}: {why}", i + 1))?;
        }
        Ok(revoked)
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
                    self.serials.push(serials(rest)?);
                    return Ok(());
                }
                "id" if rest.is_empty() => return Err("id: names no key ID".into()),
                "id" => {
                    self.ids.push(rest.to_string());
                    return Ok(());
                }
                "key" | "sha1" | "sha256" => {
                    self.keys.push(key(rest)?);
                    return Ok(());
                }
                "hash" => {
                    self.hashes.push(hash(rest)?);
                    return Ok(());
                }
                _ => {}
            }
        }
        self.keys.push(key(line)?);
        Ok(())
    }

    /// Why `key` may not log in, or None: it, or its fingerprint, is listed.
    pub fn key(&self, key: &KeyData) -> Option<String> {
        if self.keys.iter().any(|k| k == key) {
            return Some(format!("the key is in the revoked keys of {}", self.source));
        }
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        self.hashes
            .contains(&fingerprint)
            .then(|| format!("the key's fingerprint is in the revoked keys of {}", self.source))
    }

    /// Why `cert` may not log in, or None: its key, its CA, its serial or
    /// its key ID is listed.
    pub fn certificate(&self, cert: &Certificate) -> Option<String> {
        if let Some(why) = self.key(cert.public_key()) {
            return Some(why);
        }
        if self.key(cert.signature_key()).is_some() {
            return Some(format!("its CA is in the revoked keys of {}", self.source));
        }
        let serial = cert.serial();
        if self.serials.iter().any(|(low, high)| (*low..=*high).contains(&serial)) {
            return Some(format!("its serial {serial} is in the revoked keys of {}", self.source));
        }
        self.ids
            .iter()
            .any(|id| id == cert.key_id())
            .then(|| format!("its key ID {:?} is in the revoked keys of {}", cert.key_id(), self.source))
    }

    /// How many entries the list holds.
    pub fn len(&self) -> usize {
        self.keys.len() + self.hashes.len() + self.serials.len() + self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A public key, or the key of a certificate line.
fn key(text: &str) -> Result<KeyData, String> {
    if let Ok(key) = PublicKey::from_openssh(text) {
        return Ok(key.key_data().clone());
    }
    if let Ok(cert) = Certificate::from_openssh(text) {
        return Ok(cert.public_key().clone());
    }
    Err("not a public key, a certificate, or a serial:, id:, key: or hash: line of ssh-keygen's KRL spec".into())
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

/// `SHA256:BASE64`, as `ssh-keygen -l` prints a fingerprint.
fn hash(text: &str) -> Result<String, String> {
    let body = text.strip_prefix("SHA256:").unwrap_or_default();
    let base64 = |b: u8| b.is_ascii_alphanumeric() || b == b'+' || b == b'/';
    if body.len() != 43 || !body.bytes().all(base64) {
        return Err(format!(
            "hash: {text:?} is not a fingerprint SHA256:... of 43 characters, as ssh-keygen -l prints"
        ));
    }
    Ok(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_line() -> (KeyData, String) {
        let key = crate::keygen::generate(crate::keygen::KeyKind::Ed25519, "t").unwrap();
        (key.public_key().key_data().clone(), key.public_key().to_openssh().unwrap())
    }

    /// Each kind of line of the list, and each line that refuses it whole.
    #[test]
    fn each_line_is_read_or_refuses_the_list() {
        let ((a, a_line), (b, b_line), (c, _)) = (key_line(), key_line(), key_line());
        let fp = b.fingerprint(HashAlg::Sha256).to_string();
        let text = format!("# revoked\n\n{a_line}\nhash: {fp}\nserial: 5\nserial: 10-20\nid: alice@laptop\n");
        let list = Revoked::parse(&text, "list").unwrap();
        assert_eq!(list.len(), 5);
        assert!(list.key(&a).is_some() && list.key(&b).is_some() && list.key(&c).is_none());
        let keyed = Revoked::parse(&format!("key: {b_line}\n"), "list").unwrap();
        assert!(keyed.key(&b).is_some());
        for (bad, words) in [
            ("serial: 20-10", "past its end"),
            ("serial: -1", "is not a serial"),
            ("serial: 0x10", "is not a serial"),
            ("id:", "names no key ID"),
            ("hash: MD5:ab", "is not a fingerprint"),
            ("ssh-ed25519 notbase64", "not a public key"),
            ("nonsense", "not a public key"),
        ] {
            let why = Revoked::parse(&format!("{a_line}\n{bad}\n"), "list").expect_err(bad);
            assert!(why.starts_with("list, line 2: ") && why.contains(words), "{bad}: {why}");
        }
        let krl = Revoked::parse("SSHKRL\n\0rest", "krl").expect_err("binary");
        assert!(krl.contains("binary KRL") && krl.contains("does not read yet"), "{krl}");
    }
}
