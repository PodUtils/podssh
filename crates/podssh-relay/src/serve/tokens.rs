//! The role's tokens, of the contract's form `ephm1.<expiry-ms>.<scope>.<mac>`
//! (`docs/relay.md`, "Tokens"), made as the default relay's Worker makes
//! them (T-1133): the MAC is the hexadecimal HMAC-SHA256, keyed by the bytes
//! of a secret, of `ephm-token-v1\n<expiry-ms>\n<scope>`. The secret of a
//! scope is this run's random one, so that only the relay that minted a
//! token takes it (Q49); or its owner's (`--token-secret SCOPE=FILE`), the
//! `MINT_SECRET` of a deployment, so that a token of that deployment's
//! Worker is taken here and one of here there. The scopes are `forward`,
//! the roads of the contract, and `iroh`, iroh's relay at `/relay`. Beside
//! them, the tokens of one session of the cleartext road (T-326),
//! `once1.<expiry-ms>.<nonce>.<mac>`, which live minutes and which one
//! upgrade spends, as each hop of that road reads its header; they and a
//! key's challenges take this run's secret alone.

use std::collections::HashMap;
use std::sync::Mutex;

use base64::Engine as _;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

type HmacSha256 = Hmac<Sha256>;

/// The contract's longest life of a token: 72 h.
pub const LIFETIME_MS: u64 = 72 * 3600 * 1000;

/// The life of a token of one session (T-326): its upgrade follows its mint
/// at once, so minutes are enough, and a hop that read it has no more.
pub const ONCE_LIFETIME_MS: u64 = 5 * 60 * 1000;

/// A token of another host of the deployment may end this much past the
/// longest life by this host's clock: two clocks differ by seconds, and a
/// Worker mints for the whole 72 h.
pub const SKEW_MS: u64 = 5 * 60 * 1000;

/// The first words of each MAC of a scope's token, as the Worker writes them.
const SCOPED: &str = "ephm-token-v1";

/// The tokens of one session spent and not ended that a relay keeps: past
/// them such a token is refused, never taken twice.
pub const SPENT_MAX: usize = 65_536;

/// What a token admits to: the roads of the contract, or iroh's relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Forward,
    Iroh,
}

impl Scope {
    /// Each scope, as `--token-secret` names them.
    pub const ALL: [Scope; 2] = [Scope::Forward, Scope::Iroh];

    /// Its word in a token, a mint's answer and `--token-secret`.
    pub fn word(self) -> &'static str {
        match self {
            Scope::Forward => "forward",
            Scope::Iroh => "iroh",
        }
    }

    /// The scope of `word`, if it is one.
    pub fn of(word: &str) -> Option<Scope> {
        Scope::ALL.into_iter().find(|scope| scope.word() == word)
    }

    /// The scope that `POST /v1/mint` mints for the name `host` of the
    /// request (its `Host`, else its TLS's name): `iroh` for a name with the
    /// label `iroh` (`mw-lax-1.iroh.relay.example`) where the role mints
    /// that scope (`iroh`); else `forward`, as each name of the ssh relay.
    pub fn of_host(host: Option<&str>, iroh: bool) -> Scope {
        let name = host.map(|h| match h.rsplit_once(':') {
            Some((name, port)) if !name.contains(':') && port.parse::<u16>().is_ok() => name,
            _ => h,
        });
        let labelled = name.is_some_and(|n| n.split('.').any(|label| label.eq_ignore_ascii_case("iroh")));
        if iroh && labelled {
            Scope::Iroh
        } else {
            Scope::Forward
        }
    }
}

/// The secret that a relay's tokens are made with, the owner's secret of
/// each scope that it names, and the tokens of one session that an upgrade
/// spent, by their nonce, with their end.
pub struct Tokens {
    secret: Zeroizing<[u8; 32]>,
    owned: HashMap<Scope, Zeroizing<Vec<u8>>>,
    spent: Mutex<HashMap<String, u64>>,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tokens(..)")
    }
}

impl Tokens {
    /// Tokens under `secret`.
    pub fn new(secret: [u8; 32]) -> Tokens {
        Tokens { secret: Zeroizing::new(secret), owned: HashMap::new(), spent: Mutex::new(HashMap::new()) }
    }

