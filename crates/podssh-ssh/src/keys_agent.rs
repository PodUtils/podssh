//! The agent's identities, offered before the key files (a child of `keys`,
//! as it keeps the same record of what was offered). Its certificates go
//! before its plain keys (T-1100); with `IdentitiesOnly`, only those whose
//! key a key file holds. A certificate of `CertificateFile`, or of
//! `KEY-cert.pub` beside a key file, whose key the agent holds goes just
//! before that key: the agent signs it with the plain key, as OpenSSH's
//! client has it signed.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use russh::client::Handle;
use russh::keys::agent::AgentIdentity;
use russh::keys::{Certificate, HashAlg, PublicKey};
use tokio::time::Instant;

use super::cert_of::unix_now;
use super::{connect_agent, AgentState, PublicKeys};
use crate::answer::{within_signing, AgentTime, Timed};
use crate::auth::Step;
use crate::handler::Client;
use crate::known_hosts::{fingerprint, key_type};
use crate::options::Agent;
use crate::sk::signer::Announced;

/// The words of a line for a certificate that the agent holds.
const IN_AGENT: &str = "in the agent";

/// The time of an agent for the list of its keys: somebody may have to unlock
/// it first.
const LISTS: Duration = Duration::from_secs(30);
/// The same where nobody is there for that, and a key file can go on.
const LISTS_ALONE: Duration = Duration::from_secs(5);
/// An agent that was silent is not asked again for so long where a key file
/// can go on, as each login of a mux would wait for it anew. The question
/// stays open meanwhile: its answer, once somebody unlocked it, ends this.
const LEFT_ALONE: Duration = Duration::from_secs(300);

/// The agents that gave no answer, and since when.
static SILENT: Mutex<Vec<(Agent, Instant)>> = Mutex::new(Vec::new());

fn was_silent(agent: &Agent) -> bool {
    let mut silent = SILENT.lock().unwrap_or_else(PoisonError::into_inner);
    silent.retain(|(_, at)| at.elapsed() < LEFT_ALONE);
    silent.iter().any(|(its, _)| its == agent)
}

/// The place of the agent, for a line.
fn place(agent: &Agent) -> String {
    let named = match agent {
        Agent::Path(path) => Some(path.display().to_string()),
        _ => std::env::var_os("SSH_AUTH_SOCK").filter(|v| !v.is_empty()).map(|v| v.to_string_lossy().into_owned()),
    };
    named.map(|at| format!(" at {}", podssh_ws::text::one_line(&at))).unwrap_or_default()
}

