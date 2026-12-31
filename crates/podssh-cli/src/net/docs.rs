//! The net's document of this process, as the end-to-end channel gives it to
//! the other end and takes a newer one from it (T-429).

use std::sync::Arc;

use podssh_relay::e2e::net::{self as channel_net, Docs, Held};
use podssh_relay::identity::PublicKey;

use super::store::{self, Taken};

/// The net's documents of this process, for the end-to-end channel: the
/// first call wins. A node says what it takes; a client takes in silence,
/// as `podssh net ls` shows the serial.
pub fn install(say_lines: bool) {
    if store::on() {
        channel_net::install(Arc::new(Net { say_lines }));
    }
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
        let held = store::held_or_none()?;
        let signed = &held.signed;
        Some((Held { owner: signed.owner_id(), serial: signed.doc.serial }, signed.to_bytes()))
    }

    fn shares_with(&self, peer: &PublicKey) -> bool {
        store::held_or_none().is_some_and(|held| held.signed.doc.member_of_key(peer).is_some())
    }

    fn take(&self, from: &PublicKey, bytes: &[u8]) -> Result<(), String> {
        // A document of the channel never starts a net here: the first one
        // is the user's to take.
        if store::held_or_none().is_none() {
            return Err("no net is held here".into());
        }
        let signed = match super::sign::verify_signed(bytes) {
            Ok(signed) => signed,
            Err(why) => {
                self.say(format!("refused a document from {from}: {why}"));
                return Err(why);
            }
        };
        match store::take(&signed, None, super::now()) {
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
