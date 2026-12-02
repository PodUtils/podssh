//! Public keys to offer, one per attempt: an agent's keys first, then key
//! files, each key at most once (a key both in the agent and on disk is
//! offered once). With `IdentitiesOnly`, agent keys are offered only when they
//! match a configured key file. A key file of a security key signs in its
//! device, after a probe of the way to it (T-229); a key file of a TPM
//! signs in the TPM, after a probe of it (T-839). A user certificate of a
//! key goes just before that key (T-1100).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::Handle;
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::agent::AgentIdentity;
use russh::keys::{HashAlg, PrivateKey, PublicKey};

use crate::answer::{within, within_signing, AgentTime, Timed};
use crate::auth::Step;
use crate::credential_store::{self, Target};
use crate::handler::Client;
use crate::log::Log;
use crate::options::{Agent, Options};
use crate::prompt::{self, PromptError};
use crate::remember::Remembered;
use crate::rsa_key::{self, RsaSigner, SignError};
use crate::sk::signer::SkSigner;
use crate::sk::SkKey;

type DynAgent = AgentClient<Box<dyn AgentStream + Send + Unpin + 'static>>;

// The key that a host took last, signed in the first request (T-664).
#[path = "keys_at_once.rs"]
mod at_once;
// A key file sealed to a TPM (T-839).
#[path = "keys_tpm.rs"]
mod tpm_key;
// What the key files say of themselves (T-958, T-959).
#[path = "keys_words.rs"]
mod words;
// The user certificates that go before their keys (T-1100).
#[path = "keys_cert.rs"]
mod cert_of;
// The agent's keys and certificates, offered first.
#[path = "keys_agent.rs"]
mod agent_ids;
use words::{no_key, not_a_file, skipped_lines, warn_if_readable_by_others};

enum AgentState {
    NotTried,
    Ready(DynAgent, VecDeque<AgentIdentity>),
    Done,
}

pub(crate) struct PublicKeys {
    files: VecDeque<PathBuf>,
    all_files: Vec<PathBuf>,
    identities_only: bool,
    agent_choice: Agent,
    agent: AgentState,
    can_prompt: bool,
    passphrase_tries: u32,
    log: Arc<Log>,
    offered: Vec<PublicKey>,
    /// The user certificates of `CertificateFile` and beside the key files.
    certs: cert_of::Certs,
    /// The key file whose certificate went last: its next certificate, or
    /// itself, goes next.
    held: Option<(PathBuf, PrivateKey)>,
    /// The keys of the key files, for the agent's keys that they hold.
    file_keys: Vec<(PathBuf, PublicKey)>,
    /// `offered.len()` when a certificate went last: a success then is the
    /// certificate's, which no signature at once can repeat (T-664).
    last_cert: Option<usize>,
    rsa_hash: Option<Option<HashAlg>>,
    /// Each encrypted key that was not opened, and why: BatchMode, no one
    /// to ask, or how SSH_ASKPASS failed.
    skipped_encrypted: Vec<(PathBuf, String)>,
    /// The key files of security keys that no device could sign with, and
    /// why.
    skipped_sk: Vec<String>,
    /// The key files of a TPM that no TPM here could sign with, and why.
    skipped_tpm: Vec<String>,
    /// The limit on each answer of the server (`ConnectTimeout`), and the
    /// host's name for its message.
    limit: Duration,
    host: String,
    /// The keys that a passphrase opened earlier in this run.
    remembered: Option<Remembered>,
    /// `PubkeyAcceptedAlgorithms` and `RequiredRSASize` (T-505): a key that
    /// they refuse is not offered.
    accepted: crate::algorithms::UserKeys,
}

impl PublicKeys {
    pub fn new(opts: &Options, host: &str, log: Arc<Log>) -> Self {
        let accepted = crate::algorithms::UserKeys::of(&opts.algorithms);
        let certs = cert_of::Certs::read(&opts.certificate_files, accepted.clone(), &log);
        PublicKeys {
            files: opts.identity_files.iter().cloned().collect(),
            all_files: opts.identity_files.clone(),
            identities_only: opts.identities_only,
            agent_choice: opts.agent.clone(),
            agent: AgentState::NotTried,
            can_prompt: !opts.batch_mode,
            passphrase_tries: opts.password_prompts.max(1),
            remembered: opts.remembered.clone(),
            log,
            offered: Vec::new(),
            certs,
            held: None,
            file_keys: Vec::new(),
            last_cert: None,
            rsa_hash: None,
            skipped_encrypted: Vec::new(),
            skipped_sk: Vec::new(),
            skipped_tpm: Vec::new(),
            limit: opts.connect_timeout,
            host: host.to_string(),
            accepted,
        }
    }

