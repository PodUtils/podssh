//! A join token of the net (T-1079): what `podssh net mint-token` writes on
//! the owner's host and `podssh net join --token-file` takes on a new
//! device, with no person at either end and no connection between them.
//!
//! The owner's host makes the member's key, signs the member into the net
//! as `add` does, and writes one file: a line of JSON (its form, an id, the
//! net, the owner, the member's name and its one role, when it was made and
//! when it ends, the member's secret key, and the signed document that
//! names that key), then the owner's armoured signature of that line, in the
//! namespace [`TOKEN_NAMESPACE`], so that it is no document's signature. The
//! device checks the signature, the document's own, and that the two name
//! one net, one owner and one member with that key and role; only then is a
//! field of the token used.
//!
//! A token joins once on a host: the device records its id beside the
//! net's document ([`spend`]) and refuses an id recorded ([`spent`]). The
//! file is a secret file, as it holds the member's key; the device removes
//! it once the key is in the key file.

use std::fmt;
use std::path::PathBuf;

use base64::Engine;
use podssh_relay::cache::{self, Others};
use podssh_relay::identity::Identity;
use serde_json::{json, Value};
use zeroize::Zeroizing;

use super::sign::{self, Signed, TOKEN_NAMESPACE};
use super::store::Place;
use crate::keygen_sign::Signing;

/// The form of a token, its field `podssh-net-token`.
pub const VERSION: u64 = 1;
/// The shortest life of a token, in seconds: a minute.
pub const LEAST_TTL: i64 = 60;
/// The longest life of a token, in seconds: 30 days.
pub const MOST_TTL: i64 = 30 * 86_400;
/// The life of a token when `--ttl` names none: an hour, for an image that
/// boots a while after the owner minted its token.
pub const TTL: i64 = 3600;
/// The most bytes of a token's file: a document of 60 KiB in base64, and
/// the rest.
pub const MOST_FILE: u64 = 128 * 1024;
/// The record of the tokens used on this host, in the cache, beside
/// `net.doc`; beside the file of `PODSSH_NET`, that file's name and
/// [`SPENT_SUFFIX`].
pub const SPENT_FILE: &str = "net-tokens.spent";
pub const SPENT_SUFFIX: &str = ".tokens";
/// How long past its end an id stays in the record: a token past its end
/// is refused by its end, and a day covers a clock that is wrong by hours.
const KEPT_PAST_END: i64 = 86_400;

/// A token, read and checked.
pub struct Token {
    /// 32 hex digits, random: the token's name in the record of this host.
    pub id: String,
    pub net: String,
    /// The owner's public key, an OpenSSH line.
    pub owner: String,
    pub member: String,
    pub role: String,
    pub issued: i64,
    pub expires: i64,
    /// The member's key.
    pub identity: Identity,
    /// The document that names the member's key, checked.
    pub signed: Signed,
}

impl Token {
    /// The id as a line shows it: its first 8 digits.
    pub fn short(&self) -> &str {
        &self.id[..8]
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Token")
            .field("id", &self.id)
            .field("net", &self.net)
            .field("member", &self.member)
            .field("role", &self.role)
            .field("expires", &self.expires)
            .field("key", &self.identity.public().fingerprint())
            .finish()
    }
}

/// What the owner's host puts in a new token.
pub struct Minted<'a> {
    pub id: &'a str,
    pub net: &'a str,
    pub owner: &'a str,
    pub member: &'a str,
    pub role: &'a str,
    pub issued: i64,
    pub expires: i64,
    pub identity: &'a Identity,
    pub signed: &'a Signed,
}

/// The text of a new token, signed by `signing`, the owner's key.
pub(crate) fn text(minted: &Minted<'_>, signing: &Signing) -> Result<Zeroizing<String>, String> {
    let key = Zeroizing::new(hex(&minted.identity.seed()[..]));
    let document = base64::engine::general_purpose::STANDARD.encode(minted.signed.to_bytes());
    let value = json!({
        "podssh-net-token": VERSION,
        "id": minted.id,
        "net": minted.net,
        "owner": minted.owner,
        "member": minted.member,
        "role": minted.role,
        "issued": minted.issued,
        "expires": minted.expires,
        "key": key.as_str(),
        "document": document,
    });
    let mut body = Zeroizing::new(value.to_string());
    drop(value);
    body.push('\n');
    let signature = sign::sign_bytes_in(signing, TOKEN_NAMESPACE, body.as_bytes())?;
    Ok(Zeroizing::new(format!("{}{signature}", body.as_str())))
}