impl PublicKeys {
    /// Offer the agent's next identity; `None` when the agent has none left
    /// (or none answered), and the key files go on.
    pub(super) async fn try_agent(&mut self, handle: &mut Handle<Client>, user: &str) -> Result<Option<Step>, String> {
        if let AgentState::NotTried = self.agent {
            self.agent = self.open_agent().await;
        }
        loop {
            let AgentState::Ready(_, ids) = &mut self.agent else { return Ok(None) };
            let Some(id) = ids.pop_front() else {
                self.agent = AgentState::Done;
                return Ok(None);
            };
            let key = match id {
                AgentIdentity::Certificate { certificate, .. } => {
                    if !self.certs.take(IN_AGENT, &certificate, unix_now(), &self.log) {
                        continue;
                    }
                    let shown = super::cert_of::shown(&certificate);
                    self.log.debug(&format!("offering the agent's certificate ({shown})"));
                    match self.agent_certificate(handle, user, certificate, None).await? {
                        Some(step) => return Ok(Some(step)),
                        None => continue,
                    }
                }
                AgentIdentity::PublicKey { key, .. } => key,
            };
            if self.offered.iter().any(|k| k.key_data() == key.key_data()) {
                continue;
            }
            // A certificate of a file for this key goes first; the key
            // comes back for the next turn, after its certificates. The
            // list judges each certificate by its own name.
            let file = self.file_keys.iter().find(|(_, k)| k.key_data() == key.key_data()).map(|(p, _)| p.clone());
            if let Some((from, cert)) = self.certs.next_for(file.as_deref(), key.key_data(), unix_now(), &self.log) {
                if let AgentState::Ready(_, ids) = &mut self.agent {
                    ids.push_front(AgentIdentity::PublicKey { key: key.clone(), comment: String::new() });
                }
                self.log.debug(&format!("offering the certificate {from} with the agent key {}", fingerprint(&key)));
                match self.agent_certificate(handle, user, cert, Some(key)).await? {
                    Some(step) => return Ok(Some(step)),
                    None => continue,
                }
            }
            if let Some(why) = self.accepted.refuses(&key) {
                self.log.verbose(&format!("skipped the agent key {}: {why}", fingerprint(&key)));
                continue;
            }
            let hash = self.hash_for(handle, &key, false).await;
            let AgentState::Ready(agent, _) = &mut self.agent else { return Ok(None) };
            self.log.debug(&format!("offering agent key {}", fingerprint(&key)));
            // The agent signs a key of a security key in its device: the
            // person touches it when the signature is due (T-229).
            let touch = crate::sk::is_sk(&key)
                .then(|| format!("Confirm user presence for key {} {}", key_type(&key), fingerprint(&key)));
            let mut announced = Announced { inner: agent, log: &self.log, line: touch };
            let time = Arc::new(Mutex::new(AgentTime::default()));
            let mut timed = Timed { inner: &mut announced, time: time.clone(), failed: None };
            let call = handle.authenticate_publickey_with(user, key.clone(), hash, &mut timed);
            let answer = within_signing(self.limit, &self.host, "the publickey request", &time, call).await?;
            // The agent failed, and the server refused the signature that
            // stood in for it: the next key goes on (T-285).
            if let Some(why) = timed.failed.take() {
                self.log.verbose(&format!("the agent could not sign: {why}"));
            }
            match answer {
                Ok(result) => {
                    self.offered.push(key);
                    return Ok(Some(Step::from(result)));
                }
                Err(e) => self.log.verbose(&format!("the agent could not sign: {}", podssh_ws::text::said(&e))),
            }
        }
    }

    /// The agent, and its identities in the order to offer them: each
    /// certificate before the plain keys, else in the agent's order; with
    /// `IdentitiesOnly`, those whose key a key file holds.
    async fn open_agent(&mut self) -> AgentState {
        let choice = self.agent_choice.clone();
        // Without a person, a file with a passphrase or a public half alone
        // cannot take the agent's place.
        let has_file = self.all_files.iter().any(|file| match self.can_prompt {
            true => file.exists(),
            false => crate::key_file::load(file, None).is_ok(),
        });
        if has_file && was_silent(&choice) {
            self.log.verbose("the SSH agent gave no answer a short time ago: this login does not ask it");
            return AgentState::Done;
        }
        // An agent that takes the question and never answers would hold the
        // login for ever.
        let asked = choice.clone();
        let ask = async move {
            let Some(mut agent) = connect_agent(&asked).await.map_err(|why| format!("no agent: {why}"))? else {
                return Ok(None);
            };
            let listed = agent.request_identities().await;
            let listed =
                listed.map_err(|e| format!("the agent did not list its keys: {}", podssh_ws::text::said(&e)))?;
            Ok::<_, String>(Some((agent, listed)))
        };
        let limit = if has_file && !self.can_prompt { LISTS_ALONE } else { LISTS };
        let mut answer = tokio::spawn(tokio::time::timeout(LEFT_ALONE, ask));
        let (agent, listed) = match tokio::time::timeout(limit, &mut answer).await {
            Ok(Ok(Ok(Ok(Some(ready))))) => ready,
            Ok(Ok(Ok(Ok(None)))) => return AgentState::Done,
            Ok(Ok(Ok(Err(why)))) => {
                self.log.verbose(&why);
                return AgentState::Done;
            }
            Ok(_) => return AgentState::Done,
            Err(_) => {
                SILENT.lock().unwrap_or_else(PoisonError::into_inner).push((choice.clone(), Instant::now()));
                let silent = choice.clone();
                tokio::spawn(async move {
                    if let Ok(Ok(_)) = answer.await {
                        SILENT.lock().unwrap_or_else(PoisonError::into_inner).retain(|(its, _)| *its != silent);
                    }
                });
                self.log.info(&format!(
                    "the SSH agent{} gave no answer within {} s: the login goes on without it",
                    place(&choice),
                    limit.as_secs()
                ));
                return AgentState::Done;
            }
        };
        // The keys of the key files: for IdentitiesOnly, and for the
        // certificates beside them, which the agent's key may sign.
        if self.identities_only || self.certs.beside() {
            self.file_keys = self.file_public_keys();
        }
        let only = self.identities_only;
        let files = &self.file_keys;
        let mut ids: Vec<AgentIdentity> = listed
            .into_iter()
            .filter(|id| !only || files.iter().any(|(_, k)| k.key_data() == id.public_key().key_data()))
            .collect();
        // A sort that keeps the order within each kind.
        ids.sort_by_key(|id| matches!(id, AgentIdentity::PublicKey { .. }));
        self.log.debug(&format!("the agent offers {} usable key(s) and certificate(s)", ids.len()));
        AgentState::Ready(agent, VecDeque::from(ids))
    }

