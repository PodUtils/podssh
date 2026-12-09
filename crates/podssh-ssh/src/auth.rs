//! The authentication chain.
//!
//! `none` first, which tells podssh what the server accepts (and is enough on
//! a server that wants nothing); in its place, the signature of the key that
//! this host took last, with no query before it, whose answer tells the same
//! (T-664, [`crate::accepted`]). Then the methods of `PreferredAuthentications`
//! in order, each only while the server still lists it: public keys (agent,
//! then key files), keyboard-interactive, password. A partial success (a
//! server that wants two methods) carries on with the methods the server names
//! next. Methods that need a person are skipped, with a note, when there is
//! nobody to ask; the final refusal says what was tried and what would help.

use std::sync::Arc;

use russh::client::{AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::MethodKind;

use crate::answer::within;
use crate::credential_store::{self, Target};
use crate::handler::Client;
use crate::keys::PublicKeys;
use crate::log::Log;
use crate::options::{Method, Options};
use crate::prompt::{self, PromptError};

/// The result of one attempt.
pub(crate) enum Step {
    Success,
    /// Refused; the server lists what may continue.
    Failure {
        remaining: Vec<MethodKind>,
        partial: bool,
    },
    /// This method has nothing left to try.
    Exhausted,
}

impl From<AuthResult> for Step {
    fn from(r: AuthResult) -> Self {
        match r {
            AuthResult::Success => Step::Success,
            AuthResult::Failure { remaining_methods, partial_success } => {
                Step::Failure { remaining: remaining_methods.iter().copied().collect(), partial: partial_success }
            }
        }
    }
}

fn kind(m: Method) -> MethodKind {
    match m {
        Method::PublicKey => MethodKind::PublicKey,
        Method::KeyboardInteractive => MethodKind::KeyboardInteractive,
        Method::Password => MethodKind::Password,
    }
}

fn kind_name(k: &MethodKind) -> &'static str {
    k.into()
}

/// Why a login failed: the server refused each method, or the exchange
/// broke (no answer in time, a closed connection). A script tells the two
/// apart by the exit code of `cp` (77 and 69).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// Each method that both sides have was refused.
    Refused(String),
    /// The exchange did not reach an answer.
    Broke(String),
}

impl From<String> for AuthError {
    fn from(message: String) -> Self {
        AuthError::Broke(message)
    }
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::Refused(m) | AuthError::Broke(m) => write!(f, "{m}"),
        }
    }
}

/// Log in as `user` on the host called `host` in prompts, at `port`: the
/// method that let the user in (`none` when the server asked for none). On
/// failure, the message to print, and whether the server refused.
pub async fn authenticate(
    handle: &mut Handle<Client>,
    user: &str,
    host: &str,
    port: u16,
    opts: &Options,
    log: &Arc<Log>,
) -> Result<&'static str, AuthError> {
    // The key of a password that podssh agent keeps (T-228).
    let stored = Target::password(user, host, port);
    let limit = opts.connect_timeout;
    let mut keys = PublicKeys::new(opts, host, log.clone());
    // This host, by its host key, in the record of the keys that hosts took
    // (T-664).
    let id = handle.agent_session_binding().map(|binding| crate::accepted::host_id(user, binding.host_key()));
    let mut allowed: Vec<MethodKind> = match at_once(handle, user, id.as_deref(), opts, &mut keys, log).await? {
        Some(Step::Success) => return Ok(Method::PublicKey.name()),
        // Its answer lists what the server takes, as `none`'s would.
        Some(Step::Failure { remaining, .. }) => remaining,
        Some(Step::Exhausted) | None => {
            let none = within(limit, host, "the first request to log in", handle.authenticate_none(user)).await?;
            match none {
                Ok(AuthResult::Success) => return Ok("none"),
                Ok(AuthResult::Failure { remaining_methods, .. }) => remaining_methods.iter().copied().collect(),
                Err(e) => {
                    return Err(AuthError::Broke(format!(
                        "authentication failed before it started: {}",
                        podssh_ws::text::said(&e)
                    )))
                }
            }
        }
    };
    log.debug(&format!("the server accepts: {}", allowed.iter().map(kind_name).collect::<Vec<_>>().join(",")));
    // The first list, for the refusal: `allowed` changes in the loop.
    let first_allowed = allowed.clone();
    // The last list that was not empty, for the refusal: a connection that
    // the server closed (after too many failures) ends with none (T-1237).
    let mut listed = allowed.clone();
    let mut exhausted: Vec<Method> = Vec::new();
    let mut kbd_rounds = 0u32;
    let mut password_tries = 0u32;
    let mut tally = Tally::default();
    loop {
        let next = opts.methods.iter().copied().find(|m| allowed.contains(&kind(*m)) && !exhausted.contains(m));
        let Some(method) = next else { break };
        let step = match method {
            Method::PublicKey => keys.try_next(handle, user).await?,
            Method::KeyboardInteractive => {
                kbd_rounds += 1;
                match turn(kbd_rounds, opts.password_prompts) {
                    None => Step::Exhausted,
                    Some(_) => keyboard_interactive(handle, user, host, &stored, opts, log, &mut tally.notes).await?,
                }
            }
            Method::Password => {
                password_tries += 1;
                match turn(password_tries, opts.password_prompts) {
                    None => Step::Exhausted,
                    Some(_) => password(handle, user, host, &stored, opts, log, &mut tally).await?,
                }
            }
        };
        match step {
            Step::Success => {
                remember(id.as_deref(), method, &keys);
                return Ok(method.name());
            }
            Step::Failure { remaining, partial } => {
                if partial {
                    log.verbose(&format!("{} accepted; the server asks for another method", method.name()));
                    remember(id.as_deref(), method, &keys);
                }
                if !remaining.is_empty() {
                    listed.clone_from(&remaining);
                }
                allowed = remaining;
            }
            Step::Exhausted => exhausted.push(method),
        }
    }
    let mut notes = tally.notes;
    if tally.refused_typed > 0 {
        notes.push(refused_typed(tally.refused_typed));
    }
    notes.extend(key_notes(&opts.methods, &first_allowed, opts.publickey_off.as_deref(), keys.notes()));
    // The server's last list, as OpenSSH names it: an empty one is a closed
    // connection's, never the server's word.
    let shown = if allowed.is_empty() { &listed } else { &allowed };
    let mut message =
        format!("{user}@{host}: Permission denied ({}).", shown.iter().map(kind_name).collect::<Vec<_>>().join(","));
    for note in notes {
        message.push_str("\n  ");
        message.push_str(&note);
    }
    Err(AuthError::Refused(message))
}

