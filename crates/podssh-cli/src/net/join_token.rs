//! `podssh net join --token-file FILE` (T-1079), on a new device, with no
//! person at it and no connection: the token that `podssh net mint-token`
//! wrote on the owner's host (`super::token`). The file is a secret file
//! (`crate::secret_file`), as it holds the member's key: a link, or a file
//! that others can read, is refused (78) before a byte of it is used.
//!
//! The owner is fixed before the token is read: `--owner KEY`, or the owner
//! of the net that this host holds, which a given `--owner` must match. A
//! host with no net and no `--owner` is refused (64), as a token names its
//! own owner, and anyone can sign a token of an owner of their own.
//!
//! The token is checked whole (the owner's signature, the document's, and
//! the one net, owner, member, key and role that the two name), then its
//! scope here: that owner, and the net that this host holds. An expired
//! token, one that this host used already or joins now, and one of another
//! owner or net are refused (77); nothing is kept. Then the token's id is
//! claimed by a marker made new (`token::claim`), the member's key goes to
//! its file (`--key FILE`, else node-NAME.key in the cache, the key of
//! `podssh node NAME`), the document is taken by the rule of `take`, and
//! the token's file is removed. A step that fails gives the claim up, so
//! the token can join again; the claim kept is the record of its use.

use std::io::Write;
use std::path::Path;

use pod_core::entropy::{Entropy, NoRandom};
use podssh_relay::identity::file;
use podssh_relay::identity::KeyName;
use zeroize::Zeroizing;

use super::store::{self, Taken};
use super::token::{self, Token};
use super::{now, owner_named, sign, NetArgs};
use crate::exitmap::sysexits;
use crate::relay_settings::Refusal;