    /// `cert` offered, and signed by the agent: as the agent's own
    /// certificate, or with `plain`, the agent's key that it holds, for a
    /// certificate of a file. `None`: not offered, or the agent did not sign;
    /// the next identity goes on.
    async fn agent_certificate(
        &mut self,
        handle: &mut Handle<Client>,
        user: &str,
        cert: Certificate,
        plain: Option<PublicKey>,
    ) -> Result<Option<Step>, String> {
        // `PubkeyAcceptedAlgorithms` judged the certificate when it was
        // taken (`Certs::take`), by its own name.
        let public = PublicKey::new(cert.public_key().clone(), "");
        let hash = self.hash_for(handle, &public, true).await;
        let AgentState::Ready(agent, _) = &mut self.agent else { return Ok(None) };
        let touch = crate::sk::is_sk(&public)
            .then(|| format!("Confirm user presence for key {} {}", key_type(&public), fingerprint(&public)));
        let mut as_key = AsKey { inner: agent, plain };
        let mut announced = Announced { inner: &mut as_key, log: &self.log, line: touch };
        let time = Arc::new(Mutex::new(AgentTime::default()));
        let mut timed = Timed { inner: &mut announced, time: time.clone(), failed: None };
        let call = handle.authenticate_certificate_with(user, cert, hash, &mut timed);
        let answer = within_signing(self.limit, &self.host, "the publickey request", &time, call).await?;
        if let Some(why) = timed.failed.take() {
            self.log.verbose(&format!("the agent could not sign: {why}"));
        }
        match answer {
            Ok(result) => {
                self.last_cert = Some(self.offered.len());
                Ok(Some(Step::from(result)))
            }
            Err(e) => {
                self.log.verbose(&format!("the agent could not sign: {}", podssh_ws::text::said(&e)));
                Ok(None)
            }
        }
    }

    /// The public halves of the key files, each with its path, for the
    /// agent's keys: from `FILE.pub`, else from an unencrypted `FILE`.
    fn file_public_keys(&self) -> Vec<(PathBuf, PublicKey)> {
        let mut out = Vec::new();
        for path in &self.all_files {
            let mut public_path = path.clone().into_os_string();
            public_path.push(".pub");
            if let Ok(k) = russh::keys::load_public_key(PathBuf::from(public_path)) {
                out.push((path.clone(), k));
            } else if let Ok(k) = crate::key_file::load(path, None) {
                out.push((path.clone(), k.public_key().clone()));
            }
        }
        out
    }
}

/// The agent, asked to sign a certificate of a file with `plain`, the key
/// that it holds: an agent finds a key by its blob, and holds no such
/// certificate. With no `plain`, the certificate goes as it is.
struct AsKey<'a, S> {
    inner: &'a mut S,
    plain: Option<PublicKey>,
}

impl<S> russh::Signer for AsKey<'_, S>
where
    S: russh::Signer + Send,
    S::Error: Send,
{
    type Error = S::Error;

    async fn auth_sign(
        &mut self,
        key: &AgentIdentity,
        hash_alg: Option<HashAlg>,
        to_sign: Vec<u8>,
    ) -> Result<Vec<u8>, Self::Error> {
        match self.plain.clone() {
            Some(plain) => {
                let held = AgentIdentity::PublicKey { key: plain, comment: String::new() };
                self.inner.auth_sign(&held, hash_alg, to_sign).await
            }
            None => self.inner.auth_sign(key, hash_alg, to_sign).await,
        }
    }
}

#[cfg(all(test, unix))]
#[path = "keys_agent_tests.rs"]
mod tests;
