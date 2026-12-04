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
//! A token joins once on a host: the device claims its id by a marker file
//! made new, never over one that is there ([`claim`]), before it keeps
//! anything, and keeps the marker once it joined; a marker that is there,
//! whatever it holds, refuses the id ([`spent`]). Of two joins at once, one
//! makes the marker. The token's file is a secret file, as it holds the
//! member's key; the device removes it once the key is in the key file.
//!
//! The key in a token is a member's key from the mint on, used or not: the
//! net lets it in until the owner removes the member (`podssh net rm`) or
//! the document ends. `--ttl` and the marker bound podssh's join alone.

use std::fmt;
use std::path::PathBuf;

use base64::Engine;
use podssh_relay::cache;
use podssh_relay::identity::Identity;
use serde_json::{json, Value};
use zeroize::Zeroizing;

use super::doc;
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
/// The marker of a token used on this host: `USED_PREFIX`, the id and
/// [`USED_SUFFIX`], in the cache's directories beside `net.doc`; beside the
/// file of `PODSSH_NET`, that file's name, `.token-`, the id and the suffix.
pub const USED_PREFIX: &str = "net-token-";
pub const USED_SUFFIX: &str = ".used";

/// A token, read and checked.
pub struct Token {
    /// 32 hex digits, random: the token's name in its marker on a host.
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
/// Why a text with no owner's signature is refused: a token's line with
/// none after it, or a text that is no token at all.
fn unsigned(text: &str) -> String {
    let first = text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
    let token = serde_json::from_str::<Value>(first).ok().and_then(|v| v.get("podssh-net-token").cloned()).is_some();
    match token {
        true => "no owner's signature after the token's line".into(),
        false => format!(
            "it is no join token of podssh net (podssh-net-token {VERSION}): a token is a line of JSON and its owner's \
             signature, as podssh net mint-token writes it"
        ),
    }
}

pub fn read(text: &str) -> Result<Token, String> {
    // What the file is, when it is no signed token: empty, or no token at
    // all, before the signature that only a token has (T-1108).
    if text.trim().is_empty() {
        return Err("the token file is empty: it holds no token (podssh net mint-token writes one)".into());
    }
    let (body, armour) = sign::split(text.as_bytes()).map_err(|_| unsigned(text))?;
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
    // A name that no pair can take, which an older mint-token made, is
    // refused before its key file is named (T-1123).
    doc::check_member_name(&member).map_err(|why| format!("the token's member {why}"))?;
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

/// Each place of the marker of the token `id`, for the net's `place`: the
/// first is where a claim makes it; each is read.
fn markers(place: &Place, id: &str) -> Vec<PathBuf> {
    let id = id.to_ascii_lowercase();
    match place {
        Place::File(path) => {
            let mut name = path.as_os_str().to_owned();
            name.push(format!(".token-{id}{USED_SUFFIX}"));
            vec![PathBuf::from(name)]
        }
        Place::Cache => {
            let name = format!("{USED_PREFIX}{id}{USED_SUFFIX}");
            cache::candidate_dirs().into_iter().map(|dir| dir.join(&name)).collect()
        }
        Place::Off => Vec::new(),
    }
}

/// Whether a marker of the token `id` is there, in any place: a file, a
/// link, or anything else of the name, readable or not, as a host that
/// could not tell would take the token twice.
pub fn spent(place: &Place, id: &str) -> bool {
    markers(place, id).iter().any(|path| std::fs::symlink_metadata(path).is_ok())
}

/// Why a claim was not made.
#[derive(Debug)]
pub enum NotClaimed {
    /// A marker is there: the token was used here, or a join of it runs.
    Used,
    /// No place takes the marker: why.
    Fault(String),
}

/// The claim of a token on this host: its marker, made by this run.
#[derive(Debug)]
pub struct Claim {
    pub path: PathBuf,
}

impl Claim {
    /// Give the claim up, as the join failed after it: the token can join
    /// again.
    pub fn release(self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Claim the token `id`, which ends at `expires`, on this host: its marker
/// made new, never over a file that is there, so that of two joins at once
/// one claims it. The marker holds the id and the end, no secret.
pub fn claim(place: &Place, id: &str, expires: i64) -> Result<Claim, NotClaimed> {
    if spent(place, id) {
        return Err(NotClaimed::Used);
    }
    let body = format!("{} {expires}\n", id.to_ascii_lowercase());
    let made = match place {
        Place::File(_) => {
            let path = markers(place, id).remove(0);
            cache::create_private(&path, body.as_bytes())
                .map(|made| (path.clone(), made))
                .map_err(|e| format!("{}: {}", path.display(), podssh_ws::text::said(&e)))
        }
        Place::Cache => {
            let name = format!("{USED_PREFIX}{}{USED_SUFFIX}", id.to_ascii_lowercase());
            cache::create_file_in_first(&cache::candidate_dirs(), &name, body.as_bytes())
        }
        Place::Off => Err(format!("{}=no: the net is off", super::store::ENV)),
    };
    match made {
        Ok((path, true)) => Ok(Claim { path }),
        Ok((_, false)) => Err(NotClaimed::Used),
        Err(why) => Err(NotClaimed::Fault(format!("the marker of the token used here: {why}"))),
    }
}

#[cfg(test)]
#[path = "token_tests.rs"]
mod tests;
