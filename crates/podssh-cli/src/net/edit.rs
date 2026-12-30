//! The owner's commands of `podssh net` (T-429): `init NAME`, `add NAME
//! KEY`, `rm NAME` (or `rm KEY`, T-1372) and `renew`, the policy's `set FILE` and `clear`
//! (T-430, `super::policy_cmd`), and a gateway's `set NAME FILE` and `rm
//! NAME` (T-902, `super::gateway_cmd`). Each signs a new document with the owner's
//! key, its serial one higher than the one held, and keeps it in place of
//! that one; the owner then gives the file to the other ends, or lets the
//! ends of the net pass it on. The invitation by a code (T-616,
//! `super::invite`) adds its member by the change of `add`.

use std::io::Write;
use std::path::{Path, PathBuf};

use podssh_relay::identity::KeyName;
use serde_json::Value;

use super::doc::{self, Doc, Member};
use super::removed::{self, Removed};
use super::sign;
use super::{held, now, store, NetArgs};
use crate::exitmap::sysexits;
use crate::relay_settings::Refusal;

/// How long a document lasts when `--days` names nothing: a year, as a
/// tailnet's node keys need their owner again after some months.
const DAYS: i64 = 365;
/// The longest that `--days` gives: ten years.
const MAX_DAYS: i64 = 3650;

/// Run one of the owner's subcommands.
pub(super) fn run(word: &str, args: &NetArgs, err: &mut dyn Write) -> Result<i32, Refusal> {
    let days = days(args.days.as_deref())?;
    let (issued, key) = (now(), args.owner_key.as_deref().map(Path::new));
    let expires = issued + days * 86_400;
    if word == "init" {
        return init(&args.args[0], key, issued, expires, err);
    }
    let held = held()?;
    let before = &held.signed.doc;
    let (next, said) = match word {
        "add" => add(before, args, issued, expires)?,
        "rm" => rm(before, &args.args[0], issued, expires)?,
        "policy" => super::policy_cmd::change(before, args, issued, expires, err)?,
        "gateway" => super::gateway_cmd::change(before, args, issued, expires, err)?,
        _ => (before.next(issued, expires, |_| {}).map_err(data)?, "renewed".to_string()),
    };
    // A KEY that is one of this host's SSH keys opens no node's door (T-1220).
    if word == "add" {
        super::member_key::warn_ssh_key(&args.args[1], err);
    }
    // `--dry-run` (T-749): each check, the diff and the cases ran; nothing is signed.
    if args.dry_run {
        let _ = writeln!(
            err,
            "podssh net: {said}: a dry run: nothing is signed, and the net {} stays at serial {}",
            before.name, before.serial
        );
        return Ok(0);
    }
    let signing = sign::signing_for(&before.owner, key).map_err(Refusal::config)?;
    let signed = sign::sign_with(&next, &signing).map_err(Refusal::config)?;
    let (path, note) =
        store::keep_own(&signed).map_err(|why| Refusal { message: why, code: sysexits::EX_CANTCREAT })?;
    let until = crate::pairs::utc(next.expires * 1000);
    let _ = writeln!(
        err,
        "podssh net: {said}: the net {}, serial {}, until {until}, in {}; give the file to each other end (podssh net \
         take FILE), or let the ends of the net pass it on",
        next.name,
        next.serial,
        path.display()
    );
    warn(note, err);
    for gone in removed::dropped(before, &next) {
        let _ = writeln!(err, "podssh net: warning: {}", forgotten(&gone));
    }
    Ok(0)
}

/// The words of a removed key that the full list lost.
fn forgotten(gone: &Removed) -> String {
    format!(
        "the list of removed keys holds {} at most, and the oldest is off it now: {} (serial {}); a grant for it that \
         has not ended counts again, so name its serial in the nodes' --revoked FILE",
        removed::MOST,
        gone.key,
        gone.serial
    )
}

/// The one warning of a replace that is not proved on disk (T-805).
pub(super) fn warn(note: Option<String>, err: &mut dyn Write) {
    if let Some(note) = note {
        let _ = writeln!(err, "podssh net: warning: {note}");
    }
}

/// `--days N`: 1 to [`MAX_DAYS`], else [`DAYS`].
pub(super) fn days(text: Option<&str>) -> Result<i64, Refusal> {
    let Some(text) = text else { return Ok(DAYS) };
    match text.parse::<i64>() {
        Ok(n) if (1..=MAX_DAYS).contains(&n) => Ok(n),
        _ => Err(Refusal::usage(format!("--days {text}: a number of days, 1 to {MAX_DAYS}"))),
    }
}

fn data(why: String) -> Refusal {
    Refusal { message: why, code: sysexits::EX_DATAERR }
}

