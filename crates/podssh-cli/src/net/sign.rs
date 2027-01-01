//! The owner's signature of the net's document (T-429): OpenSSH's SSHSIG
//! over the document's bytes, in the namespace `podssh-net`, so that
//! `ssh-keygen -Y verify` checks a document as podssh does, and a document
//! that `ssh-keygen -Y sign` signed is taken: software that podssh did not
//! write. The signed form is the document's bytes, then the armoured
//! signature, in one file that is replaced whole; the two parts apart, as
//! `ssh-keygen` reads and writes them, are a document and `FILE.sig`.

use std::io::Write;
use std::path::{Path, PathBuf};

use podssh_ssh::russh::keys::ssh_key::HashAlg;
use podssh_ssh::russh::keys::PublicKey;
use podssh_ssh::sshsig;
use sha2::Digest;

use super::doc::Doc;
use crate::keygen_sign::{self, Signing};

/// The namespace of the signature: a signature of the net is no signature
/// of git's, nor of a file's.
pub const NAMESPACE: &str = "podssh-net";
/// The namespace of a join token's signature (T-1079): a token's signature
/// is no document's, nor a document's a token's.
pub const TOKEN_NAMESPACE: &str = "podssh-net-token";
/// Where the armoured signature starts, on a line of its own.
const ARMOUR: &[u8] = b"-----BEGIN SSH SIGNATURE-----";

/// A document with its owner's signature, both checked.
#[derive(Debug, Clone)]
pub struct Signed {
    pub doc: Doc,
    /// The document's bytes, as signed.
    pub bytes: Vec<u8>,
    /// The armoured signature.
    pub signature: String,
}