    /// Offer the next key; `Exhausted` when none is left.
    pub async fn try_next(&mut self, handle: &mut Handle<Client>, user: &str) -> Result<Step, String> {
        if let Some(step) = self.try_agent(handle, user).await? {
            return Ok(step);
        }
        loop {
            let (path, key) = match self.held.take() {
                Some(held) => held,
                None => {
                    let Some(path) = self.files.pop_front() else { break };
                    if crate::tpm::is_key_file(&path) {
                        match self.try_tpm_key(handle, user, &path).await? {
                            Some(step) => return Ok(step),
                            None => continue,
                        }
                    }
                    let Some(key) = self.load(&path).await else { continue };
                    (path, key)
                }
            };
            let public = key.public_key().clone();
            if self.offered.iter().any(|k| k.key_data() == public.key_data()) {
                continue;
            }
            if let Some(security) = SkKey::of(key.key_data()) {
                match self.try_security_key(handle, user, &path, security, public).await? {
                    Some(step) => return Ok(step),
                    None => continue,
                }
            }
            // Its certificates first, each in a turn of its own: a list
            // that refuses the plain key may take its certificate.
            if let Some(step) = self.try_file_certificate(handle, user, &path, &key).await? {
                self.held = Some((path, key));
                return Ok(step);
            }
            if let Some(why) = self.accepted.refuses(&public) {
                self.log.verbose(&format!("skipped the key file {}: {why}", path.display()));
                continue;
            }
            let hash = self.hash_for(handle, &public, false).await;
            let result = match rsa_key::russh_key(key, hash) {
                Ok(key) => {
                    let kind = crate::known_hosts::key_type(&public);
                    self.log.debug(&format!("offering {kind} key {}", path.display()));
                    let call = handle.authenticate_publickey(user, key);
                    within(self.limit, &self.host, "the publickey request", call)
                        .await?
                        .map_err(|e| format!("public key authentication failed: {}", podssh_ws::text::said(&e)))?
                }
                // An RSA key signs through aws-lc-rs, never through the
                // `rsa` crate, and never with SHA-1 (T-257). Each refusal
                // comes before the request: russh waits for the signature
                // of a key that the server took, whatever else comes.
                Err(key) => {
                    let mut signer = match RsaSigner::of(&key) {
                        Ok(signer) => signer,
                        Err(why) => {
                            self.log.info(&format!("could not use the key file {}: {why}", path.display()));
                            continue;
                        }
                    };
                    drop(key);
                    if hash.is_none() {
                        self.log.info(&format!("skipped the key file {}: {}", path.display(), SignError::Sha1));
                        continue;
                    }
                    self.log.debug(&format!("offering rsa key {}", path.display()));
                    let call = handle.authenticate_publickey_with(user, public.clone(), hash, &mut signer);
                    within(self.limit, &self.host, "the publickey request", call)
                        .await?
                        .map_err(|e| format!("public key authentication failed: {}", podssh_ws::text::said(&e)))?
                }
            };
            self.offered.push(public);
            return Ok(Step::from(result));
        }
        self.certs.say_unpaired(&self.log);
        Ok(Step::Exhausted)
    }

