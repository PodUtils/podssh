//! The list of removed keys in the document (T-1372): what each change of
//! the members does to it, its bound, and what an earlier podssh leaves.

use podssh_relay::identity::{DisplayFingerprint, Identity};
use serde_json::json;

use super::*;

const OWNER: &str = include_str!("testdata/owner.pub");
const LATER: i64 = 4_102_444_800;

fn public(seed: u8) -> PublicKey {
    Identity::from_seed(&[seed; 32]).public()
}

fn doc() -> Doc {
    Doc::new("home", OWNER.trim(), 1_793_577_600, LATER).unwrap()
}

/// `doc` with these members, each named by its seed, as `net add` and `net
/// rm` make the next document.
fn with(doc: &Doc, members: &[(u8, String)]) -> Doc {
    let list: Vec<Value> = members.iter().map(|(seed, key)| json!({"name": format!("m{seed}"), "key": key})).collect();
    doc.next(1_793_577_600, LATER, |all| *all = list).unwrap()
}

fn keys(seeds: &[u8]) -> Vec<(u8, String)> {
    seeds.iter().map(|seed| (*seed, public(*seed).hex())).collect()
}

/// The serial that removed each of the first five keys, as a reader of the
/// document's bytes has it.
fn gone(doc: &Doc) -> [Option<u64>; 5] {
    let read = Doc::parse(&doc.to_bytes()).unwrap();
    assert_eq!(read.removed, doc.removed, "the bytes hold the list");
    [1, 2, 3, 4, 5].map(|seed| read.removed_key(&public(seed)))
}

#[test]
fn each_key_that_leaves_the_members_is_kept_and_each_that_comes_back_is_not() {
    let all = with(&doc(), &keys(&[1, 2, 3]));
    assert_eq!(gone(&all), [None; 5]);
    assert!(all.field(FIELD).is_none(), "no removal, no field");
    let without = with(&all, &keys(&[1, 3]));
    assert_eq!(gone(&without), [None, Some(3), None, None, None]);
    // A new key of m3 removes its old one.
    let changed = with(&without, &[(1, public(1).hex()), (3, public(4).hex())]);
    assert_eq!(gone(&changed), [None, Some(3), Some(4), None, None]);
    // A change of nobody, by `renew` or a policy, keeps the list.
    let renewed = changed.next(1_793_577_600, LATER, |_| {}).unwrap();
    assert_eq!(gone(&renewed), gone(&changed));
    // The same key in another of its forms is the same member.
    let forms = [(1, public(1).fingerprint()), (3, DisplayFingerprint::of(&public(4)).to_string())];
    let formed = with(&renewed, &forms);
    assert_eq!(gone(&formed), gone(&changed));
    let back = with(&formed, &keys(&[1, 2, 3, 4]));
    assert_eq!(gone(&back), [None; 5]);
    assert!(back.field(FIELD).is_none(), "each is a member again");
    // A member named by the display form alone, removed.
    let shown = with(&with(&doc(), &[(5, DisplayFingerprint::of(&public(5)).to_string())]), &[]);
    assert_eq!(gone(&shown), [None, None, None, None, Some(3)]);
}

/// A podssh of before keeps the field as it is, and neither adds to it nor
/// takes from it: a member that it took back is in both, and is a member;
/// the next change here takes the entry away.
#[test]
fn a_member_that_the_list_names_too_is_a_member() {
    let mut value: Value = serde_json::from_slice(&with(&doc(), &keys(&[2])).to_bytes()).unwrap();
    value[FIELD] = json!({ public(2).fingerprint(): 3 });
    let both = Doc::parse(value.to_string().as_bytes()).unwrap();
    assert_eq!((both.removed.len(), gone(&both)[1]), (1, None));
    let next = both.next(1_793_577_600, LATER, |_| {}).unwrap();
    assert!(next.removed.is_empty() && next.field(FIELD).is_none(), "{:?}", next.removed);
    let again = with(&next, &[]);
    assert_eq!(gone(&again)[1], Some(4), "removed again");
}

/// At the bound the oldest goes and is named, never the newest; a change
/// that removes nobody drops none, also of a list that is longer.
#[test]
fn a_full_list_drops_its_oldest_and_names_it() {
    let key = |n: usize| {
        let mut seed = [0u8; 32];
        seed[..8].copy_from_slice(&(n as u64).to_le_bytes());
        KeyName::Key(Identity::from_seed(&seed).public())
    };
    let remove = |before: &Doc, n: usize| {
        let mut list = before.removed.clone();
        put(&mut list, &key(n), before.serial + 1);
        before.next_whole(1_793_577_600, LATER, |all| drop(all.insert(FIELD.into(), value(&list)))).unwrap()
    };
    let mut now = doc();
    for n in 0..MOST {
        let next = remove(&now, n);
        assert!(dropped(&now, &next).is_empty(), "{n}");
        now = next;
    }
    assert_eq!(now.removed.len(), MOST);
    assert!(now.to_bytes().len() < super::super::doc::MAX_DOC / 3, "{} bytes", now.to_bytes().len());
    let next = remove(&now, MOST);
    let lost: Vec<String> = dropped(&now, &next).iter().map(|gone| gone.key.to_string()).collect();
    assert_eq!((next.removed.len(), lost), (MOST, vec![key(0).to_string()]));
    assert!(next.removed.iter().any(|gone| one_key(&gone.key, &key(MOST))), "the newest stays");
    let long: Vec<Removed> = (0..MOST + 9).map(|n| Removed { key: key(n), serial: 1 }).collect();
    let long = next.next_whole(1_793_577_600, LATER, |all| drop(all.insert(FIELD.into(), value(&long)))).unwrap();
    assert_eq!(long.next(1_793_577_600, LATER, |_| {}).unwrap().removed.len(), MOST + 9);
}

/// A word of the list that does not read refuses the document, as a
/// member's key does; and `requires` never names the list.
#[test]
fn a_list_that_does_not_read_is_refused_and_no_reader_must_know_it() {
    let base: Value = serde_json::from_slice(&with(&with(&doc(), &keys(&[1])), &[]).to_bytes()).unwrap();
    assert_eq!((&base["requires"], base[FIELD].as_object().map(Map::len)), (&json!([]), Some(1)));
    for (field, says) in [
        (json!(["SHA256:x"]), "is not an object"),
        (json!({"b": 3}), "is not a key nor a fingerprint"),
        (json!({ public(1).hex(): "3" }), "is not a number"),
    ] {
        let mut value = base.clone();
        value[FIELD] = field;
        let why = Doc::parse(value.to_string().as_bytes()).unwrap_err();
        assert!(why.contains(says) && why.contains(FIELD), "{why}");
    }
}
