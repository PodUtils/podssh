//! Whether a net is the door of a node (T-1412): the net stays the door until
//! its document is here. The
//! run knows it, the binary after it by a part of the run, and each start
//! by what the node keeps beside its key (`super::latch`).

use std::sync::atomic::{AtomicBool, Ordering};

use podssh_relay::identity::PublicKey;

use super::admit::{looked, not_member, Asks, Verdict};
use super::doc::Doc;
use super::latch::{self, Last};
use super::store::{self, Place};
use crate::node_upgrade::parts;

/// `doc` names the node `me`: as a member, or as a key that its owner removed.
pub(super) fn names(doc: &Doc, me: &PublicKey) -> bool {
    doc.member_of_key(me).is_some() || doc.removed_key(me).is_some()
}

/// Whether the net was a door of this node: a document that names the node
/// was read. A read that fails refuses its own session alone: one fault of a
/// disk must not shut a node of no net until its next start.
pub(crate) struct Netted(pub(super) AtomicBool);

/// The part of the run that keeps it for `me`, also for the next binary.
pub(super) fn part(me: &PublicKey) -> String {
    format!("net-door {}", &me.hex()[..16])
}

impl Netted {
    pub(crate) fn of(me: &PublicKey) -> Netted {
        let door = Netted(AtomicBool::new(false));
        door.verdict(me, me, Asks::Any);
        // The word of a hand-over counts as the file does.
        if parts::part(&part(me)).is_some() {
            latch::note_some(me);
        }
        door
    }

    /// What the node says while the document of its net is missing: the net is
    /// the door of `me`, as seen here, by another door of this run, or by what
    /// the node keeps.
    pub(super) fn gone(&self, me: &PublicKey) -> Option<String> {
        if matches!(store::place(), Ok(Place::Off)) {
            return None;
        }
        match latch::of(me) {
            Ok(Some(last)) => Some(net_gone(me, Some(&last))),
            _ if self.was_here(me) => Some(net_gone(me, None)),
            Ok(None) => None,
            Err(why) => Some(format!(
                "whether a net is this node's door cannot be read ({why}), so nobody comes in but by a key of --allow"
            )),
        }
    }

    pub(super) fn was(&self, me: &PublicKey) -> bool {
        self.was_here(me) || self.gone(me).is_some()
    }

    /// Whether this run knows that the net was the door of `me`. It reads no
    /// file, as each open session asks at once when a list changed.
    pub(super) fn was_here(&self, me: &PublicKey) -> bool {
        self.0.load(Ordering::SeqCst) || latch::known(me) || parts::part(&part(me)).is_some()
    }

    pub(super) fn verdict(&self, me: &PublicKey, peer: &PublicKey, asks: Asks<'_>) -> Verdict {
        let (said, names) = looked(me, peer, asks);
        if names {
            self.saw(me);
        }
        match said {
            Verdict::Outside => self.gone(me).map_or(Verdict::Outside, Verdict::Refused),
            said => said,
        }
    }

    pub(super) fn saw(&self, me: &PublicKey) {
        if !self.0.swap(true, Ordering::SeqCst) {
            parts::keep(&part(me), &[]);
        }
    }

    /// Why the node `me` lets `peer` in by no credential that somebody made
    /// for it, the node's own key too (T-1372): the owner of the node's net
    /// removed the key. None for each other key, a guest's too, and at a node
    /// that no net named. Neither the document's end nor a copy too old ends a
    /// removal. A credential is read beside a list that is whole and in its
    /// time.
    pub(crate) fn kept_out(&self, me: &PublicKey, peer: &PublicKey) -> Option<String> {
        let held = match store::door_of(me) {
            Ok(Some(held)) => {
                crate::net::door::saw_net(&held);
                held
            }
            Ok(None) => return self.gone(me),
            Err(why) => {
                return Some(format!("the net's document, which names the removed keys, cannot be trusted: {why}"))
            }
        };
        let doc = &held.signed.doc;
        if names(doc, me) {
            self.saw(me);
            latch::note(me, &held.signed);
        }
        if !self.was(me) {
            return None;
        }
        match doc.removed_key(peer) {
            Some(_) => Some(not_member(doc, peer)),
            None => past(doc),
        }
    }
}

/// Why the list of removed keys of `doc` is past its time: it ended, or it is
/// a copy of `--net-url` that is too old.
fn past(doc: &Doc) -> Option<String> {
    let still = "so no grant and no bearer lets a key in until a document in force is here; a key of \
                 --allow still comes in";
    if doc.expires <= super::now() {
        return Some(format!(
            "the net {}'s document (serial {}) ended at {}, {still}; its owner renews it with podssh net renew, and a \
             member that connects brings the newer one, or podssh net take does",
            doc.name,
            doc.serial,
            crate::pairs::utc(doc.expires * 1000)
        ));
    }
    super::remote::door_closed().map(|why| format!("{why}, {still}"))
}

/// [`Netted::gone`] of a node that starts, before it has a door.
pub(crate) fn gone(me: &PublicKey) -> Option<String> {
    Netted(AtomicBool::new(false)).gone(me)
}

/// The name of the net that was the door of `me`, whose document is not here.
pub(super) fn net_before(me: &PublicKey) -> Option<String> {
    gone(me)?;
    let seen = latch::of(me).ok().flatten().and_then(|last| last.seen);
    Some(seen.map_or_else(|| "that named this node before".to_string(), |seen| seen.net))
}

/// What a node says while its net's document is missing: what the net's owner
/// does (a member that connects brings the document), and what the
/// node's own owner does to have no net on purpose.
pub(super) fn net_gone(me: &PublicKey, last: Option<&Last>) -> String {
    let Some(Last { file, seen }) = last else {
        return format!(
            "the net was this node's door, and no net that it holds names it now: the net's owner adds this node again \
             with podssh net add NAME {me}, then connects, which brings the newer document; a key of --allow still \
             comes in"
        );
    };
    let net = match seen {
        Some(seen) => format!("the net {} (serial {})", seen.net, seen.serial),
        None => "a net".to_string(),
    };
    let brings = match seen {
        Some(_) => "a member that connects with the net's document brings it, or podssh net take does",
        None => "podssh net take brings the net's document",
    };
    format!(
        "{net} was this node's door, and no document here names the node now, so the pair's token lets nobody in: \
         {brings}; where the net has this node no more, its owner adds it again with podssh net add NAME {me}; a key \
         of --allow still comes in; to have no net on purpose, give the node PODSSH_NET=no, or stop it, remove {} and \
         the net's document, and start it again",
        file.display()
    )
}
