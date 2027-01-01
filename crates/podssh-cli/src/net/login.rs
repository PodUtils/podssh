//! A login at this node by the net (T-1228): `podssh serve NAME` asks it
//! for each SSH connection whose end-to-end channel proved the client's
//! key. The key is the channel's peer, never a word of the client's; the
//! document is the one held here, whose signature the store checked
//! against the net's owner, read again at each login. A document that is
//! missing, untrusted, ended, or too old (`--net-url`, T-715) lets no login
//! in; so does a node or a peer that it does not name, and a policy with no
//! rule `ssh` for them (`super::policy_ssh`).
//!
//! Which key the channel proved, and this node's own, come from the
//! channel itself, set while it opens the session's target
//! (`ends::opening`, as `ends::granted` is): a session that no channel
//! opened (`--no-e2e`, `--stdio`, `--listen`) has none, and no login by
//! the net.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use podssh_relay::identity::PublicKey;
use podssh_ssh::server::ByChannel;
pub use podssh_ssh::server::{Granted, Refusal};

use super::doc::Doc;
use super::policy_ssh::{self, Account};
use super::store;

/// The login of the session whose target the channel opens now, for
/// `podssh serve NAME`: None where no channel proved a key. The keys are a
/// task-local of pod-e2e's open, so call it before any spawn.
pub fn by_channel() -> Option<ByChannel> {
    let opening = podssh_relay::e2e::ends::opening()?;
    let (me, peer) = (opening.node, opening.peer);
    Some(Arc::new(move || verdict(&me, &peer, account())))
}

/// The end of a login by the net at `podssh serve NAME` (T-1319): once a list
/// changed and no rule lets the login in more, with the last good document;
/// never for a session that logged in by a key of its own.
pub fn lost(login: ByChannel) -> Option<(ByChannel, impl std::future::Future<Output = String> + Send + 'static)> {
    let opening = podssh_relay::e2e::ends::opening()?;
    let (me, peer) = (opening.node, opening.peer);
    // Before the login, so that a change after its answer is not lost.
    let mut changes = podssh_relay::e2e::door().changes();
    let granted = Arc::new(AtomicBool::new(false));
    let noted = granted.clone();
    let login: ByChannel = Arc::new(move || {
        let answer = login();
        noted.fetch_or(answer.is_ok(), Ordering::SeqCst);
        answer
    });
    let lost = async move {
        loop {
            changes.next().await;
            if !granted.load(Ordering::SeqCst) {
                continue;
            }
            if let Err(why) = stays(&me, &peer, account()) {
                return format!("ended a session of the key {peer}: its login by the net: {why}");
            }
        }
    };
    Some((login, lost))
}

/// Whether a login by the net stays, by the last good document: what only
/// shuts the door for new logins (a document that ended, a copy too old)
/// ends none.
fn stays(me: &PublicKey, peer: &PublicKey, account: &Account) -> Result<(), String> {
    let Some(held) = super::door::net_was() else { return Ok(()) };
    match judge(Ok(Some(held.signed.doc.clone())), None, me, peer, account, i64::MIN) {
        Ok(_) => Ok(()),
        Err(Some(refusal)) => Err(refusal.why),
        Err(None) => Err("the net does not name this node and that key together now".into()),
    }
}

/// The account that runs serve, which each session runs as: read once.
fn account() -> &'static Account {
    static ACCOUNT: OnceLock<Account> = OnceLock::new();
    ACCOUNT.get_or_init(Account::running)
}

/// The net's answer to a login of `peer` at the node `me` as `account`,
/// with the document held here now. `Err(None)`: the net says nothing (no
/// net here, or the peer is no member), so the key's own refusal stands;
/// `Err(Some(refusal))`: why no rule lets it, for serve's line, and for a
/// member that no rule lets in, what it may learn (T-1279).
pub fn verdict(me: &PublicKey, peer: &PublicKey, account: &Account) -> Result<Granted, Option<Refusal>> {
    if !store::on() {
        return Err(None);
    }
    let closed = super::remote::door_closed();
    // As the door reads it: the last document that the node saw, or a later
    // one.
    let held = match store::held() {
        Ok(None) => Ok(None),
        _ => store::door_of(me),
    };
    if let Ok(Some(held)) = &held {
        super::door::saw_net(held);
    }
    let held = held.map(|held| held.map(|held| held.signed.doc));
    judge(held, closed, me, peer, account, super::now())
}

/// [`verdict`] on what was read: the held document (`Err` when it failed
/// its check), the closed door of a copy too old, and the time now.
pub fn judge(
    held: Result<Option<Doc>, String>,
    closed: Option<String>,
    me: &PublicKey,
    peer: &PublicKey,
    account: &Account,
    now: i64,
) -> Result<Granted, Option<Refusal>> {
    let doc = match held {
        Ok(Some(doc)) => doc,
        Ok(None) => return Err(None),
        // A document that fails its check grants nothing, as at the door.
        Err(why) => return Err(node_only(format!("the net's document cannot be trusted, so it lets no login: {why}"))),
    };
    let Some(mine) = doc.member_of_key(me) else { return Err(None) };
    if let Some(why) = closed {
        return Err(node_only(format!("the net lets no login: {why}")));
    }
    if doc.expires <= now {
        return Err(node_only(format!(
            "the net {}'s document (serial {}) ended, so it lets no login; its owner renews it",
            doc.name, doc.serial
        )));
    }
    let Some(member) = doc.member_of_key(peer) else { return Err(None) };
    match policy_ssh::login(&doc, member, &mine.name, account) {
        Ok(by) => {
            let who = format!("the member {} of the net {}", member.name, doc.name);
            Ok(Granted { key: peer.fingerprint(), who, by })
        }
        // The client learns the rule that would let it in and no more: no
        // serial, no number or word of another rule, no state of the
        // document (T-1279, SECURITY.md).
        Err(why) => {
            let told = policy_ssh::told(&doc.name, &member.name, &mine.name, account);
            Err(Some(Refusal { why, told: Some(told) }))
        }
    }
}

/// A refusal that only the node's log hears: the state of the net's
/// document is no word for a member that it refuses.
fn node_only(why: String) -> Option<Refusal> {
    Some(Refusal { why, told: None })
}

#[cfg(test)]
#[path = "login_tests.rs"]
mod tests;
