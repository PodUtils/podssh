//! The keys that the net's owner removed (T-1372), the field `removed` of
//! the document: each key by its fingerprint, with the serial of the
//! document that removed it. A node refuses such a key also where a grant
//! or a bearer of somebody else names it, as a guest who never was a member
//! still comes in by one. A key that is a member again is no removed one,
//! whatever the field says.
//!
//! The field stands beside the members and `requires` does not name it: a
//! podssh of before reads the document as it did, and keeps the field when
//! it signs a change. An entry has no end, as a grant's window has no
//! longest length at a node; so the list is bounded by [`MOST`] alone.

use podssh_relay::identity::{KeyName, PublicKey};
use serde_json::{json, Map, Value};

use super::doc::Doc;

/// The field of the document.
pub const FIELD: &str = "removed";
/// The most keys that a change leaves in the list: about a quarter of a
/// document's bytes. Past it the oldest go, and the command names them.
pub const MOST: usize = 256;

/// A removed key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removed {
    pub key: KeyName,
    /// The serial of the document that removed it. No time: an owner's
    /// clock can go back, and a serial cannot.
    pub serial: u64,
}

/// The field of the document `whole`; none for a document of before. What
/// does not read refuses the document, as a member's key does: a word
/// skipped would let its key in with no line.
pub(super) fn read(whole: &Map<String, Value>) -> Result<Vec<Removed>, String> {
    let Some(field) = whole.get(FIELD) else { return Ok(Vec::new()) };
    let keys = field.as_object().ok_or(format!("\"{FIELD}\" is not an object"))?;
    let one = |(word, serial): (&String, &Value)| {
        let key = KeyName::parse(word).ok_or(format!("\"{FIELD}\": {word:?} is not a key nor a fingerprint"))?;
        let serial = serial.as_u64().ok_or(format!("\"{FIELD}\": the serial of {word:?} is not a number"))?;
        Ok(Removed { key, serial })
    };
    keys.iter().map(one).collect()
}

/// The list as the field's value.
pub(super) fn value(list: &[Removed]) -> Value {
    Value::Object(list.iter().map(|gone| (gone.key.fingerprint(), json!(gone.serial))).collect())
}

/// `list` with `key` removed in `serial`, in the place of an entry of it.
pub(super) fn put(list: &mut Vec<Removed>, key: &KeyName, serial: u64) {
    list.retain(|gone| !one_key(&gone.key, key));
    list.push(Removed { key: key.clone(), serial });
}

/// The list of `next`, made from `before`: each key that was a member's and
/// is none now is in it, by `net rm` or by a new key of its member, and
/// each member's is not. Only a change that adds a key drops the oldest past
/// [`MOST`], and never one that it adds.
pub(super) fn after(before: &Doc, next: &Doc) -> Vec<Removed> {
    let (mut list, serial) = (next.removed.clone(), next.serial);
    let member = |key: &KeyName| next.members.iter().any(|now| one_key(&now.key, key));
    for was in before.members.iter().filter(|was| !member(&was.key)) {
        put(&mut list, &was.key, serial);
    }
    list.retain(|gone| !member(&gone.key));
    if list.iter().any(|gone| gone.serial == serial) {
        list.sort_by_key(|gone| std::cmp::Reverse(gone.serial));
        let new = list.iter().filter(|gone| gone.serial == serial).count();
        list.truncate(MOST.max(new));
    }
    list
}

/// The keys that `next` dropped from the list of `before` for want of room,
/// for the command's warning.
pub(super) fn dropped(before: &Doc, next: &Doc) -> Vec<Removed> {
    let kept = |key: &KeyName| {
        next.removed.iter().any(|gone| one_key(&gone.key, key)) || next.members.iter().any(|m| one_key(&m.key, key))
    };
    before.removed.iter().filter(|gone| !kept(&gone.key)).cloned().collect()
}

/// Whether two names are one key's. The display form holds a part of the
/// digest, so only the key itself is compared with it.
pub(super) fn one_key(a: &KeyName, b: &KeyName) -> bool {
    match (a, b) {
        (KeyName::Key(key), other) | (other, KeyName::Key(key)) => other.matches(key),
        _ => a.fingerprint() == b.fingerprint(),
    }
}

impl Doc {
    /// The serial that removed `key`, when the net's owner did and the key
    /// is no member's now.
    pub fn removed_key(&self, key: &PublicKey) -> Option<u64> {
        if self.member_of_key(key).is_some() {
            return None;
        }
        self.removed.iter().filter(|gone| gone.key.matches(key)).map(|gone| gone.serial).max()
    }
}

#[cfg(test)]
#[path = "removed_tests.rs"]
mod tests;
