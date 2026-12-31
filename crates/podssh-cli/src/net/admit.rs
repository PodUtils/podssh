//! The net at a node (T-429): who comes in, and the document that two ends
//! of the net give each other in the end-to-end channel.
//!
//! A node whose key is a member of the document held lets in each member of
//! it, read again for each session, so that a member removed by a newer
//! document is refused at its next session; the keys of `--allow` come in
//! beside them. A node that is no member keeps its door as before. A
//! document that ended lets nobody in by the net, as a node key that
//! expired leaves its tailnet: its owner signs a new one (`podssh net
//! renew`). The net's policy (T-430, `super::policy`) narrows "each member"
//! to what its rules let each reach: this node, with no route or with the
//! route that the operator named. An exit (T-431) lets a member out only
//! where the owner gave this node the role `exit`, and the policy lets it
//! reach the node's egress, for a public address, or the address's range.
//! A node of the DERP road with no `--allow` has the members alone for its
//! door (T-452), as any key reaches it. A node whose net comes from a URL
//! (T-715, `super::remote`) closes the net's door when its copy is too old.
//! A key that the net's owner removed comes in by no grant and no bearer
//! either ([`Netted::kept_out`], T-1372); a line of `--allow` is the word of the
//! node's own owner, and stands. A node that its own net removed lets
//! nobody in by the pair's token. An open session asks again when a list
//! changed ([`super::stays`], T-1319).

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use podssh_relay::e2e::ends::Admit;
use podssh_relay::e2e::Ask;
use podssh_relay::identity::PublicKey;
use podssh_relay::reverse::routes::Grant;

use super::policy::{self, Want};
use super::stays::Stays;
use super::store;
use crate::net::door::Reads;

pub use super::docs::install;

/// What the net says of a peer at this node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The peer is a member, and this node too, of a document in force.
    Member(String),
    /// This node is a member, and the net does not let the peer in: why.
    Refused(String),
    /// This node is in no net that it holds: the net says nothing.
    Outside,
}

/// What a peer asks of this node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asks<'a> {
    /// Its target with no route, or a route, as the channel names it.
    Target(Option<&'a str>),
    /// Anything of it: the door of a road before the channel, which knows no
    /// route yet.
    Any,
    /// Its egress, or a range: an exit's door, before the name of the
    /// target resolves (T-431).
    Egress,
    /// One address that the exit would dial: a public one is its egress,
    /// another one an address of a range (T-431, T-432).
    Dial { addr: IpAddr, public: bool },
}