    /// These tokens with the owner's `secret` for `scope`: the bytes of a
    /// deployment's `MINT_SECRET`, as its Worker keys its MAC.
    pub fn with_secret(mut self, scope: Scope, secret: Vec<u8>) -> Tokens {
        self.owned.insert(scope, Zeroizing::new(secret));
        self
    }

    /// Whether the owner named a secret for `scope`: an `iroh` token is
    /// minted, and asked for at `/relay`, only then.
    pub fn owns(&self, scope: Scope) -> bool {
        self.owned.contains_key(&scope)
    }

    /// The key of `scope`'s MAC: the owner's secret, else this run's.
    fn key_of(&self, scope: Scope) -> &[u8] {
        self.owned.get(&scope).map_or(&self.secret[..], |owned| &owned[..])
    }

    /// Tokens under a secret of this run: a restart ends each token, as a
    /// new `MINT_SECRET` ends the default relay's.
    pub fn random() -> Result<Tokens, String> {
        use rand::TryRng;
        let mut secret = [0u8; 32];
        rand::rngs::SysRng.try_fill_bytes(&mut secret).map_err(|e| format!("no randomness for a secret: {e}"))?;
        Ok(Tokens::new(secret))
    }

    fn mac(&self, scope: Scope, expiry: u64) -> HmacSha256 {
        let mut mac = HmacSha256::new_from_slice(self.key_of(scope)).expect("HMAC takes a key of any length");
        mac.update(format!("{SCOPED}\n{expiry}\n{}", scope.word()).as_bytes());
        mac
    }

    /// A `forward` token that ends `lifetime_ms` after `now_ms`, and its end.
    pub fn mint(&self, now_ms: u64, lifetime_ms: u64) -> (String, u64) {
        self.mint_scope(Scope::Forward, now_ms, lifetime_ms)
    }

    /// A token of `scope` that ends `lifetime_ms` after `now_ms`, 72 h at
    /// most, and its end.
    pub fn mint_scope(&self, scope: Scope, now_ms: u64, lifetime_ms: u64) -> (String, u64) {
        let expiry = now_ms + lifetime_ms.min(LIFETIME_MS);
        let tag = hex(&self.mac(scope, expiry).finalize().into_bytes());
        (format!("ephm1.{expiry}.{}.{tag}", scope.word()), expiry)
    }

    /// A challenge for a key (T-448), `c1.<end-ms>.<nonce>.<mac>`, which
    /// this relay alone makes and takes, until `life_ms` after `now_ms`;
    /// with its end.
    pub fn challenge(&self, now_ms: u64, life_ms: u64) -> Result<(String, u64), String> {
        use rand::TryRng;
        let mut nonce = [0u8; 16];
        rand::rngs::SysRng.try_fill_bytes(&mut nonce).map_err(|e| format!("no randomness for a challenge: {e}"))?;
        let ends = now_ms + life_ms;
        let nonce = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(nonce);
        let tag = self.challenge_mac(ends, &nonce).finalize().into_bytes();
        let tag = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(tag);
        Ok((format!("c1.{ends}.{nonce}.{tag}"), ends))
    }