/// `join --token-file FILE`: this device, into the net of the token.
pub(super) fn run(args: &NetArgs, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, Refusal> {
    let Some(file) = args.token_file.as_deref() else {
        return Err(Refusal::usage("podssh net join --token-file FILE: the token of podssh net mint-token"));
    };
    if args.pair_mailbox.is_some() {
        return Err(Refusal::usage(
            "--pair-mailbox goes with a code: a join by --token-file meets nobody, and needs no mailbox",
        ));
    }
    let named = args.owner.as_deref().map(owner_named).transpose()?;
    let held = store::held().map_err(|why| Refusal { message: why, code: sysexits::EX_DATAERR })?;
    if named.is_none() && held.is_none() {
        return Err(Refusal::usage(
            "podssh net join --token-file needs --owner KEY on a host that holds no net: the owner's fingerprint \
             SHA256:..., which podssh net mint-token prints, as a token names its own owner, and anyone can sign one",
        ));
    }
    let path = Path::new(file);
    let text = crate::secret_file::read_up_to(path, token::MOST_FILE)
        .map(Zeroizing::new)
        .map_err(|why| Refusal { message: format!("--token-file: {why}"), code: crate::secret_file::EXIT })?;
    let token = token::read(&text).map_err(|why| data(format!("--token-file {file}: {why}")))?;
    drop(text);
    let print = sign::owner_fingerprint(&token.owner);
    let (member, short) = (token.member.as_str(), token.short());
    if let Some(named) = &named {
        if named.fingerprint() != print {
            let message = format!("the token is of the owner {print}, not {named}, which --owner names");
            return Err(noperm(format!("{message}; nothing is kept")));
        }
    }
    if let Some(held) = &held {
        let doc = &held.signed.doc;
        let mine = sign::owner_fingerprint(&doc.owner);
        if mine != print || doc.name != token.net {
            return Err(noperm(format!(
                "this host holds the net {} of the owner {mine}, and a host keeps one net: the token is for the net {} \
                 of the owner {print}; nothing is kept",
                doc.name, token.net
            )));
        }
    }
    let now = now();
    if token.expires <= now {
        return Err(noperm(format!(
            "the token {short} for {member} ended at {}: the owner mints a new one with podssh net mint-token; nothing \
             is kept",
            crate::pairs::utc(token.expires * 1000)
        )));
    }
    let place = store::place().map_err(Refusal::config)?;
    let claim = match token::claim(&place, &token.id, token.expires) {
        Ok(claim) => claim,
        Err(token::NotClaimed::Used) => {
            return Err(noperm(format!(
                "the token {short} for {member} was used on this host already, or a join of it runs now, and a token \
                 joins once: the owner mints a new one with podssh net mint-token; nothing is kept"
            )));
        }
        Err(token::NotClaimed::Fault(why)) => return Err(Refusal::config(format!("{why}; nothing is kept"))),
    };
    let joined = install_key(args.key.as_deref(), &token).and_then(|key| take(&token, err).map(|()| key));
    let key = match joined {
        Ok(key) => key,
        Err(refusal) => {
            claim.release();
            return Err(refusal);
        }
    };
    let _ = writeln!(err, "podssh net: the token {short} is used on this host: {}", claim.path.display());
    // The member's key is in its key file now: the token's copy of it goes.
    if let Err(e) = std::fs::remove_file(path) {
        let _ = writeln!(
            err,
            "podssh net: warning: {file} could not be removed ({}); remove it, as it holds the member's key",
            podssh_ws::text::said(&e)
        );
    }
    let kept = key.display();
    let _ = writeln!(
        err,
        "podssh net: this device is {member} in the net {}, its key {} in {kept}: podssh node {member} serves with \
         it, and --client-key {kept} reaches the other members as {member}",
        token.net,
        token.identity.public()
    );
    let _ = writeln!(out, "{member}: joined the net {} of the owner {print}", token.net);
    Ok(0)
}

/// The token's seed, given as the random bytes of a new key: the key file
/// is then made by the one maker of key files, with its checks and its
/// race, and holds the token's key.
struct Seed(Zeroizing<[u8; 32]>);

impl Entropy for Seed {
    fn fill(&mut self, buf: &mut [u8]) -> Result<(), NoRandom> {
        if buf.len() != self.0.len() {
            return Err(NoRandom);
        }
        buf.copy_from_slice(&self.0[..]);
        Ok(())
    }
}

/// The member's key in its file: `--key FILE`, else node-NAME.key in the
/// cache. A file that holds this key already is kept; one that holds
/// another key is refused, and never replaced.
fn install_key(named: Option<&str>, token: &Token) -> Result<std::path::PathBuf, Refusal> {
    let place = match named {
        Some(path) => file::Place::File(path.into()),
        None => file::node_place(&token.member),
    };
    let key = file::load(&place, &mut Seed(token.identity.seed()))
        .map_err(|why| Refusal::config(format!("this device's key: {why}")))?;
    let path = key.path.clone().unwrap_or_default();
    let want = token.identity.public();
    if key.identity.public() != want {
        return Err(Refusal::config(format!(
            "{} holds another key ({}) than the token's ({want}), and a key file is never replaced: --key FILE names \
             another file; nothing is kept",
            path.display(),
            key.identity.public()
        )));
    }
    Ok(path)
}

/// The token's document, taken by the rule of `podssh net take`, its first
/// owner the token's.
fn take(token: &Token, err: &mut dyn Write) -> Result<(), Refusal> {
    let owner = KeyName::parse(&sign::owner_fingerprint(&token.owner));
    let doc = &token.signed.doc;
    match store::take(&token.signed, owner.as_ref(), now()) {
        Ok(Taken::Kept { path, before, note }) => {
            let before = before.map(|serial| format!(", in place of serial {serial}")).unwrap_or_default();
            let (name, serial, path) = (&doc.name, doc.serial, path.display());
            let _ = writeln!(err, "podssh net: took the net {name}, serial {serial}{before}, in {path}");
            super::edit::warn(note, err);
            Ok(())
        }
        Ok(Taken::Same) => {
            let _ = writeln!(err, "podssh net: this host holds the net {}'s serial {} already", doc.name, doc.serial);
            Ok(())
        }
        // A newer serial held here names the member already when the owner
        // signed nothing that removed it; one that does not is the owner's
        // word, which the token does not overrule.
        Err(store::NotTaken::Older { held, .. }) if names_member(token) => {
            let _ = writeln!(err, "podssh net: this host holds the newer serial {held}, which names {}", token.member);
            Ok(())
        }
        Err(why) => Err(data(format!("the token's document: {why}; this host keeps no new net"))),
    }
}

/// Whether the document held here names the token's member with its key.
fn names_member(token: &Token) -> bool {
    let me = token.identity.public();
    store::held_or_none().is_some_and(|held| held.signed.doc.member(&token.member).is_some_and(|m| m.key.matches(&me)))
}

/// A token or a document that cannot be used (65).
fn data(message: String) -> Refusal {
    Refusal { message, code: sysexits::EX_DATAERR }
}

/// A token that this host does not take: ended, used, or of another owner
/// or net (77).
fn noperm(message: String) -> Refusal {
    Refusal { message, code: sysexits::EX_NOPERM }
}