impl Signed {
    /// The signed form: the document, then its signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        [&self.bytes[..], self.signature.as_bytes()].concat()
    }

    /// The SHA-256 of the document's bytes, in hex.
    pub fn sum(&self) -> String {
        sha2::Sha256::digest(&self.bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The owner, as the channel names it (`podssh_relay::e2e::net`): the
    /// SHA-256 of the owner key's fingerprint.
    pub fn owner_id(&self) -> [u8; 32] {
        owner_id(&self.doc.owner)
    }
}

/// The owner of a document as the channel names it.
pub fn owner_id(owner: &str) -> [u8; 32] {
    owner_id_of(&owner_fingerprint(owner))
}

/// [`owner_id`] of the owner key's fingerprint.
pub(crate) fn owner_id_of(shown: &str) -> [u8; 32] {
    sha2::Sha256::digest(shown.as_bytes()).into()
}

/// The owner key's fingerprint, as `ssh-keygen -l` shows it.
pub fn owner_fingerprint(owner: &str) -> String {
    PublicKey::from_openssh(owner).map(|key| podssh_ssh::known_hosts::fingerprint(&key)).unwrap_or_default()
}

/// The two parts of the signed form: the document's bytes and the armour.
pub fn split(signed: &[u8]) -> Result<(&[u8], &[u8]), String> {
    let at = (0..signed.len())
        .find(|&i| signed[i..].starts_with(ARMOUR) && (i == 0 || signed[i - 1] == b'\n'))
        .ok_or("no signature after the document: a net's document is signed by its owner")?;
    Ok(signed.split_at(at))
}

/// Check `bytes` and its armoured `signature`: a signature in the namespace
/// of the net, made by the key that the document names as its owner, over
/// these bytes. A document that another key signed is refused, whatever
/// its owner field says.
pub fn verify(bytes: &[u8], signature: &[u8]) -> Result<Signed, String> {
    let doc = Doc::parse(bytes)?;
    check_owner(bytes, signature, &doc.owner, NAMESPACE, "the document")?;
    let signature = String::from_utf8(signature.to_vec()).map_err(|_| "the signature is not text".to_string())?;
    Ok(Signed { doc, bytes: bytes.to_vec(), signature })
}

/// Whether the armoured `signature` is a signature in `namespace` over
/// `bytes`, made by the plain key `owner` (an OpenSSH line); `what` names
/// the signed thing in the words. Another key's signature is refused,
/// whatever the signed bytes say of their owner.
pub(crate) fn check_owner(
    bytes: &[u8],
    signature: &[u8],
    owner: &str,
    namespace: &str,
    what: &str,
) -> Result<(), String> {
    let read = sshsig::read_signature(signature)?;
    if read.certificate.is_some() {
        return Err(format!("{what} is signed with a certificate; a net's owner signs with a plain key"));
    }
    let owner = PublicKey::from_openssh(owner).map_err(|e| format!("the owner's key: {e}"))?;
    if read.signature.public_key() != owner.key_data() {
        let by = PublicKey::new(read.signature.public_key().clone(), "");
        return Err(format!(
            "{what} is signed by {}, not by its owner {}",
            podssh_ssh::known_hosts::fingerprint(&by),
            podssh_ssh::known_hosts::fingerprint(&owner)
        ));
    }
    let prehash = sshsig::digest(&mut &bytes[..], read.signature.hash_alg()).map_err(|e| e.to_string())?;
    sshsig::check(&read.signature, namespace, &prehash)
}

/// The signed form, checked.
pub fn verify_signed(signed: &[u8]) -> Result<Signed, String> {
    let (bytes, signature) = split(signed)?;
    verify(bytes, signature)
}

/// The document `text` of `path`, signed: the signed form, or a document
/// whose signature is `PATH.sig`, as `ssh-keygen -Y sign` writes it. The
/// caller reads `path`, so that a read that fails (66) is not a bad
/// document (65).
pub fn of_bytes(path: &Path, text: &[u8]) -> Result<Signed, String> {
    let shown = path.display();
    if text.len() > podssh_relay::cache::MAX_FILE as usize {
        return Err(format!("{shown} is larger than a net's document can be"));
    }
    if split(text).is_ok() {
        return verify_signed(text).map_err(|why| format!("{shown}: {why}"));
    }
    let sig_path = PathBuf::from(format!("{}.sig", path.display()));
    // A signature is far smaller than the document's own bound; the read of
    // a FIFO or a device beside the document stops at once (T-1235).
    let signature = crate::secret_file::read_public(&sig_path, podssh_relay::cache::MAX_FILE).map_err(|e| match e.kind() {
        // The cause in podssh's words: what a document must have, not the
        // system's line about a path that the user never typed (T-1238).
        std::io::ErrorKind::NotFound => format!(
            "{shown} holds no signature, and {} does not exist: sign the document with ssh-keygen -Y sign -n {NAMESPACE}, \
             which writes it, or take a document that podssh net made",
            sig_path.display()
        ),
        _ => format!("{shown} holds no signature, and {}: {}", sig_path.display(), crate::secret_file::public_said(&sig_path, &e)),
    })?;
    verify(text, &signature).map_err(|why| format!("{shown}: {why}"))
}

/// The owner's key that signs: `key` when named (a private key, or a public
/// one whose private half the agent holds), else the agent's key or the
/// file of `~/.ssh` whose public half is `owner`. Its passphrase, if any, is
/// asked once.
pub(crate) fn signing_for(owner: &str, key: Option<&Path>) -> Result<Signing, String> {
    let owner = PublicKey::from_openssh(owner).map_err(|e| format!("the owner's key: {e}"))?;
    let signing = match key {
        Some(path) => named(path)?,
        None => found(&owner)?,
    };
    let public = public_of(&signing);
    if public.key_data() != owner.key_data() {
        return Err(format!(
            "the key {} is not the net's owner {}",
            podssh_ssh::known_hosts::fingerprint(&public),
            podssh_ssh::known_hosts::fingerprint(&owner)
        ));
    }
    Ok(signing)
}

/// Sign `doc` with `signing`, then check what was signed as each member
/// will check it.
pub(crate) fn sign_with(doc: &Doc, signing: &Signing) -> Result<Signed, String> {
    let bytes = doc.to_bytes();
    let signature = sign_bytes(signing, &bytes)?;
    verify(&bytes, signature.as_bytes())
}

fn public_of(signing: &Signing) -> PublicKey {
    match signing {
        Signing::Agent(public) => public.clone(),
        Signing::Key(key) => key.public_key().clone(),
    }
}

/// The owner's public key of `path`, for `net init`: a private key, a
/// public one, or `FILE.pub`.
pub(crate) fn owner_of(path: &Path) -> Result<(String, Signing), String> {
    let signing = named(path)?;
    let public = public_of(&signing);
    let line = PublicKey::new(public.key_data().clone(), "").to_openssh().map_err(|e| e.to_string())?;
    Ok((line.trim().to_string(), signing))
}

/// The armoured signature of `bytes`, as `ssh-keygen -Y sign` makes it,
/// with SHA-512.
pub(crate) fn sign_bytes(signing: &Signing, bytes: &[u8]) -> Result<String, String> {
    sign_bytes_in(signing, NAMESPACE, bytes)
}

/// [`sign_bytes`] in `namespace`: a join token's is [`TOKEN_NAMESPACE`].
pub(crate) fn sign_bytes_in(signing: &Signing, namespace: &str, bytes: &[u8]) -> Result<String, String> {
    let prehash = sshsig::digest(&mut &bytes[..], HashAlg::Sha512).map_err(|e| e.to_string())?;
    let signature = match signing {
        Signing::Key(key) => sshsig::sign(key, namespace, HashAlg::Sha512, &prehash)?,
        Signing::Agent(public) => keygen_sign::with_agent(public, namespace, HashAlg::Sha512, &prehash)?,
    };
    sshsig::armour(&signature, None)
}

/// The word of a key file that cannot be a key, in podssh's words (a path
/// that is missing, or a directory), else the warning of one that others
/// can read, the line of `ssh -i`: it is used anyway (T-1211).
fn key_file_line(path: &Path) -> Result<Option<String>, String> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(format!("the owner's key {}: no such file: name the private key with --owner-key FILE", path.display()))
        }
        Ok(meta) if meta.is_dir() => Err(format!(
            "the owner's key {} is a directory: name the private key file with --owner-key FILE",
            path.display()
        )),
        _ => Ok(podssh_ssh::key_text::readable_by_others(path)),
    }
}

