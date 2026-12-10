//! The logins of one connection (T-107, T-114, T-774, T-837), apart from
//! the handler so that each file stays short; each said in the audit log
//! (T-116), with the key's fingerprint and why a refusal refused. With
//! `--totp` (T-115), a key that passes gets a partial success, and the
//! one-time code comes by keyboard-interactive, as sshd with PAM asks.
//! A user certificate (T-1078) is `auth_cert.rs`, which ends in the same
//! steps as a key. A login with no key (`none`) passes only where the
//! connection's end-to-end channel lets it (T-1228, [`Served::none`]).

use std::borrow::Cow;
use std::sync::Arc;
use std::time::SystemTime;

use russh::keys::{Algorithm, Certificate, PublicKey};
use russh::server::{Auth, PublicKeyOffer, Response, VerifiedPublicKey};
use russh::{MethodKind, MethodSet};
use zeroize::Zeroizing;

use super::Served;
use crate::server::audit::Verdict;
use crate::server::authorized::Admission;
use crate::server::rules::Context;
use crate::server::totp::{self, Checked};
use crate::server::{Granted, Refusal, Rules};

/// The method of a login with a key and a code, in the audit log.
const BOTH: &str = "publickey,keyboard-interactive";

/// The method of a login that the end-to-end channel let in with no key
/// (T-1228), in the audit log.
const NONE: &str = "none";

/// The same, with a one-time code after it.
const NONE_AND_CODE: &str = "none,keyboard-interactive";

/// The codes that one key may get wrong on one connection before it must
/// sign again, as sshd's PAM conversation ends after three.
pub const MOST_TRIES: u32 = 3;

