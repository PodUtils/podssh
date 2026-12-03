//! The settings of `podssh serve` that rule user certificates (T-1078):
//! `--trusted-user-ca-keys FILE`, the CAs whose user certificates log in
//! (sshd's `TrustedUserCAKeys`); `--cert-principals NAME,...`, the
//! principals that such a certificate must name, else the name of the
//! account that runs serve; and `--revoked-keys FILE`, the keys and
//! certificates that never log in (sshd's `RevokedKeys`). The files are read
//! with the authorized keys, at the start and at each SIGHUP, so that a
//! reload takes a new CA or a new revocation as it takes a new key.
//!
//! Each fails closed. At the start, a CA file that is missing, cannot be
//! read or holds no CA refuses (78), and so does a CA with no principal to
//! check (no `--cert-principals`, no `principals=`, and an account with no
//! name in the user database). At a SIGHUP, a CA file that is missing or
//! holds no CA trusts no CA: that is how a CA that leaked is taken out, and
//! the set is taken even when it then lets nobody in; one that cannot be
//! read keeps the set before. A line that is no key is said and passed
//! over, as a line of `authorized_keys`. A revoked list that cannot be read,
//! or with one line (or, in a binary KRL of `ssh-keygen -k`, one section)
//! that cannot be, refuses the start, and a reload keeps the set before: a
//! list that dropped one line would let that key in (T-1101).

use std::io::Write;
use std::path::{Path, PathBuf};

use podssh_relay::cache::{self, Others};
use podssh_ssh::server::revoked::{self, Revoked};
use podssh_ssh::server::Authorized;

use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;

/// What `podssh serve` named the account's principal by, in its lines.
const ACCOUNT: &str = "the account that runs serve";

/// The files and the principals, where the command line names them.
#[derive(Debug, Clone, Default)]
pub struct CertFiles {
    cas: Option<PathBuf>,
    revoked: Option<PathBuf>,
    /// `--cert-principals`, else the account's name; none where neither is.
    principals: Vec<String>,
    principals_from: String,
}

impl CertFiles {
    /// The settings of the command line; a `--cert-principals` list with an
    /// empty name, a blank or a control character is a usage error (64).
    pub fn of(args: &ServeArgs) -> Result<CertFiles, Refusal> {
        let (principals, principals_from) = match args.cert_principals.as_deref() {
            Some(list) => (principals(list)?, "--cert-principals".to_string()),
            None => (crate::ssh::resolve::account_name().into_iter().collect(), ACCOUNT.to_string()),
        };
        Ok(CertFiles {
            cas: args.trusted_user_ca_keys.as_deref().map(PathBuf::from),
            revoked: args.revoked_keys.as_deref().map(PathBuf::from),
            principals,
            principals_from,
        })
    }

    /// Read both files into `authorized`, `again` at a SIGHUP, each line
    /// passed over said on `err`; Err refuses the whole set (78).
    pub fn read_into(&self, authorized: &mut Authorized, err: &mut dyn Write, again: bool) -> Result<(), Refusal> {
        if let Some(file) = &self.cas {
            self.read_cas(file, authorized, err, again)?;
        }
        authorized.set_principals(self.principals.clone(), &self.principals_from);
        if authorized.needs_principals() {
            return Err(Refusal::config(
                "a CA with no principals= has no principal to check: the account that runs serve has no name in \
                 the user database; give --cert-principals NAME,...",
            ));
        }
        if let Some(file) = &self.revoked {
            let shown = file.display().to_string();
            // Text or a binary KRL: bytes, up to the bound of either.
            let bytes = match cache::read_own_bytes(file, Others::Read, revoked::MAX_FILE) {
                Ok(Some(bytes)) => bytes,
                Ok(None) => return Err(Refusal::config(format!("--revoked-keys {shown}: no such file"))),
                Err(why) => {
                    return Err(Refusal::config(format!("--revoked-keys: {}", crate::serve_keys::unread(file, why))))
                }
            };
            let list = Revoked::read(&bytes, &shown).map_err(|why| Refusal::config(format!("--revoked-keys {why}")))?;
            for note in list.notes() {
                let _ = writeln!(err, "podssh serve: --revoked-keys {note}");
            }
            authorized.set_revoked(list);
        }
        Ok(())
    }