/// What a login says at its end, gathered on the way: the notes of the
/// methods, and the count of typed passwords that the server refused.
#[derive(Default)]
struct Tally {
    notes: Vec<String>,
    refused_typed: u32,
}

/// What the `n`th call (from 1) of password or keyboard-interactive may do
/// under `NumberOfPasswordPrompts` (T-1237): `None`, no call; else whether
/// it may ask a person. As OpenSSH, as many questions as `prompts` and none
/// with 0; one call goes with 0 too, for a password that asks nobody
/// (podssh agent's, or this run's).
fn turn(n: u32, prompts: u32) -> Option<bool> {
    (n <= prompts.max(1)).then_some(prompts > 0)
}

/// Why no person is asked for a password or an answer.
fn why_not_asked(opts: &Options) -> String {
    if opts.password_prompts == 0 {
        "NumberOfPasswordPrompts is 0, which asks no question".into()
    } else {
        prompt::why_not_asked(opts.batch_mode)
    }
}

/// The note of the passwords typed that the server refused.
fn refused_typed(n: u32) -> String {
    match n {
        1 => "password was refused: the server did not take the password typed".into(),
        n => format!("password was refused: the server took none of the {n} passwords typed"),
    }
}

/// The key that this host took last, signed in the first request, with no
/// `none` and no query before it (T-664). Only when publickey is the first
/// method, and the key is a file here that signs with no question; `None`
/// sent nothing. A refusal forgets the key, and the usual way follows.
async fn at_once(
    handle: &mut Handle<Client>,
    user: &str,
    id: Option<&str>,
    opts: &Options,
    keys: &mut PublicKeys,
    log: &Log,
) -> Result<Option<Step>, AuthError> {
    let (Some(id), Some(Method::PublicKey)) = (id, opts.methods.first()) else { return Ok(None) };
    let fingerprint = match crate::accepted::last(id) {
        Ok(Some(fingerprint)) => fingerprint,
        Ok(None) => return Ok(None),
        Err(why) => {
            log.verbose(&why);
            return Ok(None);
        }
    };
    let step = keys.try_at_once(handle, user, &fingerprint).await?;
    match &step {
        Some(Step::Success) => crate::accepted::took(id, &fingerprint),
        Some(Step::Failure { partial: true, .. }) => {
            log.verbose("publickey accepted; the server asks for another method");
            crate::accepted::took(id, &fingerprint);
        }
        Some(Step::Failure { .. }) => {
            log.verbose("the host refused the key that it took last; the usual way follows");
            crate::accepted::refused(id);
        }
        Some(Step::Exhausted) | None => {}
    }
    Ok(step)
}

/// The key that a success of publickey used, kept for this host's next login
/// (T-664).
fn remember(id: Option<&str>, method: Method, keys: &PublicKeys) {
    if let (Some(id), Method::PublicKey, Some(key)) = (id, method, keys.last_offered()) {
        crate::accepted::took(id, &crate::known_hosts::fingerprint(key));
    }
}

