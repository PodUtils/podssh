//! A key file of a security key (T-229), offered as [`PublicKeys`] offers a
//! key file: its user certificates first, each signed in the device
//! (T-1105), then the plain key. The probe comes first, and with no device
//! the key is skipped, with the reason, before the server sees it. Else the
//! device signs once the server took the key or the certificate; its time,
//! the touch included, does not count against the server's limit, and a
//! failure lets the next key go on.

use std::path::Path;
use std::sync::{Arc, Mutex};

use russh::client::Handle;
use russh::keys::PrivateKey;

use super::cert_of::unix_now;
use super::PublicKeys;
use crate::answer::{within_signing, AgentTime, Timed};
use crate::auth::Step;
use crate::handler::Client;
use crate::known_hosts::{fingerprint, key_type};
use crate::sk::signer::SkSigner;
use crate::sk::SkKey;

impl PublicKeys {
    /// The next certificate of the key file `path` of a security key, else
    /// its plain key. After a certificate the key file is held, so that its
    /// next certificate, or the plain key, goes in the next turn.
    pub(super) async fn try_security_key(
        &mut self,
        handle: &mut Handle<Client>,
        user: &str,
        path: &Path,
        key: &PrivateKey,
        security: SkKey,
    ) -> Result<Option<Step>, String> {
        let public = key.public_key().clone();
        // `PubkeyAcceptedAlgorithms` judged the certificate by its own name
        // when it was taken; the plain key's own name is judged here.
        let cert = self.certs.next_for(Some(path), public.key_data(), unix_now(), &self.log);
        if cert.is_none()
            && let Some(why) = self.accepted.refuses(&public)
        {
            self.log.verbose(&format!("skipped the key file {}: {why}", path.display()));
            return Ok(None);
        }
        if let Err(why) = crate::sk::probe(None) {
            self.log.verbose(&format!("skipped the key file {}: {why}", path.display()));
            self.skipped_sk.push(format!("{}: {why}", path.display()));
            return Ok(None);
        }
        let shown = format!("{} {}", key_type(&public), fingerprint(&public));
        let may_ask = self.can_prompt;
        let mut signer = SkSigner { key: security, log: self.log.clone(), shown: shown.clone(), may_ask };
        let time = Arc::new(Mutex::new(AgentTime::default()));
        let mut timed = Timed { inner: &mut signer, time: time.clone(), failed: None };
        let certified = cert.is_some();
        let answer = match cert {
            Some((from, cert)) => {
                self.log.debug(&format!("offering the certificate {from} of the security key {}", path.display()));
                // The device signs the request of the certificate as it signs
                // the key's: its signature is the key's own algorithm.
                let call = handle.authenticate_certificate_with(user, cert, None, &mut timed);
                within_signing(self.limit, &self.host, "the publickey request", &time, call).await?
            }
            None => {
                self.log.debug(&format!("offering {shown} of the security key {}", path.display()));
                let call = handle.authenticate_publickey_with(user, public.clone(), None, &mut timed);
                within_signing(self.limit, &self.host, "the publickey request", &time, call).await?
            }
        };
        if let Some(why) = timed.failed.take() {
            self.log.info(&format!("the security key of {} did not sign: {why}", path.display()));
        }
        if certified {
            // A success is the certificate's, which no signature at once
            // repeats (T-664); the key comes back for the next turn.
            self.last_cert = Some(self.offered.len());
            self.held = Some((path.to_path_buf(), key.clone()));
        } else {
            self.offered.push(public);
        }
        match answer {
            Ok(result) => Ok(Some(Step::from(result))),
            Err(e) => Err(format!("public key authentication failed: {}", podssh_ws::text::said(&e))),
        }
    }
}