/// The key of a file that the user named, as `ssh-keygen -Y sign -f` takes
/// it; never a certificate.
fn named(path: &Path) -> Result<Signing, String> {
    if let Some(line) = key_file_line(path)? {
        let _ = writeln!(std::io::stderr(), "podssh net: {line}");
    }
    match keygen_sign::signer(path, false)? {
        (_, Some(_)) => Err(format!("{}: a certificate; a net's owner signs with a plain key", path.display())),
        (signing, None) => Ok(signing),
    }
}

/// The owner's key where no file is named: the agent's, else a key of
/// `~/.ssh` whose public half is the owner.
fn found(owner: &PublicKey) -> Result<Signing, String> {
    if keygen_sign::agent_has(owner) {
        return Ok(Signing::Agent(owner.clone()));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    for name in ["id_ed25519", "id_ecdsa", "id_ed25519_sk", "id_ecdsa_sk", "id_rsa"] {
        let Some(path) = home.as_ref().map(|home| home.join(".ssh").join(name)) else { break };
        let public = std::fs::read_to_string(podssh_ssh::keygen::public_path(&path)).ok();
        if public.as_deref().and_then(keygen_sign::public_line).is_some_and(|k| k.key_data() == owner.key_data()) {
            return named(&path);
        }
    }
    Err(format!(
        "the owner's key {} is not in the agent nor in ~/.ssh: name it with --owner-key FILE",
        podssh_ssh::known_hosts::fingerprint(owner)
    ))
}

#[cfg(all(test, unix))]
mod key_file_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// The owner's key file: missing and a directory are said in podssh's
    /// words, and one that others can read gets the line of `ssh -i`.
    #[test]
    fn a_key_file_is_said_missing_a_directory_or_readable_by_others() {
        let dir = std::env::temp_dir().join(format!("podssh-t1238-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = key_file_line(&dir.join("nonexist")).unwrap_err();
        assert!(missing.contains("no such file") && !missing.contains("os error"), "{missing}");
        assert!(key_file_line(&dir).unwrap_err().contains("is a directory"));
        let key = dir.join("key");
        std::fs::write(&key, "x").unwrap();
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(key_file_line(&key).unwrap(), None);
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
        let line = key_file_line(&key).unwrap().unwrap();
        assert!(line.contains("can be read by others (mode 0644); using it anyway"), "{line}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