    /// What to add to a final "Permission denied" message.
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if self.offered.is_empty() {
            // A file that is not there says so: `-i` with a wrong path is
            // the usual cause, and the bare name hides it.
            let shown = |p: &PathBuf| match std::fs::metadata(p) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => format!("{} (no such file)", p.display()),
                _ => p.display().to_string(),
            };
            let files: Vec<String> = self.all_files.iter().map(shown).collect();
            notes.push(if files.is_empty() {
                "no key was offered: no key file is configured and no agent answered; use -i FILE".to_string()
            } else {
                format!(
                    "no key was offered: no agent answered and none of these could be used: {}; use -i FILE",
                    files.join(", ")
                )
            });
        }
        notes.extend(skipped_lines(&self.skipped_encrypted));
        if !self.skipped_sk.is_empty() {
            notes.push(format!("skipped the key(s) of a security key: {}", self.skipped_sk.join("; ")));
        }
        if !self.skipped_tpm.is_empty() {
            notes.push(format!("skipped the key(s) sealed to a TPM: {}", self.skipped_tpm.join("; ")));
        }
        notes
    }

    /// A key file of a security key: the probe first, and with no device the
    /// key is skipped, with the reason, before the server sees it. Else the
    /// device signs once the server took the key; its time, the touch
    /// included, does not count against the server's limit, and a failure
    /// lets the next key go on.
    async fn try_security_key(
        &mut self,
        handle: &mut Handle<Client>,
        user: &str,
        path: &Path,
        key: SkKey,
        public: PublicKey,
    ) -> Result<Option<Step>, String> {
        if let Some(why) = self.accepted.refuses(&public) {
            self.log.verbose(&format!("skipped the key file {}: {why}", path.display()));
            return Ok(None);
        }
        if let Err(why) = crate::sk::probe(None) {
            self.log.verbose(&format!("skipped the key file {}: {why}", path.display()));
            self.skipped_sk.push(format!("{}: {why}", path.display()));
            return Ok(None);
        }
        let shown = format!("{} {}", crate::known_hosts::key_type(&public), crate::known_hosts::fingerprint(&public));
        self.log.debug(&format!("offering {shown} of the security key {}", path.display()));
        let mut signer = SkSigner { key, log: self.log.clone(), shown, may_ask: self.can_prompt };
        let time = Arc::new(Mutex::new(AgentTime::default()));
        let mut timed = Timed { inner: &mut signer, time: time.clone(), failed: None };
        let call = handle.authenticate_publickey_with(user, public.clone(), None, &mut timed);
        let answer = within_signing(self.limit, &self.host, "the publickey request", &time, call).await?;
        if let Some(why) = timed.failed.take() {
            self.log.info(&format!("the security key of {} did not sign: {why}", path.display()));
        }
        self.offered.push(public);
        match answer {
            Ok(result) => Ok(Some(Step::from(result))),
            Err(e) => Err(format!("public key authentication failed: {}", podssh_ws::text::said(&e))),
        }
    }

    /// The hash for an RSA signature: the best the server lists, else
    /// SHA-512. `None`, SHA-1, only when the server lists nothing better: an
    /// agent may sign with it, a key file never does (T-257). A list of
    /// `PubkeyAcceptedAlgorithms` that does not take it gives its own
    /// (T-505); of a `certificate` of `key`, by the names of RSA's
    /// certificates.
    async fn hash_for(&mut self, handle: &Handle<Client>, key: &PublicKey, certificate: bool) -> Option<HashAlg> {
        if !key.algorithm().is_rsa() {
            return None;
        }
        if self.rsa_hash.is_none() {
            self.rsa_hash = Some(match handle.best_supported_rsa_hash().await {
                Ok(Some(best)) => best,
                _ => Some(HashAlg::Sha512),
            });
        }
        self.accepted.rsa_hash(self.rsa_hash.flatten(), certificate)
    }

    async fn load(&mut self, path: &Path) -> Option<PrivateKey> {
        if !path.exists() {
            self.log.debug(&format!("no key file at {}", path.display()));
            return None;
        }
        // What the path is comes before its mode: a directory is no key
        // file, whoever may read it.
        if let Some(why) = not_a_file(path) {
            self.log.info(&format!("could not use the key file {}: {why}", path.display()));
            return None;
        }
        // The mode is said of a private key alone: a public key or a text
        // that is no key is said as what it is (T-1044).
        let loaded = crate::key_file::load(path, None);
        if matches!(loaded, Ok(_) | Err(russh::keys::Error::KeyIsEncrypted)) {
            warn_if_readable_by_others(path, &self.log);
        }
        match loaded {
            Ok(key) => Some(key),
            // Opened earlier in this run: no second question.
            Err(russh::keys::Error::KeyIsEncrypted) if self.kept(path).is_some() => self.kept(path),
            Err(russh::keys::Error::KeyIsEncrypted) => self.decrypt(path).await,
            Err(e) => {
                self.log.info(&format!("could not use the key file {}: {}", path.display(), no_key(path, &e)));
                None
            }
        }
    }

    /// The key of `path` that a passphrase opened earlier in this run.
    fn kept(&self, path: &Path) -> Option<PrivateKey> {
        self.remembered.as_ref().and_then(|memory| memory.key(path))
    }

    async fn decrypt(&mut self, path: &Path) -> Option<PrivateKey> {
        // The passphrase that podssh agent keeps (T-228): BatchMode forbids
        // a prompt, not this. One that does not open the key is forgotten.
        let target = Target::passphrase(path);
        if let Some(stored) = credential_store::stored(&self.agent_choice, &target, &self.log).await {
            match crate::key_file::load(path, Some(stored.as_str())) {
                Ok(key) => {
                    if let Some(memory) = &self.remembered {
                        memory.keep_key(path, &key);
                    }
                    return Some(key);
                }
                Err(_) => credential_store::forget(&self.agent_choice, &target, &self.log).await,
            }
        }
        if !self.can_prompt || !prompt::can_ask() {
            self.skipped_encrypted.push((path.to_path_buf(), prompt::why_not_asked(!self.can_prompt)));
            return None;
        }
        for _ in 0..self.passphrase_tries {
            let text = format!("Enter passphrase for key '{}': ", path.display());
            let answer = tokio::task::spawn_blocking(move || prompt::ask(&text, false))
                .await
                .unwrap_or(Err(PromptError::Failed("the prompt thread failed".into())));
            match answer {
                Ok(p) if p.is_empty() => return None,
                Ok(p) => match crate::key_file::load(path, Some(p.as_str())) {
                    Ok(key) => {
                        if let Some(memory) = &self.remembered {
                            memory.keep_key(path, &key);
                        }
                        return Some(key);
                    }
                    Err(_) => self.log.info(&format!("Bad passphrase for {}.", path.display())),
                },
                // How the question failed goes into the final lines: an
                // SSH_ASKPASS that exited 1 is the cause, not the key.
                Err(e) => {
                    self.skipped_encrypted.push((path.to_path_buf(), podssh_ws::text::said(&e)));
                    return None;
                }
            }
        }
        None
    }
}

