//! `podssh net mint-token [NAME]` (T-1079), on the owner's host: a token
//! that enrols one new device with no person at it, for cloud-init and
//! podinit. The owner's host makes the member's key, signs the member NAME
//! with the token's one role into the net as `add` does, keeps that serial,
//! and writes the token (`super::token`) to the new private file of
//! `--token-file`, never to stdout or a terminal. The device's `podssh net
//! join --token-file` takes it once, until `--ttl` passes.
//!
//! The token holds the member's key, which the net lets in from the mint on,
//! whether a device joins or not: `--ttl` and the use once bound podssh's
//! join alone, never the key. A token that leaked, or that no device used,
//! is a member's key until `podssh net rm NAME`; each mint says so, and
//! names that command.
//!
//! The file is made first, new and private, so that a path that is taken
//! fails before anything is signed; a run that fails after it removes it.

use std::io::Write;
use std::path::Path;

use pod_core::entropy::{Entropy, OsEntropy};
use podssh_relay::identity::{Identity, KeyName};
use zeroize::Zeroizing;

use super::doc::{self, Member};
use super::token::{self, Minted};
use super::{edit, held, now, sign, store, NetArgs};
use crate::exitmap::sysexits;
use crate::relay_settings::Refusal;

/// `mint-token [NAME]`: one token, its member signed in.
pub(super) fn run(args: &NetArgs, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, Refusal> {
    let Some(file) = args.token_file.as_deref() else {
        return Err(Refusal::usage(
            "podssh net mint-token writes the token to --token-file FILE, a new file of mode 0600; a token never \
             goes to stdout or a terminal",
        ));
    };
    let role = role(args.role.as_deref())?;
    let ttl = ttl(args.ttl.as_deref())?;
    let days = edit::days(args.days.as_deref())?;
    if ttl > days * 86_400 {
        return Err(Refusal::usage("--ttl is longer than the document that the token holds lasts (--days)"));
    }
    let held = held()?;
    let doc = &held.signed.doc;
    let identity = new_key()?;
    let name = match args.args.first() {
        Some(name) => name.clone(),
        None => format!("{role}-{}", &identity.public().hex()[..8]),
    };
    doc::check_member_name(&name).map_err(|why| Refusal::usage(format!("the member's name {why}")))?;
    edit::not_auto(&name)?;
    if doc.member(&name).is_some() {
        return Err(Refusal::usage(format!(
            "{name} is a member of the net {} already: a token enrols a new member; name another, or remove it \
             first with podssh net rm {name}",
            doc.name
        )));
    }
    let path = Path::new(file);
    let mut handle = podssh_relay::cache::create_new_private(path).map_err(|e| {
        let why = match e.kind() {
            std::io::ErrorKind::AlreadyExists => "it is there already, and a token goes to a new file".to_string(),
            _ => podssh_ws::text::file_said(path, &e),
        };
        Refusal { message: format!("--token-file {file}: {why}"), code: sysexits::EX_CANTCREAT }
    })?;
    let made = mint(args, &held, &name, &role, ttl, days, &identity);
    let (signed, kept, note, text, expires) = match made {
        Ok(made) => made,
        Err(refusal) => {
            drop(handle);
            let _ = std::fs::remove_file(path);
            return Err(refusal);
        }
    };
    if let Err(e) = handle.write_all(text.as_bytes()).and_then(|()| handle.sync_all()) {
        drop(handle);
        let _ = std::fs::remove_file(path);
        let message = format!(
            "added the member {name} in serial {} ({}), but the token could not be written to {file}: {}; podssh \
             net rm {name} removes the member, whose key nobody holds",
            signed.doc.serial,
            kept.display(),
            podssh_ws::text::said(&e)
        );
        return Err(Refusal { message, code: sysexits::EX_CANTCREAT });
    }
    drop(text);
    let (net, serial) = (&signed.doc.name, signed.doc.serial);
    let until = crate::pairs::utc(expires * 1000);
    let _ = writeln!(
        err,
        "podssh net: added the member {name} ({role}) with the key {}: the net {net}, serial {serial}, until {}, in {}",
        identity.public().fingerprint(),
        crate::pairs::utc(signed.doc.expires * 1000),
        kept.display()
    );
    let _ = writeln!(
        err,
        "podssh net: the token is in {file}, for one join until {until}: on the device, podssh net join --token-file \
         FILE --owner {}",
        sign::owner_fingerprint(&signed.doc.owner)
    );
    let _ = writeln!(
        err,
        "podssh net: warning: {file} holds {name}'s key, which the net lets in from now until podssh net rm {name} \
         or the document's end, whether a device joins or not; --ttl bounds the join alone. Keep it as a key, and \
         remove the member with podssh net rm {name} if the token leaks or is not used"
    );
    edit::warn(note, err);
    // The owner's host is often the client too: which of its keys the net needs (T-1220).
    let _ = writeln!(err, "podssh net: {}", super::member_key::client_line(&signed.doc));
    let _ = writeln!(out, "{name}: a token for the net {net} in {file}, until {until}");
    Ok(0)
}

/// What a mint made: the document signed and kept, its file, the warning of
/// a replace not proved on disk, the token's text and its end.
type Made = (sign::Signed, std::path::PathBuf, Option<String>, Zeroizing<String>, i64);

/// The member signed in, the document kept, and the token made.
fn mint(
    args: &NetArgs,
    held: &store::Held,
    name: &str,
    role: &str,
    ttl: i64,
    days: i64,
    identity: &Identity,
) -> Result<Made, Refusal> {
    let doc = &held.signed.doc;
    let signing = sign::signing_for(&doc.owner, args.owner_key.as_deref().map(Path::new)).map_err(Refusal::config)?;
    let member = Member {
        name: name.to_string(),
        key: KeyName::Key(identity.public()),
        roles: vec![role.to_string()],
        tickets: Default::default(),
        routes: Vec::new(),
        relay: None,
        shares: Vec::new(),
        tunnel: None,
    };
    let issued = now();
    let (next, _) = edit::with_member(doc, &member, issued, issued + days * 86_400)?;
    let signed = sign::sign_with(&next, &signing).map_err(Refusal::config)?;
    let mut id = [0u8; 16];
    OsEntropy.fill(&mut id).map_err(|e| Refusal::config(format!("no id for the token: {e}")))?;
    let id = token::hex(&id);
    let minted = Minted {
        id: &id,
        net: &next.name,
        owner: &next.owner,
        member: name,
        role,
        issued,
        expires: issued + ttl,
        identity,
        signed: &signed,
    };
    // The token is made before the document is kept: a token that cannot be
    // signed adds no member.
    let text = token::text(&minted, &signing).map_err(Refusal::config)?;
    let (kept, note) =
        store::keep_own(&signed).map_err(|why| Refusal { message: why, code: sysexits::EX_CANTCREAT })?;
    Ok((signed, kept, note, text, issued + ttl))
}

/// A new key for the member, from the system's random source.
fn new_key() -> Result<Identity, Refusal> {
    let mut seed = Zeroizing::new([0u8; 32]);
    OsEntropy.fill(&mut seed[..]).map_err(|e| Refusal::config(format!("no key for the member: {e}")))?;
    Ok(Identity::from_seed(&seed))
}

/// `--role ROLE`: one of the roles, node by default.
fn role(text: Option<&str>) -> Result<String, Refusal> {
    let text = text.unwrap_or("node").trim();
    match doc::ROLES.contains(&text) {
        true => Ok(text.to_string()),
        false => Err(Refusal::usage(format!("--role {text:?}: one role of {}", doc::ROLES.join(", ")))),
    }
}

/// `--ttl DURATION`: how long the token can join, from a minute to 30 days
/// (30s, 15m, 2h, 720h), an hour by default; whole seconds.
pub(super) fn ttl(text: Option<&str>) -> Result<i64, Refusal> {
    let Some(text) = text else { return Ok(token::TTL) };
    let range =
        || format!("--ttl {text}: from 1m to 720h (30 days), as 30s, 15m or 2h; a token ends, and a long one is a key");
    let parsed = crate::non_interactive::parse_duration("--ttl", text).map_err(|_| Refusal::usage(range()))?;
    if parsed.subsec_nanos() != 0 {
        return Err(Refusal::usage(range()));
    }
    match i64::try_from(parsed.as_secs()) {
        Ok(seconds) if (token::LEAST_TTL..=token::MOST_TTL).contains(&seconds) => Ok(seconds),
        _ => Err(Refusal::usage(range())),
    }
}
