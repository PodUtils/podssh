//! The logins of a user certificate (T-1078), apart from `auth.rs` so that
//! each file stays short: a certificate of a CA that `--trusted-user-ca-keys`
//! or a `cert-authority` line names logs in under the rules that the line
//! and the certificate give together (`user_cert.rs`). Each refusal is said
//! on serve's stderr and in the audit log, with the certificate's key, key
//! ID, serial and CA, as the client hears only "Permission denied". After
//! the certificate, a login ends as a key's: the flags of a security key,
//! the one-time code with `--totp`, the server's table.

use std::sync::Arc;

use russh::keys::ssh_key::HashAlg;
use russh::keys::{Certificate, PublicKey};
use russh::server::{Auth, VerifiedCertificate};

use super::auth::is_sk;
use super::Served;
use crate::server::audit::Verdict;
use crate::server::authorized::Admission;
use crate::server::rules::Context;
use crate::server::Rules;

/// The audit log's words for a certificate whose CA nothing trusts.
const UNTRUSTED: &str = "a certificate of a CA that serve does not trust";

/// The key of `cert`, by its fingerprint.
fn key_of(cert: &Certificate) -> String {
    crate::known_hosts::fingerprint(&PublicKey::new(cert.public_key().clone(), ""))
}

/// `cert` in serve's lines: its key, key ID, serial and CA. A key ID is the
/// CA's text, so it is quoted and bounded.
fn said(cert: &Certificate) -> String {
    let id: String = cert.key_id().chars().take(64).collect();
    let ca = cert.signature_key().fingerprint(HashAlg::Sha256);
    format!("{} (certificate ID {id:?}, serial {}, CA {ca})", key_of(cert), cert.serial())
}

impl Served {
    /// The rules under which `cert` logs in now, or why not, each reason
    /// said. The login name selects nothing: the principal is the
    /// account's (`user_cert.rs`).
    pub(super) fn admit_certificate(&self, cert: &Certificate) -> Result<Arc<Rules>, String> {
        match self.authorized.admit_certificate(cert, &Context::now(self.settings.peer)) {
            Admission::Admitted(rules) => Ok(rules),
            Admission::Unlisted => {
                self.settings.say(&format!("key {} refused: {UNTRUSTED}", said(cert)));
                Err(UNTRUSTED.to_string())
            }
            Admission::Refused(reasons) => {
                let who = said(cert);
                for why in &reasons {
                    self.settings.say(&format!("key {who} refused: {why}"));
                }
                Err(reasons.join("; "))
            }
        }
    }

    /// A certificate offered before the client signs: one that would not
    /// log in now is refused, so the client tries its next key.
    pub(super) fn offered_certificate(&self, user: &str, cert: &Certificate) -> Auth {
        match self.admit_certificate(cert) {
            Ok(_) => Auth::Accept,
            Err(why) => {
                self.trail.auth(Verdict::Refused, user, Some(&key_of(cert)), "publickey", Some(&why));
                Auth::reject()
            }
        }
    }

    /// A certificate whose key signed the request, and whose CA's signature
    /// russh verified. As a key: a shared shell's name lets it attach; else
    /// it is in the server's table before it is checked (T-842), and its
    /// rules hold for the whole connection.
    pub(super) fn verified_certificate(&mut self, user: &str, verified: VerifiedCertificate<'_>) -> Auth {
        let cert = verified.certificate;
        let key = PublicKey::new(cert.public_key().clone(), "");
        let who = key_of(cert);
        if let Some(auth) = self.ended_or_shared(user, &who, &key, Some(cert)) {
            return auth;
        }
        self.conn.log_in_certificate(cert);
        let rules = match self.admit_certificate(cert) {
            Ok(rules) => rules,
            Err(why) => {
                self.trail.auth(Verdict::Refused, user, Some(&who), "publickey", Some(&why));
                self.conn.log_out();
                return Auth::reject();
            }
        };
        if let Some(principal) = rules.principal.as_deref() {
            self.settings.say(&format!("key {}: the certificate's principal {principal:?} is taken", said(cert)));
        }
        self.passed(user, rules, who, is_sk(&key), verified.sk_flags)
    }
}