    /// The end of `challenge` when it is one of this relay's and has not
    /// ended at `now_ms`; the MAC is compared in constant time.
    pub fn check_challenge(&self, challenge: &str, now_ms: u64) -> Option<u64> {
        let mut parts = challenge.split('.');
        let (Some("c1"), Some(ends), Some(nonce), Some(tag), None) =
            (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let ends: u64 = ends.parse().ok().filter(|e| *e > now_ms)?;
        let tag = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(tag).ok()?;
        self.challenge_mac(ends, nonce).verify_slice(&tag).is_ok().then_some(ends)
    }

    /// A challenge's MAC: under the tokens' secret, apart from them by its
    /// first word.
    fn challenge_mac(&self, ends: u64, nonce: &str) -> HmacSha256 {
        let mut mac = HmacSha256::new_from_slice(&self.secret[..]).expect("HMAC takes a key of any length");
        mac.update(format!("c1.{ends}.{nonce}").as_bytes());
        mac
    }

    /// Whether `token` is a `forward` token of this relay's (or of its
    /// deployment's, by the owner's secret), not ended at `now_ms`.
    pub fn check(&self, token: &str, now_ms: u64) -> bool {
        self.check_scope(token, Scope::Forward, now_ms)
    }

    /// Whether `token` is a token of `scope` under its key, not ended at
    /// `now_ms` and ending at most 72 h (and [`SKEW_MS`]) after it; the MAC
    /// is compared in constant time.
    pub fn check_scope(&self, token: &str, scope: Scope, now_ms: u64) -> bool {
        let mut parts = token.split('.');
        let (Some("ephm1"), Some(expiry), Some(word), Some(tag), None) =
            (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        // Digits alone: `parse` takes a sign, which the Worker never writes.
        if word != scope.word() || expiry.is_empty() || !expiry.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let Ok(expiry) = expiry.parse::<u64>() else { return false };
        if expiry <= now_ms || expiry > now_ms.saturating_add(LIFETIME_MS + SKEW_MS) {
            return false;
        }
        let Some(tag) = unhex(tag) else { return false };
        self.mac(scope, expiry).verify_slice(&tag).is_ok()
    }

    /// A token of one session (T-326), which [`Tokens::take`] takes at one
    /// upgrade alone, until [`ONCE_LIFETIME_MS`] after `now_ms`; with its end.
    pub fn mint_once(&self, now_ms: u64) -> Result<(String, u64), String> {
        use rand::TryRng;
        let mut nonce = [0u8; 16];
        rand::rngs::SysRng.try_fill_bytes(&mut nonce).map_err(|e| format!("no randomness for a token: {e}"))?;
        let nonce = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(nonce);
        let expiry = now_ms + ONCE_LIFETIME_MS;
        let tag = self.once_mac(expiry, &nonce).finalize().into_bytes();
        let tag = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(tag);
        Ok((format!("once1.{expiry}.{nonce}.{tag}"), expiry))
    }

    /// A token of one session's MAC: under the tokens' secret, apart from
    /// the others by its first word.
    fn once_mac(&self, expiry: u64, nonce: &str) -> HmacSha256 {
        let mut mac = HmacSha256::new_from_slice(&self.secret[..]).expect("HMAC takes a key of any length");
        mac.update(format!("once1.{expiry}.{nonce}").as_bytes());
        mac
    }

    /// The nonce and the end of `token` when it is a token of one session
    /// of this relay's that has not ended at `now_ms`, spent or not; the MAC
    /// is compared in constant time.
    fn once_of<'t>(&self, token: &'t str, now_ms: u64) -> Option<(&'t str, u64)> {
        let mut parts = token.split('.');
        let (Some("once1"), Some(expiry), Some(nonce), Some(tag), None) =
            (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let expiry: u64 = expiry.parse().ok().filter(|e| *e > now_ms && *e <= now_ms + ONCE_LIFETIME_MS)?;
        let tag = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(tag).ok()?;
        self.once_mac(expiry, nonce).verify_slice(&tag).is_ok().then_some((nonce, expiry))
    }

    /// Whether `token` is a token of one session of this relay's that no
    /// upgrade took and that has not ended at `now_ms`: the cleartext road
    /// takes no other (T-326).
    pub fn is_once(&self, token: &str, now_ms: u64) -> bool {
        let Some((nonce, _)) = self.once_of(token, now_ms) else { return false };
        !self.spent.lock().unwrap_or_else(|e| e.into_inner()).contains_key(nonce)
    }

    /// Take `token` for one upgrade: a token of the contract's form until
    /// its end ([`Tokens::check`]); a token of one session the first time
    /// alone, also for two upgrades at once, and never again (T-326). With
    /// [`SPENT_MAX`] spent and not ended, one more is refused.
    pub fn take(&self, token: &str, now_ms: u64) -> bool {
        if self.check(token, now_ms) {
            return true;
        }
        let Some((nonce, expiry)) = self.once_of(token, now_ms) else { return false };
        let mut spent = self.spent.lock().unwrap_or_else(|e| e.into_inner());
        spent.retain(|_, end| *end > now_ms);
        if spent.len() >= SPENT_MAX || spent.contains_key(nonce) {
            return false;
        }
        spent.insert(nonce.to_string(), expiry);
        true
    }
}

/// `bytes` in lower-case hexadecimal, as the Worker writes a MAC.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes of `text`, two hexadecimal digits each, of either case; none
/// for any other text.
fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

/// The time in milliseconds since the epoch, as the contract counts it: the
/// process's clock, which a node's pairs read too (T-710).
pub fn now_ms() -> u64 {
    u64::try_from(crate::clock::now_ms()).unwrap_or(0)
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
mod tests;