impl<'a> Asks<'a> {
    /// What the channel's ask asks of this node.
    pub fn of(ask: &'a Ask) -> Asks<'a> {
        match ask {
            Ask::Target => Asks::Target(None),
            Ask::Route(name) => Asks::Target(Some(name.as_str())),
            Ask::Exit { .. } => Asks::Egress,
        }
    }
}

/// The net's verdict on `peer` at the node `me`, now, for what it asks.
pub fn verdict(me: &PublicKey, peer: &PublicKey, asks: Asks<'_>) -> Verdict {
    looked(me, peer, asks).0
}

/// [`verdict`], and whether a document that names `me` was read for it: as a
/// member, or as a key that the net's owner removed.
fn looked(me: &PublicKey, peer: &PublicKey, asks: Asks<'_>) -> (Verdict, bool) {
    let held = store::door();
    if let Ok(Some(held)) = &held {
        crate::net::door::saw_net(held);
    }
    let names = matches!(&held, Ok(Some(held)) if names(&held.signed.doc, me));
    // A net of --net-url whose copy is too old lets nobody in (T-715).
    let said = match super::remote::door_closed() {
        Some(why) => Verdict::Refused(why),
        None => judged(held, me, peer, asks),
    };
    (said, names)
}

pub(super) fn names(doc: &super::doc::Doc, me: &PublicKey) -> bool {
    doc.member_of_key(me).is_some() || doc.removed_key(me).is_some()
}

fn judged(held: Result<Option<store::Held>, String>, me: &PublicKey, peer: &PublicKey, asks: Asks<'_>) -> Verdict {
    let held = match held {
        Ok(Some(held)) => held,
        Ok(None) => return Verdict::Outside,
        // A setting that names no place, a named file that is not there, a
        // document that is there and fails its check lets nobody in by the
        // net: a node that could not tell would let in a removed member.
        Err(why) => return Verdict::Refused(format!("the net's document cannot be trusted: {why}")),
    };
    by_doc(&held.signed.doc, me, peer, asks, super::now())
}

/// The verdict of `doc` at `now`, in seconds since 1970.
pub(super) fn by_doc(doc: &super::doc::Doc, me: &PublicKey, peer: &PublicKey, asks: Asks<'_>, now: i64) -> Verdict {
    let Some(mine) = doc.member_of_key(me) else {
        return doc.removed_key(me).map_or(Verdict::Outside, |serial| Verdict::Refused(node_removed(doc, me, serial)));
    };
    if doc.expires <= now {
        let ended = crate::pairs::utc(doc.expires * 1000);
        return Verdict::Refused(format!(
            "the net {}'s document (serial {}) ended at {ended}; its owner renews it with podssh net renew",
            doc.name, doc.serial
        ));
    }
    let Some(member) = doc.member_of_key(peer) else { return Verdict::Refused(not_member(doc, peer)) };
    let want = match asks {
        Asks::Target(route) => Want::Node { node: &mine.name, route },
        Asks::Any => Want::AnyOf(&mine.name),
        Asks::Egress => Want::Egress(&mine.name),
        Asks::Dial { public: true, .. } => Want::Exit(&mine.name),
        Asks::Dial { addr, public: false } => Want::Addr(addr),
    };
    // An exit lends this host's egress only with the owner's word for it.
    if matches!(asks, Asks::Egress | Asks::Dial { .. }) && !mine.has_role("exit") {
        return Verdict::Refused(no_role(doc, &mine.name));
    }
    match policy::check(doc, member, want) {
        Ok(_) => Verdict::Member(member.name.clone()),
        Err(why) => Verdict::Refused(why),
    }
}

/// Who may reach the node `me`, with the route that it names: the members
/// of its net that the policy lets, and the keys of `allow`, which the
/// policy does not narrow; with no net and no allowlist, each operator, as
/// the relay's connect token decided who reaches the node.
pub fn admit(allow: Option<PathBuf>, me: PublicKey) -> Arc<Admit> {
    install(true);
    crate::net::door::watch_net();
    let file = crate::channel::admit_of(allow.clone());
    let (netted, stays) = (Netted::of(&me), Stays::new(me, allow.clone()));
    let new = move |peer: &PublicKey, ask: &Ask| match netted.verdict(&me, peer, Asks::of(ask)) {
        Verdict::Member(_) => Ok(()),
        Verdict::Outside => {
            if allow.is_none() {
                crate::net::door::by_token();
            }
            file(peer, ask)
        }
        Verdict::Refused(why) if allow.is_some() => match file(peer, ask) {
            Ok(()) => {
                said_removed(peer);
                Ok(())
            }
            Err(also) => Err(format!("{why}, and {also}")),
        },
        Verdict::Refused(why) => Err(why),
    };
    Arc::new(move |peer: &PublicKey, ask: &Ask| match crate::net::door::reads() {
        Reads::Now => new(peer, ask),
        Reads::LastGood { by_token } => stays.asks(peer, ask, by_token),
    })
}

/// Whether the net was a door of this node in this run: a document that
/// names the node was read. A net that then goes leaves no wider door than
/// there was. A read that fails refuses its own session alone: one fault of a
/// disk must not shut a node of no net until its next start (T-1412).
pub(crate) struct Netted(AtomicBool);

/// The part of the run that keeps it for `me`, also for the next binary.
fn netted(me: &PublicKey) -> String {
    format!("net-door {}", &me.hex()[..16])
}

impl Netted {
    pub(crate) fn of(me: &PublicKey) -> Netted {
        let door = Netted(AtomicBool::new(false));
        door.verdict(me, me, Asks::Any);
        door
    }