/// The token of `text`, checked: its owner's signature first, then each
/// field, then its document and what the two name together. No word of a
/// refusal holds the key.
pub fn read(text: &str) -> Result<Token, String> {
    let (body, armour) =
        sign::split(text.as_bytes()).map_err(|_| "no owner's signature after the token's line".to_string())?;
    let value: Value =
        serde_json::from_slice(body).map_err(|_| "the token is not a line of JSON, as mint-token writes it")?;
    if value.get("podssh-net-token").and_then(Value::as_u64) != Some(VERSION) {
        return Err(format!("it is no join token of podssh net (podssh-net-token {VERSION})"));
    }
    let word = |name: &str| -> Result<String, String> {
        value.get(name).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("the token has no {name}"))
    };
    let number = |name: &str| value.get(name).and_then(Value::as_i64).ok_or_else(|| format!("the token has no {name}"));
    let owner = word("owner")?;
    // The signature before any other field is used.
    sign::check_owner(body, armour, &owner, TOKEN_NAMESPACE, "the token")?;
    let id = word("id")?;
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("the token's id is not 32 hex digits".into());
    }
    let (net, member, role) = (word("net")?, word("member")?, word("role")?);
    let (issued, expires) = (number("issued")?, number("expires")?);
    if expires <= issued {
        return Err("the token ends before it was made".into());
    }
    let key = Zeroizing::new(word("key")?);
    let seed = seed_of(&key).ok_or("the token's key is not 64 hex digits")?;
    let identity = Identity::from_seed(&seed);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(word("document")?)
        .map_err(|_| "the token's document is not base64".to_string())?;
    let signed = sign::verify_signed(&bytes).map_err(|why| format!("the token's document: {why}"))?;
    let doc = &signed.doc;
    if sign::owner_fingerprint(&doc.owner) != sign::owner_fingerprint(&owner) || doc.name != net {
        return Err(format!("its document is not of the net {net} of the token's owner"));
    }
    let me = identity.public();
    match doc.member(&member) {
        Some(m) if m.key.matches(&me) && m.has_role(&role) => {}
        Some(_) => return Err(format!("its document does not name the token's key as {member} with the role {role}")),
        None => return Err(format!("its document has no member {member}")),
    }
    Ok(Token { id, net, owner, member, role, issued, expires, identity, signed })
}

/// The 32 bytes of 64 hex digits.
fn seed_of(text: &str) -> Option<Zeroizing<[u8; 32]>> {
    let text = text.trim();
    if text.len() != 64 {
        return None;
    }
    let mut seed = Zeroizing::new([0u8; 32]);
    for (i, pair) in text.as_bytes().chunks(2).enumerate() {
        let digit = |c: u8| (c as char).to_digit(16);
        let (high, low) = (digit(pair[0])?, digit(pair[1])?);
        seed[i] = (high * 16 + low) as u8;
    }
    Some(seed)
}

/// `bytes` in lower-case hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Where the record of the tokens used on this host is, for the net's
/// `place`: beside its named file, else in the cache.
fn spent_path(place: &Place) -> Option<PathBuf> {
    match place {
        Place::File(path) => {
            let mut name = path.as_os_str().to_owned();
            name.push(SPENT_SUFFIX);
            Some(PathBuf::from(name))
        }
        Place::Cache | Place::Off => None,
    }
}

/// The record's text, or none when there is none yet.
fn record(place: &Place) -> Result<Option<String>, String> {
    match (place, spent_path(place)) {
        (Place::Off, _) => Ok(None),
        (_, Some(path)) => cache::read_own(&path, Others::NoAccess),
        (_, None) => Ok(cache::load_file(SPENT_FILE)),
    }
}

/// The ids of the record, with their ends: `ID END` on each line; a line
/// that does not read is passed over.
fn entries(text: &str) -> Vec<(String, i64)> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let id = words.next()?;
            let end = words.next()?.parse::<i64>().ok()?;
            (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| (id.to_ascii_lowercase(), end))
        })
        .collect()
}

/// Whether the token `id` was used on this host. A record that is there and
/// cannot be read refuses each token, as a host that could not tell would
/// take one twice.
pub fn spent(place: &Place, id: &str) -> Result<bool, String> {
    let text = record(place).map_err(|why| format!("the record of the tokens used here: {why}"))?;
    Ok(text.is_some_and(|text| entries(&text).iter().any(|(seen, _)| seen.eq_ignore_ascii_case(id))))
}

/// Record the token `id`, which ends at `expires`, as used on this host;
/// the ids past their end by a day go. The file, and the warning of a
/// replace that is not proved on disk.
pub fn spend(place: &Place, id: &str, expires: i64, now: i64) -> Result<(PathBuf, Option<String>), String> {
    let mut kept: Vec<(String, i64)> = match record(place) {
        Ok(Some(text)) => entries(&text),
        Ok(None) => Vec::new(),
        Err(why) => return Err(format!("the record of the tokens used here: {why}")),
    };
    kept.retain(|(seen, end)| end.saturating_add(KEPT_PAST_END) > now && !seen.eq_ignore_ascii_case(id));
    kept.push((id.to_ascii_lowercase(), expires));
    let body: String = kept.iter().map(|(seen, end)| format!("{seen} {end}\n")).collect();
    match spent_path(place) {
        Some(path) => {
            let commit = cache::replace_private(&path, body.as_bytes(), 0o600, false)
                .map_err(|e| format!("{}: {}", path.display(), podssh_ws::text::said(&e)))?;
            let note = cache::commit_note(&path, &commit);
            Ok((path, note))
        }
        None => cache::store_file(SPENT_FILE, body.as_bytes()).map(|path| (path, None)),
    }
}

#[cfg(test)]
#[path = "token_tests.rs"]
mod tests;