/// The notes about keys for a refusal. They name keys only when publickey was
/// among the methods and the server accepted it at first: else `-i FILE`
/// cannot help (GitHub #7). A method that the user turned off gets one true
/// note instead.
pub(crate) fn key_notes(
    methods: &[Method],
    server: &[MethodKind],
    off: Option<&str>,
    keys: Vec<String>,
) -> Vec<String> {
    if !methods.contains(&Method::PublicKey) {
        return off.map(|why| vec![format!("publickey was not tried: {why}")]).unwrap_or_default();
    }
    if !server.contains(&MethodKind::PublicKey) {
        return Vec::new();
    }
    keys
}

/// Ask on a blocking thread, so the relay is still read while the user types.
async fn ask(text: String, echo: bool) -> Result<zeroize::Zeroizing<String>, PromptError> {
    tokio::task::spawn_blocking(move || prompt::ask(&text, echo))
        .await
        .unwrap_or(Err(PromptError::Failed("the prompt thread failed".into())))
}

async fn keyboard_interactive(
    handle: &mut Handle<Client>,
    user: &str,
    host: &str,
    target: &Target,
    opts: &Options,
    log: &Log,
    notes: &mut Vec<String>,
) -> Result<Step, String> {
    let can_ask = opts.password_prompts > 0 && !opts.batch_mode && prompt::can_ask();
    // The password that podssh agent keeps answers one prompt for a password
    // with no echo, as PAM asks (T-228); BatchMode forbids a prompt, not it.
    let mut stored = credential_store::stored(&opts.agent, target, log).await;
    if !can_ask && stored.is_none() {
        notes.push(format!("keyboard-interactive was skipped: {}", why_not_asked(opts)));
        return Ok(Step::Exhausted);
    }
    // The prompt that the stored password answered, until the server shows
    // whether it took it.
    let mut answered: Option<String> = None;
    // Whether the server took answers and refused them: the list that ends
    // the refusal names the methods left, not the one that failed (T-1234).
    let mut replied = false;
    let fail = |e: russh::Error| format!("keyboard-interactive authentication failed: {}", podssh_ws::text::said(&e));
    let limit = opts.connect_timeout;
    let start = handle.authenticate_keyboard_interactive_start(user, None::<String>);
    let mut response = within(limit, host, "the keyboard-interactive request", start).await?.map_err(fail)?;
    // A server may send any number of rounds; bound them.
    for _ in 0..16 {
        match response {
            KeyboardInteractiveAuthResponse::Success => return Ok(Step::Success),
            KeyboardInteractiveAuthResponse::Failure { remaining_methods, partial_success } => {
                if answered.is_some() {
                    credential_store::forget(&opts.agent, target, log).await;
                }
                if replied && !partial_success {
                    notes.push("keyboard-interactive was refused: the server did not take the answers".into());
                }
                return Ok(Step::Failure {
                    remaining: remaining_methods.iter().copied().collect(),
                    partial: partial_success,
                });
            }
            KeyboardInteractiveAuthResponse::InfoRequest { name, instructions, prompts } => {
                for text in [name, instructions] {
                    let text = podssh_ws::text::multi_line(&text);
                    if !text.trim().is_empty() {
                        log.banner(&text);
                    }
                }
                // The same prompt again: the server did not take the stored
                // password. Another prompt: it did, and asks for more.
                if let Some(text) = answered.take()
                    && prompts.iter().any(|p| p.prompt == text)
                {
                    credential_store::forget(&opts.agent, target, log).await;
                }
                let asks_password = prompts.len() == 1
                    && !prompts[0].echo
                    && prompts[0].prompt.to_ascii_lowercase().contains("password");
                let mut answers = Vec::with_capacity(prompts.len());
                if let (true, Some(secret)) = (asks_password, stored.take()) {
                    answered = Some(prompts[0].prompt.clone());
                    answers.push(secret.to_string());
                } else if !prompts.is_empty() && !can_ask {
                    notes.push(format!("keyboard-interactive was abandoned: {}", why_not_asked(opts)));
                    return Ok(Step::Exhausted);
                } else {
                    for p in prompts {
                        let shown = podssh_ws::text::multi_line(&p.prompt);
                        match ask(shown, p.echo).await {
                            Ok(answer) => answers.push(answer.to_string()),
                            Err(e) => {
                                notes
                                    .push(format!("keyboard-interactive was abandoned: {}", podssh_ws::text::said(&e)));
                                return Ok(Step::Exhausted);
                            }
                        }
                    }
                }
                // The answers were typed before this request, so the limit
                // is the server's time only.
                replied = true;
                let respond = handle.authenticate_keyboard_interactive_respond(answers);
                response = within(limit, host, "the keyboard-interactive answers", respond).await?.map_err(fail)?;
            }
        }
    }
    notes.push("keyboard-interactive was abandoned: the server kept asking".into());
    Ok(Step::Exhausted)
}

