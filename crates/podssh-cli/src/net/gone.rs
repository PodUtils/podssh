//! The names that the net's document held and holds no more (T-1163). Each
//! document taken here (`super::store`) is compared with the one it replaces:
//! a name that fell out is kept with the time of the document that dropped
//! it, a name that came back is forgotten. `podssh ssh NAME` then refuses a
//! removed member in one line, in place of reading NAME as an ssh_config
//! alias or a DNS name, where a removed member could fall through to another
//! host of the same name. The file holds names and times only, for the owner
//! it was made under: a document of another owner starts it again. A fault
//! of the file, or a write that fails, is no fault of the net: the name is
//! then read as before.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use podssh_relay::cache::{self, Others};
use serde_json::{json, Value};

use super::doc::Doc;
use super::sign;
use super::store::{self, Place};

/// The file's name in the cache's directories.
pub const FILE: &str = "net-gone.json";
/// The most names kept: the oldest go first, as a net holds this many members.
const MOST: usize = super::doc::MAX_MEMBERS;

/// A name that was removed, and where from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone {
    /// The name of the net whose document held it.
    pub net: String,
    /// When the document that dropped it was signed, in seconds since 1970.
    pub at: i64,
}

/// `before` and `after` made one change: the names of `before` that `after`
/// lacks are kept with the time of `after`, those that `after` has are not.
pub(super) fn updated(mut gone: BTreeMap<String, i64>, before: &Doc, after: &Doc) -> BTreeMap<String, i64> {
    for member in &before.members {
        if after.member(&member.name).is_none() {
            gone.insert(member.name.clone(), after.issued);
        }
    }
    for member in &after.members {
        gone.remove(&member.name);
    }
    while gone.len() > MOST {
        let oldest = gone.iter().min_by_key(|(_, at)| **at).map(|(name, _)| name.clone());
        match oldest {
            Some(name) => gone.remove(&name),
            None => break,
        };
    }
    gone
}

/// The file's bytes: the owner it is for, and each name with its time.
fn encode(owner: &str, gone: &BTreeMap<String, i64>) -> Vec<u8> {
    let mut text = json!({ "owner": owner, "gone": gone }).to_string();
    text.push('\n');
    text.into_bytes()
}

/// The names of `text` for `owner`; none for another owner's or a fault.
fn decode(text: &str, owner: &str) -> BTreeMap<String, i64> {
    let Ok(Value::Object(whole)) = serde_json::from_str::<Value>(text) else { return BTreeMap::new() };
    if whole.get("owner").and_then(Value::as_str) != Some(owner) {
        return BTreeMap::new();
    }
    let Some(Value::Object(names)) = whole.get("gone") else { return BTreeMap::new() };
    names.iter().filter_map(|(name, at)| Some((name.clone(), at.as_i64()?))).take(MOST).collect()
}

/// The file beside a document that `PODSSH_NET` names.
fn beside(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".gone");
    path.with_file_name(name)
}

/// The text of the file, where the document's place keeps it.
fn text(place: &Place) -> Option<String> {
    match place {
        Place::Off => None,
        Place::File(path) => cache::read_own(&beside(path), Others::Read).ok().flatten(),
        Place::Cache => cache::candidate_dirs()
            .into_iter()
            .find_map(|dir| cache::read_own(&dir.join(FILE), Others::Read).ok().flatten()),
    }
}

fn write(place: &Place, body: &[u8]) -> Result<(), String> {
    match place {
        Place::Off => Err("the net is off".into()),
        Place::Cache => cache::store_file(FILE, body).map(|_| ()),
        Place::File(path) => store::replace(&beside(path), body).map(|_| ()),
    }
}

/// Keep what `after` took out of `before`, beside the document. A best
/// effort: nothing here may fail the taking of a document.
pub(super) fn note(place: &Place, before: &Doc, after: &Doc) {
    let owner = sign::owner_fingerprint(&after.owner);
    let held = text(place).map(|t| decode(&t, &owner)).unwrap_or_default();
    let next = updated(held.clone(), before, after);
    if next != held {
        let _ = write(place, &encode(&owner, &next));
    }
}

/// `name`, when `doc` does not name it and an earlier document did.
fn removed_in(doc: &Doc, gone: &BTreeMap<String, i64>, name: &str) -> Option<Gone> {
    if doc.member(name).is_some() {
        return None;
    }
    Some(Gone { net: doc.name.clone(), at: *gone.get(name)? })
}