/// `init NAME`: the first document, with no member, signed by the key of
/// `--owner-key`, else `~/.ssh/id_ed25519`.
fn init(name: &str, key: Option<&Path>, issued: i64, expires: i64, err: &mut dyn Write) -> Result<i32, Refusal> {
    doc::check_name(name).map_err(|why| Refusal::usage(format!("the net's name {why}")))?;
    if let Ok(Some(held)) = store::held() {
        return Err(Refusal::config(format!(
            "this host holds the net {} already ({}); {} names another file for another net",
            held.signed.doc.name,
            held.path.display(),
            store::ENV
        )));
    }
    let key: PathBuf = match key {
        Some(path) => path.to_path_buf(),
        None => default_key().ok_or_else(|| {
            Refusal::config(
                "no owner's key: name one with --owner-key FILE, or make ~/.ssh/id_ed25519 with podssh keygen -t \
                 ed25519",
            )
        })?,
    };
    let (owner, signing) = sign::owner_of(&key).map_err(Refusal::config)?;
    let first = Doc::new(name, &owner, issued, expires).map_err(Refusal::usage)?;
    let signed = sign::sign_with(&first, &signing).map_err(Refusal::config)?;
    let (path, note) =
        store::keep_own(&signed).map_err(|why| Refusal { message: why, code: sysexits::EX_CANTCREAT })?;
    let _ = writeln!(
        err,
        "podssh net: the net {name}, serial 1, of the owner {}, until {}, in {}; add its members with podssh net add \
         NAME KEY, or a device by a code with podssh net invite NAME",
        sign::owner_fingerprint(&owner),
        crate::pairs::utc(expires * 1000),
        path.display()
    );
    warn(note, err);
    Ok(0)
}

/// `~/.ssh/id_ed25519`, when it is there.
fn default_key() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".ssh").join("id_ed25519")).filter(|path| path.exists())
}

/// `add NAME KEY`: the member, or a new key, roles, tickets, routes, relay
/// host, shares or tunnel of one; each field that the command does not name
/// stays (T-1116, `super::merge`).
fn add(before: &Doc, args: &NetArgs, issued: i64, expires: i64) -> Result<(Doc, String), Refusal> {
    let (name, word) = (&args.args[0], &args.args[1]);
    doc::check_member_name(name).map_err(|why| Refusal::usage(format!("the member's name {why}")))?;
    let key = podssh_relay::identity::allow::key_name(word).ok_or_else(|| {
        Refusal::usage(format!(
            "{word:?} is not a key: give {}; a node says its key as it starts",
            podssh_relay::identity::allow::FORMS
        ))
    })?;
    not_auto(name)?;
    let (member, said) = super::merge::member(before.member(name), name, key, args)?;
    let (next, _) = with_member(before, &member, issued, expires)?;
    Ok((next, said))
}

/// A ticket of `kind` (`iroh`, `derp`) as the member's entry keeps it,
/// once it reads as one that names `key`.
pub(super) fn ticket(kind: &str, text: &str, key: &KeyName) -> Result<String, Refusal> {
    let (kept, node) = match kind {
        "derp" => {
            let ticket =
                crate::ssh::derp::parse_ticket(text).map_err(|why| Refusal::usage(format!("--derp-ticket: {why}")))?;
            (ticket.to_string(), ticket.node)
        }
        _ => (text.to_string(), iroh_node(text).map_err(|why| Refusal::usage(format!("--iroh-ticket: {why}")))?),
    };
    match key.matches(&node) {
        true => Ok(kept),
        false => Err(Refusal::usage(format!("--{kind}-ticket names the node {node}, not {key}"))),
    }
}

/// The next document, with `member` added or in the place of the member of
/// its name, and what to say of it.
pub(super) fn with_member(before: &Doc, member: &Member, issued: i64, expires: i64) -> Result<(Doc, String), Refusal> {
    let name = member.name.as_str();
    let said = match before.member(name) {
        Some(_) => format!("replaced the member {name}"),
        None => format!("added the member {name}"),
    };
    let value = doc::member_value(member);
    let next = before.next(issued, expires, |list: &mut Vec<Value>| {
        list.retain(|m| m.get("name").and_then(Value::as_str) != Some(name));
        list.push(value);
    });
    Ok((next.map_err(data)?, said))
}

/// A member's name that is not `auto`, the word of `--exit auto` (T-432):
/// `net add` and `net invite`.
pub(super) fn not_auto(name: &str) -> Result<(), Refusal> {
    match name == crate::exit::auto::AUTO {
        true => Err(Refusal::usage(format!(
            "the member's name {name:?} is the word of --exit auto, which finds the exit by the net's routes: name the \
             member otherwise"
        ))),
        false => Ok(()),
    }
}

/// `--routes RANGES` of `add` (T-432): each a range, as the exit's own
/// `--routes` reads it, a prefix that sets bits past it refused (T-635), and
/// only for a member with the role exit, as no other dials an address for
/// the net.
pub(super) fn routes(text: Option<&str>, roles: &[String]) -> Result<Vec<String>, Refusal> {
    let Some(text) = text else { return Ok(Vec::new()) };
    if !roles.iter().any(|role| role == "exit") {
        return Err(Refusal::usage("--routes names the private ranges of an exit: give --roles with exit too"));
    }
    let mut words: Vec<String> = Vec::new();
    for word in text.split(',').map(str::trim) {
        if let Err(why) = super::policy_words::Range::strict(word) {
            return Err(Refusal::usage(format!("--routes {text}: {why}")));
        }
        if !words.iter().any(|w| w == word) {
            words.push(word.to_string());
        }
    }
    Ok(words)
}