async fn password(
    handle: &mut Handle<Client>,
    user: &str,
    host: &str,
    target: &Target,
    opts: &Options,
    log: &Log,
    tally: &mut Tally,
) -> Result<Step, String> {
    // The password that the server took earlier in this run goes first: a
    // later connection of a copy must not ask again (T-137).
    if let Some(memory) = &opts.remembered
        && let Some(kept) = memory.password()
    {
        let step =
            within(opts.connect_timeout, host, "the password", handle.authenticate_password(user, kept.as_str()))
                .await?
                .map(Step::from)
                .map_err(|e| format!("password authentication failed: {}", podssh_ws::text::said(&e)))?;
        if matches!(step, Step::Success) {
            return Ok(step);
        }
        memory.forget_password();
    }
    // The password that podssh agent keeps (T-228): BatchMode forbids a
    // prompt, not this. One that the server refuses is forgotten.
    if let Some(stored) = credential_store::stored(&opts.agent, target, log).await {
        let step =
            within(opts.connect_timeout, host, "the password", handle.authenticate_password(user, stored.as_str()))
                .await?
                .map(Step::from)
                .map_err(|e| format!("password authentication failed: {}", podssh_ws::text::said(&e)))?;
        if matches!(step, Step::Success) {
            if let Some(memory) = &opts.remembered {
                memory.keep_password(stored.as_str());
            }
            return Ok(step);
        }
        credential_store::forget(&opts.agent, target, log).await;
    }
    if opts.password_prompts == 0 || opts.batch_mode || !prompt::can_ask() {
        tally.notes.push(format!("password authentication was skipped: {}", why_not_asked(opts)));
        return Ok(Step::Exhausted);
    }
    // OpenSSH's line before each question after a refused one.
    if tally.refused_typed > 0 {
        log.error("Permission denied, please try again.");
    }
    match ask(format!("{user}@{host}'s password: "), false).await {
        Ok(pw) => {
            let step =
                within(opts.connect_timeout, host, "the password", handle.authenticate_password(user, pw.as_str()))
                    .await?
                    .map(Step::from)
                    .map_err(|e| format!("password authentication failed: {}", podssh_ws::text::said(&e)))?;
            match (&step, &opts.remembered) {
                (Step::Success, Some(memory)) => memory.keep_password(pw.as_str()),
                (Step::Failure { partial: false, .. }, _) => tally.refused_typed += 1,
                _ => {}
            }
            Ok(step)
        }
        Err(e) => {
            tally.notes.push(format!("password authentication was abandoned: {}", podssh_ws::text::said(&e)));
            Ok(Step::Exhausted)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Vec<String> {
        vec!["no key was offered: no agent answered and none of these could be used: id; use -i FILE".into()]
    }

    /// `NumberOfPasswordPrompts` (T-1237): as many questions as it says, none
    /// with 0 as OpenSSH; and one call with 0 still, which asks nobody.
    #[test]
    fn password_prompts_bound_the_questions_and_zero_asks_none() {
        for (prompts, calls, questions) in [(0, 1, 0), (1, 1, 1), (2, 2, 2), (3, 3, 3)] {
            let turns: Vec<bool> = (1..=10).map_while(|n| turn(n, prompts)).collect();
            assert_eq!(turns.len(), calls, "NumberOfPasswordPrompts={prompts}: calls");
            assert_eq!(turns.iter().filter(|ask| **ask).count(), questions, "NumberOfPasswordPrompts={prompts}");
        }
        assert!(refused_typed(1).contains("the password typed"));
        assert!(refused_typed(3).contains("none of the 3 passwords typed"));
    }

    #[test]
    fn denial_notes_name_keys_only_when_keys_were_tried() {
        let all = [Method::PublicKey, Method::KeyboardInteractive, Method::Password];
        let server = [MethodKind::PublicKey, MethodKind::Password];
        // Keys were tried and failed: the note about them stays.
        assert_eq!(key_notes(&all, &server, None, keys()), keys());
        // The user turned keys off: one true note, no -i FILE.
        let off = key_notes(&all[1..], &server, Some("-o PubkeyAuthentication=no"), keys());
        assert_eq!(off, vec!["publickey was not tried: -o PubkeyAuthentication=no".to_string()]);
        // The server does not take keys: nothing about them.
        assert!(key_notes(&all, &[MethodKind::Password], None, keys()).is_empty());
    }
}