    /// The CAs of `file`. At the start, none is a refusal; at a SIGHUP, none
    /// (a missing file, or one with no key) trusts no CA, said in one line,
    /// and the set is taken even when it lets nobody in.
    fn read_cas(
        &self,
        file: &Path,
        authorized: &mut Authorized,
        err: &mut dyn Write,
        again: bool,
    ) -> Result<(), Refusal> {
        let shown = file.display().to_string();
        let text = match cache::read_own(file, Others::Read) {
            Ok(Some(text)) => text,
            Ok(None) if again => String::new(),
            Ok(None) => return Err(Refusal::config(format!("--trusted-user-ca-keys {shown}: no such file"))),
            Err(why) => {
                return Err(Refusal::config(format!(
                    "--trusted-user-ca-keys: {}",
                    crate::serve_keys::unread(file, why)
                )))
            }
        };
        let read = authorized.trust_cas_from(&text, &shown);
        for (n, why) in &read.bad {
            let _ = writeln!(err, "podssh serve: {shown}, line {n}: {why}: passed over");
        }
        if read.added > 0 || !read.bad.is_empty() {
            return Ok(());
        }
        if !again {
            return Err(Refusal::config(format!(
                "--trusted-user-ca-keys {shown}: no CA's public key in it, so no certificate could log in"
            )));
        }
        let _ =
            writeln!(err, "podssh serve: SIGHUP: --trusted-user-ca-keys {shown}: no CA now, so no certificate logs in");
        authorized.close();
        Ok(())
    }
}

/// The names of `--cert-principals`: whole names, split at commas.
fn principals(list: &str) -> Result<Vec<String>, Refusal> {
    let names: Vec<String> = list.split(',').map(str::to_string).collect();
    let bad = |n: &String| n.is_empty() || n.chars().any(|c| c.is_whitespace() || c.is_control());
    if names.iter().any(bad) {
        return Err(Refusal::usage(format!(
            "--cert-principals {list:?}: give names split by commas, with no blank and no empty name"
        )));
    }
    Ok(names)
}