/// `name`, when the document held here does not name it and an earlier one
/// did; none when the net is off, none is held, or the name was never there.
pub fn removed(name: &str) -> Option<Gone> {
    let place = store::place().ok()?;
    let held = store::held_at(&place).ok()??;
    let owner = sign::owner_fingerprint(&held.signed.doc.owner);
    removed_in(&held.signed.doc, &decode(&text(&place)?, &owner), name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = include_str!("testdata/owner.pub");

    /// A document of serial `serial`, signed at `issued`, with these members.
    fn doc(serial: u64, issued: i64, names: &[&str]) -> Doc {
        let mut doc = Doc::new("home", OWNER.trim(), issued, 4_102_444_800).unwrap();
        for _ in 1..serial {
            doc = doc.next(issued, 4_102_444_800, |_| {}).unwrap();
        }
        let members: Vec<Value> = names
            .iter()
            .enumerate()
            .map(|(i, name)| json!({"name": name, "key": format!("{:02x}", i + 1).repeat(32), "roles": ["node"]}))
            .collect();
        doc.next(issued, 4_102_444_800, |list| list.extend(members)).unwrap()
    }

    /// One rule for each change of the document: a name that fell out is kept
    /// with the time of the document that dropped it, and a name that came
    /// back, or that never was, is not kept.
    #[test]
    fn a_name_that_fell_out_is_kept_and_a_name_that_came_back_is_not() {
        let one = doc(1, 100, &["a", "b"]);
        let two = doc(2, 200, &["a"]);
        let three = doc(3, 300, &["a", "b", "c"]);
        let four = doc(4, 400, &["a", "b", "c"]);
        let none = BTreeMap::new();
        type Case<'a> = (&'a Doc, &'a Doc, BTreeMap<String, i64>, Vec<(&'a str, i64)>);
        let table: Vec<Case> = vec![
            (&one, &two, none.clone(), vec![("b", 200)]),
            (&two, &three, BTreeMap::from([("b".to_string(), 200)]), vec![]),
            (&three, &four, none.clone(), vec![]),
            (&one, &one, none.clone(), vec![]),
        ];
        for (before, after, held, want) in table {
            let want: BTreeMap<String, i64> = want.into_iter().map(|(n, at)| (n.to_string(), at)).collect();
            assert_eq!(updated(held, before, after), want);
        }
    }

    /// The rule of the refusal, from the history of the documents held: a name
    /// that an earlier document held and the present one lacks is removed; a
    /// name that never was, or is back, is not.
    #[test]
    fn a_name_held_before_and_gone_now_is_removed_and_a_name_never_held_is_not() {
        let docs = [doc(1, 100, &["a", "b"]), doc(2, 200, &["a"]), doc(3, 300, &["a", "c"])];
        // The documents taken in order: `a`, `b`, `c` are the names in play.
        let history = |taken: usize| {
            let mut gone = BTreeMap::new();
            for pair in docs[..taken].windows(2) {
                gone = updated(gone, &pair[0], &pair[1]);
            }
            (gone, &docs[taken - 1])
        };
        let table = [
            // (documents taken, name, the time it was removed at)
            (1, "b", None),
            (2, "b", Some(200)),
            (2, "a", None),
            (2, "never", None),
            (3, "b", Some(200)),
            (3, "c", None),
            (3, "never", None),
        ];
        for (taken, name, at) in table {
            let (gone, now) = history(taken);
            let found = removed_in(now, &gone, name);
            assert_eq!(found.map(|g| (g.net, g.at)), at.map(|at| ("home".to_string(), at)), "{taken} {name}");
        }
    }

    #[test]
    fn the_file_is_for_one_owner_and_a_fault_of_it_names_nothing() {
        let gone = BTreeMap::from([("w".to_string(), 7)]);
        let text = String::from_utf8(encode("SHA256:one", &gone)).unwrap();
        assert_eq!(decode(&text, "SHA256:one"), gone);
        for (text, owner) in [
            (text.as_str(), "SHA256:other"),
            ("", "SHA256:one"),
            ("not json", "SHA256:one"),
            ("[1]", "SHA256:one"),
            (r#"{"owner":"SHA256:one","gone":["w"]}"#, "SHA256:one"),
        ] {
            assert!(decode(text, owner).is_empty(), "{text}");
        }
        let mixed = r#"{"owner":"o","gone":{"w":1,"x":"late"}}"#;
        assert_eq!(decode(mixed, "o"), BTreeMap::from([("w".to_string(), 1)]), "a bad time drops its name alone");
    }

    #[test]
    fn the_oldest_names_go_past_the_most() {
        let before = doc(1, 100, &["a"]);
        let after = doc(2, 900, &[]);
        let mut held: BTreeMap<String, i64> = (0..MOST).map(|i| (format!("n{i}"), 200 + i as i64)).collect();
        held.insert("old".into(), 1);
        let kept = updated(held, &before, &after);
        assert_eq!(kept.len(), MOST);
        assert!(kept.contains_key("a") && !kept.contains_key("old"), "the oldest went, the newest stayed");
    }

    #[test]
    fn the_file_of_a_named_document_is_beside_it() {
        assert_eq!(beside(Path::new("/x/net.doc")), PathBuf::from("/x/net.doc.gone"));
    }
}