    /// Seen here, by another door of this run, or by the binary before.
    pub(super) fn was(&self, me: &PublicKey) -> bool {
        self.0.load(Ordering::SeqCst) || crate::node_upgrade::parts::part(&netted(me)).is_some()
    }

    fn verdict(&self, me: &PublicKey, peer: &PublicKey, asks: Asks<'_>) -> Verdict {
        let (said, names) = looked(me, peer, asks);
        if names {
            self.saw(me);
        }
        match said {
            Verdict::Outside if self.was(me) => Verdict::Refused(net_gone(me)),
            said => said,
        }
    }

    pub(super) fn saw(&self, me: &PublicKey) {
        if !self.0.swap(true, Ordering::SeqCst) {
            crate::node_upgrade::parts::keep(&netted(me), &[]);
        }
    }

    /// Why the node `me` lets `peer` in by no credential that somebody else
    /// made for it (T-1372): the owner of the node's net removed the key.
    /// None for each other key, a guest's too, and at a node that no net
    /// named in this run. Neither the document's end nor a copy too old
    /// ends a removal. A list that is not to be read, or that went while the
    /// node ran, may name the key, so it keeps each one out.
    pub(crate) fn kept_out(&self, me: &PublicKey, peer: &PublicKey) -> Option<String> {
        let held = match store::door() {
            Ok(Some(held)) => {
                crate::net::door::saw_net(&held);
                held
            }
            Ok(None) => return self.was(me).then(|| net_gone(me)),
            Err(why) => {
                return Some(format!("the net's document, which names the removed keys, cannot be trusted: {why}"))
            }
        };
        let doc = &held.signed.doc;
        if names(doc, me) {
            self.saw(me);
        }
        doc.removed_key(peer).filter(|_| self.was(me)).map(|_| not_member(doc, peer))
    }
}

/// Why nobody comes in by a net that went while the node ran, and what the
/// net's owner does: a member that connects brings the newer document.
pub(super) fn net_gone(me: &PublicKey) -> String {
    format!(
        "the net was this node's door, and no net that it holds names it now: the net's owner adds this node again \
         with podssh net add NAME {me}, then connects, which brings the newer document; a key of --allow still \
         comes in"
    )
}

/// One line for a removed key that a line of `--allow` lets in: the net's
/// owner and the node's may be two persons, or one who forgot the file.
fn said_removed(peer: &PublicKey) {
    let Some(held) = store::held_or_none() else { return };
    let doc = &held.signed.doc;
    if let Some(serial) = doc.removed_key(peer) {
        podssh_ssh::err_line!(
            "podssh: the net: the owner of the net {} removed the key {peer} (serial {serial}), and a line of this \
             node's --allow lets it in",
            doc.name
        );
    }
}

/// The words of a peer that the net held here does not name (T-1220): the
/// key is the peer's end-to-end key, so the owner's command names it.
pub(super) fn not_member(doc: &super::doc::Doc, peer: &PublicKey) -> String {
    if let Some(serial) = doc.removed_key(peer) {
        return format!(
            "it is not a member of the net {} (serial {}): its owner removed this key in serial {serial}, so no grant \
             and no bearer lets it in; podssh net add NAME {} takes it back",
            doc.name,
            doc.serial,
            peer.fingerprint()
        );
    }
    format!(
        "it is not a member of the net {} (serial {}): a member is a client's podssh key (client.key, or \
         --client-key), never its SSH key; the net's owner adds this one with podssh net add NAME {}, and this node \
         takes the newer document from that client's channel or by podssh net take",
        doc.name,
        doc.serial,
        peer.fingerprint()
    )
}

/// The words of a node that its own net removed (T-1372), at its start and
/// at each session that it refuses.
fn node_removed(doc: &super::doc::Doc, me: &PublicKey, serial: u64) -> String {
    format!(
        "the owner of the net {} removed this node's key in serial {serial}, so the pair's token lets nobody in, only \
         a key of --allow or a grant of this node does; its owner takes it back with podssh net add NAME {}, and the \
         next client that holds the newer document brings it here, or podssh net take does",
        doc.name,
        me.fingerprint()
    )
}

/// The words of a node that the owner gave no role `exit`.
fn no_role(doc: &super::doc::Doc, name: &str) -> String {
    format!(
        "the net {}'s document (serial {}) gives {name} no role exit, so its exit lets nobody out; its owner adds \
         it with podssh net add {name} KEY --roles node,exit",
        doc.name, doc.serial
    )
}

/// Whether the node `me` may lend its egress as it starts (T-431): a member
/// of a net in force with the role `exit`, its line and the routes that the
/// document lists for it (T-432); else why not.
pub fn exit_ready(me: &PublicKey) -> Result<(String, Vec<String>), String> {
    let held = match store::door() {
        Ok(Some(held)) => held,
        Err(why) => return Err(format!("the net's document cannot be trusted: {why}")),
        Ok(None) => {
            return Err("this node holds no net: an exit lends its egress to the members of its net alone".into())
        }
    };
    let doc = &held.signed.doc;
    let Some(mine) = doc.member_of_key(me) else {
        return Err(format!("this node's key {me} is no member of the net {}: its owner adds it first", doc.name));
    };
    if doc.expires <= super::now() {
        return Err(format!("the net {}'s document (serial {}) ended; its owner renews it", doc.name, doc.serial));
    }
    if !mine.has_role("exit") {
        return Err(no_role(doc, &mine.name));
    }
    let who = match &doc.policy {
        None => "each member, as the net has no policy".to_string(),
        Some(policy) => format!("the members that the {} rules of its policy let", policy.rules.len()),
    };
    let line = format!("an exit of the net {} as {}: it lets out {who}, to public addresses", doc.name, mine.name);
    Ok((line, mine.routes.clone()))
}

/// Which routes each operator may use at the node `me`: those that the
/// policy lets a member use; else those of `allow`.
pub fn grant(allow: Option<PathBuf>, me: Option<PublicKey>) -> Arc<Grant> {
    let file = crate::channel::grant_of(allow.clone());
    let Some(me) = me else { return file };
    Arc::new(move |peer: &PublicKey, route: &str| match verdict(&me, peer, Asks::Target(Some(route))) {
        Verdict::Member(_) => Ok(()),
        Verdict::Outside => file(peer, route),
        Verdict::Refused(why) if allow.is_some() => file(peer, route).map_err(|also| format!("{why}, and {also}")),
        Verdict::Refused(why) => Err(why),
    })
}

/// The name of the net whose members are the door of the node `me` with no
/// `--allow` (T-452): the document held here, in force, names `me`. Else
/// why not, for the node's refusal.
pub fn member_door(me: &PublicKey) -> Result<String, String> {
    match store::place() {
        Ok(store::Place::Off) => return Err(format!("{}=no turns the net off", store::ENV)),
        Err(why) => return Err(why),
        Ok(_) => {}
    }
    let held = store::door().map_err(|why| format!("the net's document cannot be trusted: {why}"))?;
    let Some(held) = held else { return Err("this host holds no net".into()) };
    let doc = &held.signed.doc;
    if doc.member_of_key(me).is_none() {
        return Err(format!("the net {} (serial {}) does not name the node's key {me}", doc.name, doc.serial));
    }
    if doc.expires <= super::now() {
        let ended = crate::pairs::utc(doc.expires * 1000);
        return Err(format!(
            "the net {}'s document (serial {}) ended at {ended}; its owner renews it with podssh net renew",
            doc.name, doc.serial
        ));
    }
    Ok(doc.name.clone())
}

/// The name of the net held here that names `me`, also of a document that
/// ended or whose owner removed `me`: the door is the net's, shut until a
/// client brings the newer document, so the node must be online for it.
pub fn door_net(me: &PublicKey) -> Option<String> {
    let doc = store::door().ok()??.signed.doc;
    names(&doc, me).then(|| doc.name.clone())
}

/// Who may reach the node `me` on a road that any key reaches, with no
/// `--allow` (T-452): the members of its net that the policy lets, read
/// again for each session, and nobody else. Where the net says nothing (the
/// node left it, or its document went away) nobody comes in, never each
/// operator as [`admit`] lets where a relay's token is the door.
pub fn members_only(me: PublicKey) -> (Arc<Admit>, Arc<Grant>) {
    install(true);
    crate::net::door::watch_net();
    let stays = Stays::by_net(me);
    let admit: Arc<Admit> = Arc::new(move |peer: &PublicKey, ask: &Ask| match crate::net::door::reads() {
        Reads::Now => member_only(&me, peer, Asks::of(ask)),
        Reads::LastGood { by_token } => stays.asks(peer, ask, by_token),
    });
    let grant: Arc<Grant> =
        Arc::new(move |peer: &PublicKey, route: &str| member_only(&me, peer, Asks::Target(Some(route))));
    (admit, grant)
}

fn member_only(me: &PublicKey, peer: &PublicKey, asks: Asks<'_>) -> Result<(), String> {
    match verdict(me, peer, asks) {
        Verdict::Member(_) => Ok(()),
        Verdict::Refused(why) => Err(why),
        Verdict::Outside => Err("this node is in no net that it holds now, and it has no --allow".into()),
    }
}

/// The admission and the grant of the node `me`: with no `allow` on a road
/// that any key reaches (`any_key`, the DERP road), [`members_only`]; else
/// [`admit`] and [`grant`].
pub fn doors(allow: Option<PathBuf>, me: PublicKey, any_key: bool) -> (Arc<Admit>, Arc<Grant>) {
    match allow {
        None if any_key => members_only(me),
        allow => (admit(allow.clone(), me), grant(allow, Some(me))),
    }
}

/// Whether the net lets `peer` in at the node `me`: the iroh road's door,
/// which has its own allowlist, and which knows no route yet.
pub fn lets_in(me: &PublicKey, peer: &PublicKey) -> bool {
    matches!(verdict(me, peer, Asks::Any), Verdict::Member(_))
}

/// The node's line of its net as it starts, when it is a member of one.
pub fn line(me: &PublicKey) -> Option<String> {
    let held = match store::door() {
        Ok(held) => held?,
        Err(why) => return Some(format!("the net's document cannot be trusted, so it lets nobody in: {why}")),
    };
    let doc = &held.signed.doc;
    let Some(mine) = doc.member_of_key(me) else {
        return doc.removed_key(me).map(|serial| node_removed(doc, me, serial));
    };
    if doc.expires <= super::now() {
        return Some(format!(
            "the net {}'s document (serial {}) ended at {}, so it lets nobody in: its owner renews it with podssh net \
             renew, and a member that connects brings the newer one",
            doc.name,
            doc.serial,
            crate::pairs::utc(doc.expires * 1000)
        ));
    }
    let others = doc.members.len().saturating_sub(1);
    let until = crate::pairs::utc(doc.expires * 1000);
    let door = match &doc.policy {
        None => format!("its {others} other members may come in"),
        Some(policy) => {
            let rules = policy.rules.len();
            let logins = super::policy_ssh::logins_here(policy, &mine.name);
            format!("its {others} other members may come in as the {rules} rules of its policy let{logins}")
        }
    };
    Some(format!(
        "a member of the net {} as {} (serial {}, until {until}): {door}, read again for each session",
        doc.name, mine.name, doc.serial
    ))
}

#[cfg(test)]
#[path = "admit_tests.rs"]
mod tests;