/// The one prompt, with no echo.
const PROMPTS: &[(Cow<'static, str>, bool)] = &[(Cow::Borrowed(totp::PROMPT), false)];

/// A key that passed, whose code is still to come; bound to the login
/// name it came with, as RFC 4252 binds a partial success.
pub(super) struct Pending {
    user: String,
    rules: Arc<Rules>,
    who: String,
    tries: u32,
    /// The methods in the audit log: a key's and the code, or `none`'s.
    method: &'static str,
}

fn methods(kind: MethodKind) -> MethodSet {
    MethodSet::from(&[kind][..])
}

/// A refusal that sends the client back to its keys.
fn back_to_keys() -> Auth {
    Auth::Reject { proceed_with_methods: Some(methods(MethodKind::PublicKey)), partial_success: false }
}

/// The audit log's words for a key that no line lists.
const UNLISTED: &str = "not an authorized key";

/// What the operator's line adds to the refusal of a key when the keys come
/// from a file: it is read at the start, when it changes, and at SIGHUP.
const UNLISTED_HINT: &str =
    " (the keys file is read at the start and when it changes, once a second at most; SIGHUP reads it again)";

/// The operator's line of a key that no line lists: the hint of a reread
/// where the keys come from a file, then the CLI's own words (T-1220). The
/// audit log keeps [`UNLISTED`] alone.
fn unlisted_line(who: &str, rereads: bool, extra: Option<&str>) -> String {
    let hint = if rereads { UNLISTED_HINT } else { "" };
    let extra = extra.map(|words| format!("; {words}")).unwrap_or_default();
    format!("key {who} refused: {UNLISTED}{hint}{extra}")
}

/// The audit log's words for a connection that a reload or a policy ended.
const ENDED: &str = "the connection was ended";

impl Served {
    /// Whether `key`, or its certificate `cert`, may not attach to a shared
    /// shell by `user`'s name: revoked, or a certificate that is not valid
    /// now; the reason is said and goes in the audit log.
    fn share_refused(&self, user: &str, key: &PublicKey, cert: Option<&Certificate>) -> bool {
        let Some(why) = self.authorized.share_refusal(key, cert, &Context::now(self.settings.peer)) else {
            return false;
        };
        let who = crate::known_hosts::fingerprint(key);
        self.settings.say(&format!("key {who} refused for a shared shell: {why}"));
        self.trail.auth(Verdict::Refused, user, Some(&who), "share", Some(&why));
        true
    }
}

/// Whether `key` is a security key's, whose signature carries flags.
pub(super) fn is_sk(key: &PublicKey) -> bool {
    matches!(key.algorithm(), Algorithm::SkEd25519 | Algorithm::SkEcdsaSha2NistP256)
}

impl Served {
    /// The rules under which `key` logs in now, or why not; a key that
    /// lines name and refuse is said with each line's reason, as the client
    /// hears only "Permission denied".
    pub(super) fn admit(&self, key: &PublicKey) -> Result<Arc<Rules>, String> {
        let at = Context::now(self.settings.peer);
        let mut admission = self.authorized.admit(key, &at);
        // A key added to the file since the last read: sshd would see it,
        // so read the file again once (the source bounds its rate, T-1189).
        if matches!(admission, Admission::Unlisted) {
            let say = |line: &str| self.settings.say(line);
            if self.authorized.refresh(&self.control, self.settings.revoke_ends_sessions, &say) {
                admission = self.authorized.admit(key, &at);
            }
        }
        match admission {
            Admission::Admitted(rules) => Ok(rules),
            // Said too, as the client hears only "Permission denied": a
            // client's line names no key. russh's bound of tries per
            // connection bounds these lines.
            Admission::Unlisted => {
                let who = crate::known_hosts::fingerprint(key);
                let extra = self.unlisted_words();
                self.settings.say(&unlisted_line(&who, self.authorized.rereads(), extra.as_deref()));
                Err(UNLISTED.to_string())
            }
            Admission::Refused(reasons) => {
                let who = crate::known_hosts::fingerprint(key);
                for why in &reasons {
                    self.settings.say(&format!("key {who} refused: {why}"));
                }
                Err(reasons.join("; "))
            }
        }
    }

    /// A key offered before the client signs: one that is not listed, or
    /// that its lines refuse now (from=, expiry-time=), is refused; so is
    /// each key of a connection that a client policy ended (T-838).
    pub(super) fn offered(&self, user: &str, offer: PublicKeyOffer<'_>) -> Auth {
        if self.conn.ended().is_some() {
            return Auth::reject();
        }
        // A shared shell's name lets any key attach, never a revoked one
        // (T-1078).
        if self.control.live.shares.find(user).is_some() {
            return if self.share_refused(user, offer.public_key, offer.certificate) {
                Auth::reject()
            } else {
                Auth::Accept
            };
        }
        if let Some(cert) = offer.certificate {
            return self.offered_certificate(user, cert);
        }
        match self.admit(offer.public_key) {
            Ok(_) => Auth::Accept,
            Err(why) => {
                let who = crate::known_hosts::fingerprint(offer.public_key);
                self.trail.auth(Verdict::Refused, user, Some(&who), "publickey", Some(&why));
                Auth::reject()
            }
        }
    }

    /// A key whose signature russh verified. The login name selects
    /// nothing but a shared shell's name (T-837), which lets any key attach
    /// under its right; a name that the table lacks falls to the keys, as a
    /// wrong key does. Else the key decides, and its line's rules hold for
    /// the whole connection. A security key's signature must carry the
    /// flags that its line asks for (T-774), as sshd checks them: the line
    /// that admitted the key decides, and no later line is tried. The key
    /// is in the server's table before it is checked (T-842): a reload then
    /// either comes first and refuses it here, or finds it.
    pub(super) fn verified(&mut self, user: &str, key: VerifiedPublicKey<'_>) -> Auth {
        let who = crate::known_hosts::fingerprint(key.public_key);
        if let Some(auth) = self.ended_or_shared(user, &who, key.public_key, None) {
            return auth;
        }
        self.conn.log_in(key.public_key);
        let rules = match self.admit(key.public_key) {
            Ok(rules) => rules,
            Err(why) => {
                self.trail.auth(Verdict::Refused, user, Some(&who), "publickey", Some(&why));
                self.conn.log_out();
                return Auth::reject();
            }
        };
        self.passed(user, rules, who, is_sk(key.public_key), key.sk_flags)
    }

    /// A connection that a reload or a client policy ended refuses each
    /// login; a shared shell's name (T-837) lets any key or certificate
    /// attach (`key`, and `cert` where it is one), but a revoked one, or a
    /// certificate that is not valid now (T-1078). None: the key or the
    /// certificate decides.
    pub(super) fn ended_or_shared(
        &mut self,
        user: &str,
        who: &str,
        key: &PublicKey,
        cert: Option<&Certificate>,
    ) -> Option<Auth> {
        if self.conn.ended().is_some() {
            self.trail.auth(Verdict::Refused, user, Some(who), "publickey", Some(ENDED));
            return Some(Auth::reject());
        }
        // Out of the table's logins: a reload of the keys never ends it.
        let pass = self.control.live.shares.find(user)?;
        if self.share_refused(user, key, cert) {
            return Some(Auth::reject());
        }
        self.settings.say(&format!("key {who}: logged in to a shared shell, {}", pass.mode.says()));
        self.trail.auth(Verdict::Accepted, user, Some(who), "share", None);
        self.who = who.to_string();
        self.viewer = Some(pass);
        self.conn.accept();
        Some(Auth::Accept)
    }

    /// A key or a certificate whose rules let it in: a security key's
    /// signature must carry the flags that the rules ask for (T-774); with
    /// `--totp` the one-time code comes next; else it logs in.
    pub(super) fn passed(&mut self, user: &str, rules: Arc<Rules>, who: String, sk: bool, flags: Option<u8>) -> Auth {
        if let Some(why) = rules.sk_refusal(sk, flags) {
            self.settings.say(&format!("key {who} refused: {why}"));
            self.trail.auth(Verdict::Refused, user, Some(&who), "publickey", Some(&why));
            self.conn.log_out();
            return Auth::reject();
        }
        // With --totp, the key alone is half: the code comes next.
        if self.settings.totp.is_some() {
            self.trail.auth(Verdict::Partial, user, Some(&who), "publickey", None);
            self.pending = Some(Pending { user: user.to_string(), rules, who, tries: 0, method: BOTH });
            let next = Some(methods(MethodKind::KeyboardInteractive));
            return Auth::Reject { proceed_with_methods: next, partial_success: true };
        }
        self.trail.auth(Verdict::Accepted, user, Some(&who), "publickey", None);
        self.log_in(rules, who);
        Auth::Accept
    }

    /// keyboard-interactive: the prompt of the code, then its check, for a
    /// key that passed under the same login name; for anything else, back
    /// to the keys. The check reads and writes the state under a lock that
    /// another serve may hold, so it runs on a blocking thread.
    pub(super) async fn interactive(&mut self, user: &str, response: Option<Response<'_>>) -> Auth {
        let live = self.conn.ended().is_none();
        let who = self.pending.as_ref().filter(|p| live && p.user == user).map(|p| p.who.clone());
        let (Some(totp), Some(who)) = (self.settings.totp.clone(), who) else {
            self.pending = None;
            return back_to_keys();
        };
        let answer = match response {
            None => {
                let (name, instructions) = (Cow::Borrowed(""), Cow::Borrowed(""));
                return Auth::Partial { name, instructions, prompts: Cow::Borrowed(PROMPTS) };
            }
            Some(mut given) => Zeroizing::new(given.next().map(|b| b.to_vec()).unwrap_or_default()),
        };
        let key = who.clone();
        let judged = tokio::task::spawn_blocking(move || totp.check(&key, &answer, SystemTime::now())).await;
        match judged.map_err(|e| podssh_ws::text::said(&e)).and_then(|checked| checked) {
            Ok(Checked::Accepted) => {
                let Some(pending) = self.pending.take() else { return back_to_keys() };
                self.trail.auth(Verdict::Accepted, user, Some(&who), pending.method, None);
                self.log_in(pending.rules, pending.who);
                Auth::Accept
            }
            Ok(refused) => self.refuse_code(user, &refused.says(), false),
            // The state cannot be read or written: no code can be judged.
            Err(why) => self.refuse_code(user, &format!("the one-time codes cannot be checked: {why}"), true),
        }
    }

    /// A code refused, said on serve's stderr and in the audit log (never
    /// the code); after [`MOST_TRIES`], or at `last`, back to the keys.
    fn refuse_code(&mut self, user: &str, why: &str, last: bool) -> Auth {
        let Some(pending) = self.pending.as_mut() else { return back_to_keys() };
        pending.tries += 1;
        self.settings.say(&format!("key {}: one-time code refused: {why}", pending.who));
        self.trail.auth(Verdict::Refused, user, Some(&pending.who), pending.method, Some(why));
        if last || pending.tries >= MOST_TRIES {
            self.pending = None;
            self.conn.log_out();
            return back_to_keys();
        }
        Auth::Reject { proceed_with_methods: Some(methods(MethodKind::KeyboardInteractive)), partial_success: true }
    }

    /// A login with no key (T-1228): only on a connection whose end-to-end
    /// channel proved the client's key, and lets it now; never under a
    /// shared shell's name, whose keys decide, nor on a connection that a
    /// reload or a policy ended. Under `--totp` the code comes next, as
    /// after a key. A refusal by the net is said at the node, for a member
    /// that no rule lets in; each other `none` is refused in silence.
    pub(super) fn none(&mut self, user: &str) -> Auth {
        let Some(channel) = self.channel.clone() else { return Auth::reject() };
        if self.conn.ended().is_some() || self.control.live.shares.find(user).is_some() {
            return Auth::reject();
        }
        let Granted { key, who, by } = match channel() {
            Ok(granted) => granted,
            // The net refuses a member, which a key's refusal would say
            // only if the client offered one (T-1279).
            Err(Some(Refusal { why, .. })) => {
                self.settings.say(&format!("login with no key refused by the net: {why}"));
                self.trail.auth(Verdict::Refused, user, None, NONE, Some(&why));
                return Auth::reject();
            }
            Err(None) => return Auth::reject(),
        };
        let said = format!("{who}, by {by}");
        self.settings.say(&format!("key {key}: logged in with no key, as {said}"));
        let rules = Arc::new(Rules::default());
        if self.settings.totp.is_some() {
            self.trail.auth(Verdict::Partial, user, Some(&key), NONE, Some(&said));
            self.pending = Some(Pending { user: user.to_string(), rules, who: key, tries: 0, method: NONE_AND_CODE });
            let next = Some(methods(MethodKind::KeyboardInteractive));
            return Auth::Reject { proceed_with_methods: next, partial_success: true };
        }
        self.trail.auth(Verdict::Accepted, user, Some(&key), NONE, Some(&said));
        self.log_in(rules, key);
        Auth::Accept
    }

    /// The words after the line of a key that no line lists: the CLI's
    /// (T-1220), then the channel's, which name the rule `ssh` that would
    /// let this member in, or say that one does (T-1228).
    fn unlisted_words(&self) -> Option<String> {
        let hint = self.settings.unlisted_hint.clone();
        let net = match self.channel.as_ref().map(|channel| channel()) {
            Some(Ok(Granted { who, by, .. })) => Some(format!("{who} may log in with no key (method none): {by}")),
            Some(Err(Some(refusal))) => Some(format!("or by the net: {}", refusal.why)),
            Some(Err(None)) | None => None,
        };
        match (hint, net) {
            (Some(hint), Some(net)) => Some(format!("{hint}; {net}")),
            (hint, None) => hint,
            (None, net) => net,
        }
    }

    /// The banner of a refused member (T-1279): what the channel's caller
    /// lets the client learn, the rule that would let it in. It goes before
    /// the first login's answer, as russh sends a banner once and only
    /// there; a login that the net lets in, and each other client, get none.
    pub(super) fn refusal_banner(&self) -> Option<String> {
        match self.channel.as_ref()?() {
            Err(Some(Refusal { told: Some(told), .. })) => Some(format!("{told}\n")),
            _ => None,
        }
    }

    /// The login of a key under `rules`: its expiry timer where asked, and
    /// the connection accepted in the server's table.
    fn log_in(&mut self, rules: Arc<Rules>, who: String) {
        if let Some(expiry) = rules.expiry.filter(|_| self.settings.revoke_ends_sessions) {
            self.expiry = Some(crate::server::live::end_at_expiry(&self.conn, expiry, self.settings.clone()));
        }
        self.rules = Some(rules);
        self.who = who;
        self.conn.accept();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule for the line of a key that no line lists: the key, the
    /// audit log's words, the reread's hint where the keys come from a file,
    /// and the CLI's words last, in one line.
    #[test]
    fn the_line_of_an_unlisted_key_adds_the_reread_and_the_cli_s_words_in_turn() {
        let node = "a node's words";
        let table: [(bool, Option<&str>, String); 4] = [
            (false, None, "key SHA256:k refused: not an authorized key".into()),
            (true, None, format!("key SHA256:k refused: not an authorized key{UNLISTED_HINT}")),
            (false, Some(node), format!("key SHA256:k refused: not an authorized key; {node}")),
            (true, Some(node), format!("key SHA256:k refused: not an authorized key{UNLISTED_HINT}; {node}")),
        ];
        for (rereads, extra, want) in table {
            let line = unlisted_line("SHA256:k", rereads, extra);
            assert_eq!(line, want);
            assert!(!line.contains('\n'), "one line: {line}");
        }
    }
}