// Unix's, as serve is: the modes are Unix's.
#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        let dir = std::env::temp_dir().join(format!("podssh-serve-cert-files-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn files(cas: Option<&Path>, revoked: Option<&Path>) -> CertFiles {
        let (cas, revoked) = (cas.map(Path::to_path_buf), revoked.map(Path::to_path_buf));
        CertFiles { cas, revoked, principals: vec!["deploy".into()], principals_from: ACCOUNT.into() }
    }

    fn public(path: &Path, text: &[u8]) {
        std::fs::write(path, text).unwrap();
        // Public files, as serve reads them, whatever the umask.
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    /// Each file that cannot be used refuses the set with 78, named; a CA
    /// file with a line that is no key passes it over, said.
    #[test]
    fn each_file_that_cannot_be_used_refuses_with_its_name() {
        let dir = scratch("refuse");
        let ca = podssh_ssh::keygen::generate(podssh_ssh::keygen::KeyKind::Ed25519, "ca").unwrap();
        let ca_line = ca.public_key().to_openssh().unwrap();
        let (cas, empty, krl, bad) = (dir.join("cas"), dir.join("empty"), dir.join("krl"), dir.join("bad"));
        std::fs::write(&cas, format!("# the CA\n{ca_line}\nnot a key\n")).unwrap();
        std::fs::write(&empty, "# nothing\n").unwrap();
        std::fs::write(&krl, b"SSHKRL\n\0\x00\x00\x00\x01\xff\xfe").unwrap();
        std::fs::write(&bad, "serial: 9-1\n").unwrap();
        // Public files, as serve reads them, whatever the umask.
        for file in [&cas, &empty, &krl, &bad] {
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let mut set = Authorized::new();
        let mut said = Vec::new();
        files(Some(&cas), None).read_into(&mut set, &mut said, false).expect("a CA");
        let said = String::from_utf8_lossy(&said);
        assert!(said.contains("line 3") && said.contains("passed over"), "{said}");
        assert_eq!(set.len(), 1);
        let cases = [
            (files(Some(&empty), None), "no CA's public key"),
            (files(Some(&dir.join("missing")), None), "no such file"),
            (files(None, Some(&krl)), "the KRL's header ends early"),
            (files(None, Some(&bad)), "line 1"),
        ];
        for (files, words) in cases {
            let refusal = files.read_into(&mut Authorized::new(), &mut Vec::new(), false).expect_err(words);
            assert_eq!(refusal.code, crate::exitmap::sysexits::EX_CONFIG, "{}", refusal.message);
            assert!(refusal.message.contains(words), "{words}: {}", refusal.message);
        }
        // A whole KRL is read, and its signature is said to be passed over.
        let signed = dir.join("signed");
        public(&signed, &signed_krl());
        let mut said = Vec::new();
        files(None, Some(&signed)).read_into(&mut Authorized::new(), &mut said, false).expect("a KRL");
        let said = String::from_utf8_lossy(&said);
        assert!(said.contains("--revoked-keys") && said.contains("signature is not checked"), "{said}");
        // A CA with no principal to check refuses the start.
        let none = CertFiles { principals: Vec::new(), ..files(Some(&cas), None) };
        let refusal = none.read_into(&mut Authorized::new(), &mut Vec::new(), false).expect_err("no principal");
        assert!(refusal.message.contains("--cert-principals"), "{}", refusal.message);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// At a SIGHUP, a CA file that is empty or gone trusts no CA: the set
    /// is taken, lets nobody in, and says so; at the start both refuse.
    #[test]
    fn a_reload_with_no_ca_trusts_none_and_is_taken() {
        let dir = scratch("reload");
        let ca = podssh_ssh::keygen::generate(podssh_ssh::keygen::KeyKind::Ed25519, "ca").unwrap();
        let cas = dir.join("cas");
        public(&cas, format!("{}\n", ca.public_key().to_openssh().unwrap()).as_bytes());
        let mut set = Authorized::new();
        files(Some(&cas), None).read_into(&mut set, &mut Vec::new(), false).expect("a CA");
        assert_eq!(set.len(), 1);
        for text in [Some(&b"# the CA is out\n"[..]), None] {
            match text {
                Some(text) => public(&cas, text),
                None => std::fs::remove_file(&cas).unwrap(),
            }
            let mut again = Authorized::new();
            let mut said = Vec::new();
            files(Some(&cas), None).read_into(&mut again, &mut said, true).expect("taken");
            let said = String::from_utf8_lossy(&said);
            assert!(said.contains("no CA now"), "{said}");
            assert_eq!(again.len(), 0, "{said}");
            assert!(!again.is_empty(), "a closed set is taken: {said}");
            assert!(files(Some(&cas), None).read_into(&mut Authorized::new(), &mut Vec::new(), false).is_err());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A KRL of PROTOCOL.krl with no entry and a signature section.
    fn signed_krl() -> Vec<u8> {
        let mut krl = b"SSHKRL\n\0\0\0\0\x01".to_vec();
        krl.extend([0u8; 24]);
        krl.extend([0u8; 8]);
        krl.extend([4, 0, 0, 0, 3]);
        krl.extend(b"key");
        krl.extend([0, 0, 0, 3]);
        krl.extend(b"sig");
        krl
    }

    #[test]
    fn cert_principals_are_whole_names() {
        assert_eq!(principals("deploy,ops").unwrap(), ["deploy", "ops"]);
        for bad in ["", "deploy,", ",ops", "de ploy", "a\tb"] {
            assert_eq!(principals(bad).expect_err(bad).code, crate::exit_codes::EXIT_USAGE, "{bad:?}");
        }
    }
}