/// `--relay-host HOST[:PORT]` of `add` (T-617): where the member's relay role
/// serves its signed list, one host as `--relay-host` takes it, written as
/// `host` or `host:port`; only for a member with the role relay, as no other
/// signs a list. One host: a client asks it once a day, and the role's own
/// list names the hosts of its sessions.
pub(super) fn relay_host(text: Option<&str>, roles: &[String]) -> Result<Option<String>, Refusal> {
    let Some(text) = text else { return Ok(None) };
    if !roles.iter().any(|role| role == "relay") {
        return Err(Refusal::usage("--relay-host is where a relay role serves its list: give --roles with relay too"));
    }
    if text.contains(',') {
        return Err(Refusal::usage(format!(
            "--relay-host {text}: one host, HOST[:PORT], where the member's role serves its list"
        )));
    }
    let relay = podssh_relay::relay::parse_relay(text).map_err(|why| Refusal::usage(format!("--relay-host: {why}")))?;
    Ok(Some(podssh_relay::token::relay_name(&relay)))
}

/// `--tunnel-host HOST` of `add` (T-1113): the name of the node's tunnel of
/// Cloudflare's, a DNS name as `cf://HOST` takes it, in lower case, by the
/// check that `node://NAME` reads it with (T-1116); only for a member with
/// the role node, as only a node serves sessions there.
pub(super) fn tunnel_host(text: Option<&str>, roles: &[String]) -> Result<Option<String>, Refusal> {
    let Some(text) = text else { return Ok(None) };
    if !roles.iter().any(|role| role == "node") {
        return Err(Refusal::usage("--tunnel-host names a node's tunnel: give --roles with node too"));
    }
    super::lookup::tunnel_name(text).map(Some).map_err(|why| {
        Refusal::usage(format!(
            "--tunnel-host {text:?} is not the DNS name of the node's tunnel, as cf://HOST takes it: {why}"
        ))
    })
}

/// `--shares NAMES` of `add` (T-433): the names of a node's shares, each a
/// route's name, as `podssh share` takes it, once each; only for a member
/// with the role share, which the owner gives a node whose shares the net
/// lists. The node serves what its own file holds: this is the list that
/// `podssh share ls --net` shows.
pub(super) fn shares(text: Option<&str>, roles: &[String]) -> Result<Vec<String>, Refusal> {
    let Some(text) = text else { return Ok(Vec::new()) };
    if !roles.iter().any(|role| role == "share") {
        return Err(Refusal::usage("--shares names a node's shares: give --roles with share too"));
    }
    let mut names: Vec<String> = Vec::new();
    for name in text.split(',').map(str::trim) {
        podssh_ws::names::check_named(name, "a share's name")
            .map_err(|why| Refusal::usage(format!("--shares {text}: {why}")))?;
        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    Ok(names)
}

/// `rm NAME`: the member gone; each end that holds the new document
/// refuses its key at its next session, with each credential (T-1372). `rm
/// KEY` removes the member of that key, or keeps a key that is no member's
/// as removed: one that an earlier podssh took off, which kept no list.
fn rm(before: &Doc, word: &str, issued: i64, expires: i64) -> Result<(Doc, String), Refusal> {
    let key = podssh_relay::identity::allow::key_name(word);
    let of_key = |m: &&Member| key.as_ref().is_some_and(|key| removed::one_key(&m.key, key));
    let Some(member) = before.member(word).or_else(|| before.members.iter().find(of_key)) else {
        let Some(key) = key else {
            return Err(Refusal::usage(format!("the net {} has no member {word}", before.name)));
        };
        let mut list = before.removed.clone();
        removed::put(&mut list, &key, before.serial + 1);
        let next = before.next_whole(issued, expires, |whole| {
            whole.insert(removed::FIELD.into(), removed::value(&list));
        });
        return Ok((next.map_err(data)?, format!("the key {key}, no member's now, is kept as removed")));
    };
    let name = member.name.as_str();
    let next = before.next(issued, expires, |list: &mut Vec<Value>| {
        list.retain(|m| m.get("name").and_then(Value::as_str) != Some(name));
    });
    Ok((next.map_err(data)?, format!("removed the member {name}")))
}

/// The node that an iroh ticket names: parsed whole in a build with the
/// road; without it, read up to its key (T-1116, `super::iroh_ticket`), so
/// that no build signs a word that is no ticket.
#[cfg(feature = "iroh")]
fn iroh_node(text: &str) -> Result<podssh_relay::identity::PublicKey, String> {
    let addr = pod_iroh::ticket::parse(text)?;
    Ok(pod_iroh::keys::identity_key(&addr.id))
}

#[cfg(not(feature = "iroh"))]
fn iroh_node(text: &str) -> Result<podssh_relay::identity::PublicKey, String> {
    super::iroh_ticket::node_of(text)
}