/// The keys that the agent of `choice` holds: none when no agent runs (for
/// `podssh keygen -Y sign`, T-020).
pub async fn agent_keys(choice: &Agent) -> Result<Vec<PublicKey>, String> {
    held_keys(choice).await.map(Option::unwrap_or_default)
}

/// The keys that the agent of `choice` holds, `None` when no agent runs:
/// a line can then say that none runs, not that it lacks a key (T-971).
pub async fn held_keys(choice: &Agent) -> Result<Option<Vec<PublicKey>>, String> {
    let Some(mut agent) = connect_agent(choice).await? else { return Ok(None) };
    let held = agent.request_identities().await.map_err(|e| podssh_ws::text::said(&e))?;
    Ok(Some(held.iter().map(|id| id.public_key().into_owned()).collect()))
}

/// The agent of `choice`, or `None` when none runs: for the login, and
/// for each agent channel of `-A` (T-036).
pub(crate) async fn connect_agent(choice: &Agent) -> Result<Option<DynAgent>, String> {
    match choice {
        Agent::Off => Ok(None),
        #[cfg(unix)]
        Agent::FromEnvironment => {
            if std::env::var_os("SSH_AUTH_SOCK").is_none_or(|v| v.is_empty()) {
                return Ok(None);
            }
            AgentClient::connect_env().await.map(|a| Some(a.dynamic())).map_err(|e| podssh_ws::text::said(&e))
        }
        #[cfg(unix)]
        Agent::Path(path) => {
            AgentClient::connect_uds(path).await.map(|a| Some(a.dynamic())).map_err(|e| podssh_ws::text::said(&e))
        }
        #[cfg(windows)]
        Agent::FromEnvironment => {
            let pipe = std::env::var_os("SSH_AUTH_SOCK")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| r"\\.\pipe\openssh-ssh-agent".into());
            if let Ok(a) = AgentClient::connect_named_pipe(&pipe).await {
                return Ok(Some(a.dynamic()));
            }
            // The stream to Pageant opens when no Pageant runs, and closes
            // at the first request: ask for its window first.
            if !pageant::wmmessage::is_pageant_running() {
                return Ok(None);
            }
            match AgentClient::connect_pageant().await {
                Ok(a) => Ok(Some(a.dynamic())),
                Err(_) => Ok(None),
            }
        }
        #[cfg(windows)]
        Agent::Path(path) => AgentClient::connect_named_pipe(path)
            .await
            .map(|a| Some(a.dynamic()))
            .map_err(|e| podssh_ws::text::said(&e)),
    }
}
