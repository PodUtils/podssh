//! The question of a node's open session once a list of its door changed
//! (T-1319): whether the last good lists still let its key in. A removal ends
//! the session, and so does a rule of the policy that no more lets the key
//! reach what the session asked. What only shuts the door for new sessions
//! does not: a document that ended, a copy of `--net-url` that is too old,
//! and a file that cannot be read.

use std::path::PathBuf;

use podssh_relay::e2e::Ask;
use podssh_relay::identity::PublicKey;

use super::admit::{self, Asks, Verdict};
use super::netted::{names, net_gone, Netted};
use crate::net::door;

/// The rule for the open sessions of one node.
pub(crate) struct Stays {
    me: PublicKey,
    allow: Option<PathBuf>,
    netted: Netted,
    /// The road has the net alone as its door, never a token.
    net_alone: bool,
}

impl Stays {
    /// For the node `me` whose `--allow` is `allow`.
    pub(crate) fn new(me: PublicKey, allow: Option<PathBuf>) -> Stays {
        Stays { me, allow, netted: Netted::of(&me), net_alone: false }
    }

    /// For the node `me` whose door is the net alone.
    pub(crate) fn by_net(me: PublicKey) -> Stays {
        Stays { net_alone: true, ..Stays::new(me, None) }
    }

    /// Whether what `peer` opened by its key, or by its word for another
    /// key, stays; `by_token`: the pair's token let it in, before a net was
    /// this node's door. Such a session ends only when the owner removed its
    /// key: nobody took away what let it in.
    pub(crate) fn asks(&self, peer: &PublicKey, ask: &Ask, by_token: bool) -> Result<(), String> {
        let held = door::net_was();
        let doc = held.as_ref().map(|held| &held.signed.doc);
        if doc.is_some_and(|doc| names(doc, &self.me)) {
            self.netted.saw(&self.me);
        }
        let was = self.net_alone || self.netted.was_here(&self.me);
        let said = match doc {
            // No list read in this run, as in a binary that took the sessions
            // while the file was away: it says nothing against one.
            None if was => return Ok(()),
            None => Verdict::Outside,
            Some(doc) => match admit::by_doc(doc, &self.me, peer, Asks::of(ask), i64::MIN) {
                Verdict::Outside if was => Verdict::Refused(net_gone(&self.me, None)),
                said => said,
            },
        };
        let listed = self.allow.as_deref().map(|path| door::allows(path, peer, ask));
        let removed = doc.is_some_and(|doc| doc.removed_key(peer).is_some());
        match (said, listed) {
            (Verdict::Member(_), _) | (_, Some(Some(Ok(())))) => Ok(()),
            (Verdict::Outside, None) => {
                door::by_token();
                Ok(())
            }
            (Verdict::Outside, Some(Some(why))) => why,
            (Verdict::Refused(why), Some(Some(Err(also)))) => Err(format!("{why}, and {also}")),
            // An allowlist that was not read in this run, as above.
            (_, Some(None)) if !removed => Ok(()),
            (Verdict::Refused(_), None) if by_token && !removed => Ok(()),
            (Verdict::Refused(why), _) => Err(why),
            (Verdict::Outside, Some(None)) => Ok(()),
        }
    }

    /// Whether a last good list names `peer` for anything of this node: the
    /// door of a road before the channel, which knows no route.
    #[cfg_attr(not(feature = "iroh"), allow(dead_code))]
    pub(crate) fn names(&self, peer: &PublicKey) -> bool {
        let member = door::net_was().is_some_and(|held| {
            let said = admit::by_doc(&held.signed.doc, &self.me, peer, Asks::Any, i64::MIN);
            matches!(said, Verdict::Member(_))
        });
        member || self.allow.as_deref().is_some_and(|path| door::lists_key(path, peer))
    }

    /// Why the holder `peer` of a credential goes though its issuer stays:
    /// the net's owner removed its key, and no line of `--allow` names it.
    pub(crate) fn holder(&self, peer: &PublicKey, ask: &Ask) -> Result<(), String> {
        let Some(held) = door::net_was() else { return Ok(()) };
        let doc = &held.signed.doc;
        if names(doc, &self.me) {
            self.netted.saw(&self.me);
        }
        let removed = doc.removed_key(peer).is_some() && self.netted.was_here(&self.me);
        let listed = self.allow.as_deref().and_then(|path| door::allows(path, peer, ask));
        match removed && !matches!(listed, Some(Ok(()))) {
            true => Err(admit::not_member(doc, peer)),
            false => Ok(()),
        }
    }
}
