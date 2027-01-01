//! The net's document of this process, as the end-to-end channel gives it to
//! the other end and takes a newer one from it (T-429). A node without a
//! whole document of the last serial that it saw asks a
//! member for the one of its net (`super::latch`).

use std::sync::Arc;

use podssh_relay::e2e::net::{self as channel_net, Docs, Held};
use podssh_relay::identity::PublicKey;

use super::latch::{self, Known, Seen};
use super::sign::{self, Signed};
use super::store::{self, NotTaken, Taken};

/// The net's documents of this process, for the end-to-end channel: the
/// first call wins. A node says what it takes; a client takes in silence,
/// as `podssh net ls` shows the serial.
pub fn install(say_lines: bool) {
    if store::on() {
        channel_net::install(Arc::new(Net { say_lines }));
    }
}

/// The net of this process's node, where its last document is not here,
/// whole; and that one.
fn missed() -> Option<(Seen, Known)> {
    let (seen, file) = store::lacks_latest().then(latch::net).flatten()?;
    let known = Known { serial: seen.serial, sum: seen.sum.clone(), file };
    Some((seen, known))
}

/// Take `signed`, which a member brought, in the place of the document of the
/// net `seen`: of its owner, of its name, with this node in it, and with
/// nothing less than the last one `known`. Each is asked before the write.
pub(super) fn bring_back(signed: &Signed, seen: &Seen, known: Known) -> Result<Taken, NotTaken> {
    let place = store::place().map_err(NotTaken::Bad)?;
    let owner = sign::owner_fingerprint(&signed.doc.owner);
    if owner != seen.owner {
        return Err(NotTaken::OtherOwner(owner));
    }
    latch::is_ours(signed, seen).map_err(NotTaken::Bad)?;
    store::take_known(&place, signed, &seen.owner, Some(known), super::now())
}

/// The document of this host, as the channel carries it.
struct Net {
    say_lines: bool,
}

impl Net {
    fn say(&self, line: String) {
        if self.say_lines {
            podssh_ssh::err_line!("podssh: the net: {line}");
        }
    }
}

impl Docs for Net {
    fn held(&self) -> Option<(Held, Vec<u8>)> {
        if let Some((seen, _)) = missed() {
            // Of the last serial too: the other end gives one that is higher
            // than what this end says it has. No bytes, as `shares_with` gives
            // them to nobody.
            let held = Held { owner: sign::owner_id_of(&seen.owner), serial: seen.serial.saturating_sub(1) };
            return Some((held, Vec::new()));
        }
        let held = store::held_or_none()?;
        let signed = &held.signed;
        Some((Held { owner: signed.owner_id(), serial: signed.doc.serial }, signed.to_bytes()))
    }

    fn shares_with(&self, peer: &PublicKey) -> bool {
        missed().is_none() && store::held_or_none().is_some_and(|held| held.signed.doc.member_of_key(peer).is_some())
    }

    fn take(&self, from: &PublicKey, bytes: &[u8]) -> Result<(), String> {
        // A document of the channel never starts a net here: the first one
        // is the user's to take. One of the net that was here comes back.
        let missed = missed();
        let held = store::held_or_none();
        if missed.is_none() && held.is_none() {
            return Err("no net is held here".into());
        }
        let signed = match sign::verify_signed(bytes) {
            Ok(signed) => signed,
            Err(why) => {
                self.say(format!("refused a document from {from}: {why}"));
                return Err(why);
            }
        };
        let taken = match missed {
            // An owner may have two nets, whose serials say nothing of each other.
            None => match held.filter(|held| held.signed.doc.name != signed.doc.name) {
                Some(held) => Err(NotTaken::Bad(format!(
                    "it is the net {}, and this end holds the net {}; podssh net take changes to another one",
                    signed.doc.name, held.signed.doc.name
                ))),
                None => store::take(&signed, None, super::now()),
            },
            Some((seen, known)) => {
                bring_back(&signed, &seen, known).inspect(|_| super::remote::brought(signed.doc.serial))
            }
        };
        match taken {
            Ok(Taken::Kept { path, before, note }) => {
                let before = before.map(|serial| format!(", in place of serial {serial}")).unwrap_or_default();
                let doc = &signed.doc;
                self.say(format!("{}'s serial {} from {from}{before}, in {}", doc.name, doc.serial, path.display()));
                if let Some(note) = note {
                    self.say(format!("warning: {note}"));
                }
                Ok(())
            }
            Ok(Taken::Same) => Ok(()),
            Err(why) => {
                self.say(format!("refused a document from {from}: {why}"));
                Err(why.to_string())
            }
        }
    }
}
