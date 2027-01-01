//! What a node keeps of the net that is its door.

use podssh_relay::e2e::Ask;

use super::super::admit::tests::{document_of, key_of, NetFile, LATER};
use super::super::admit::{admit, door_net, exit_ready, line, member_door};
use super::super::docs::bring_back;
use super::super::netted::Netted;
use super::super::sign::verify_signed;
use super::super::store::{take_known, NotTaken, Taken, TEST_PLACE};
use super::*;

/// The net of each test, whose keys are of one block of eight seeds: the tests
/// run side by side in one process, which looks at each node's net.
fn net_of(seeds: &[u8]) -> String {
    format!("net-{:02x}", seeds[0] & 0xf8)
}

fn document(serial: u64, seeds: &[u8], expires: i64) -> Vec<u8> {
    document_of(&net_of(seeds), serial, seeds, None, expires)
}

fn document_without(serial: u64, seeds: &[u8], gone: Option<u8>, expires: i64) -> Vec<u8> {
    document_of(&net_of(seeds), serial, seeds, gone, expires)
}

/// The node of `seed`, whose key lies in the directory of `net`.
struct Node<'a> {
    me: PublicKey,
    net: &'a NetFile,
}

impl<'a> Node<'a> {
    fn start(seed: u8, net: &'a NetFile) -> Node<'a> {
        let node = Node { me: key_of(seed), net };
        know(&node.me, &node.key());
        node
    }

    fn key(&self) -> PathBuf {
        self.net.0.with_file_name(format!("node-{}.key", &self.me.hex()[..4]))
    }

    /// Its process ends, and another one starts.
    fn again(&self) {
        tests_end(&self.me);
        know(&self.me, &self.key());
    }

    /// The last document that it keeps, and the file.
    fn last(&self) -> Known {
        Known::of(of(&self.me).unwrap().expect("a file")).expect("a net")
    }

    /// What its door says to `seed` with no list of its own.
    fn asks(&self, seed: u8) -> Result<(), String> {
        admit(None, self.me)(&key_of(seed), &Ask::Target)
    }
}

/// The thread that looks at the lists of this process notes no node that ended.
impl Drop for Node<'_> {
    fn drop(&mut self) {
        tests_end(&self.me);
    }
}

/// This thread's net is of `place`, until its [`NetFile`] goes.
fn placed(place: Place) {
    TEST_PLACE.with(|at| *at.borrow_mut() = Some(place));
}

/// The net stays the door of a node while its document is missing, or names
/// the node no more: the first line says so and what to
/// do, and a road that any key reaches keeps the node online.
#[test]
fn a_net_stays_the_door_until_its_document_is_here() {
    let net = NetFile::new("latch-start");
    let node = Node::start(0x10, &net);
    let named = Place::File(net.0.clone());
    net.put(Some(&document(4, &[0x10, 0x11], LATER)));
    assert_eq!(node.asks(0x11), Ok(()));
    for gone in [true, false] {
        // The cache of this user has no net; the other document lacks the node.
        match gone {
            true => placed(Place::Cache),
            false => net.put(Some(&document(5, &[0x11], LATER))),
        }
        node.again();
        let why = node.asks(0x11).expect_err("the pair's token is no door");
        let file = beside(&node.key()).display().to_string();
        for part in ["the net net-10 (serial 4) was this node's door", "PODSSH_NET=no", "--allow still", &file] {
            assert!(why.contains(part), "{part}: {why}");
        }
        assert!(!why.contains('\n'), "{why}");
        assert_eq!(line(&node.me), Some(why));
        assert_eq!(door_net(&node.me).as_deref(), Some("net-10"));
        // A credential is read beside a document that is here.
        assert_eq!(Netted::of(&node.me).kept_out(&node.me, &key_of(0x1f)).is_some(), gone);
        placed(named.clone());
    }
    // The keys of --allow come in all the while.
    let allow = net.0.with_file_name("allow");
    std::fs::write(&allow, format!("{}\n", key_of(0x12))).unwrap();
    let door = admit(Some(allow), node.me);
    assert_eq!((door(&key_of(0x12), &Ask::Target), door(&key_of(0x11), &Ask::Target).is_ok()), (Ok(()), false));
    // The net names it again.
    net.put(Some(&document(6, &[0x10, 0x11], LATER)));
    assert_eq!(node.asks(0x11), Ok(()));
}

/// The owner of the node who wants no net says so: by the variable, or by
/// taking the file away.
#[test]
fn the_node_s_owner_says_that_no_net_is_its_door() {
    let net = NetFile::new("latch-open");
    let node = Node::start(0x18, &net);
    net.put(Some(&document(2, &[0x18], LATER)));
    assert!(node.asks(0x19).is_err());
    placed(Place::Off);
    node.again();
    assert_eq!((node.asks(0x19), line(&node.me)), (Ok(()), None));
    placed(Place::Cache);
    node.again();
    assert!(node.asks(0x19).is_err(), "the variable takes no file away");
    tests_end(&node.me);
    net.put(None);
    std::fs::remove_file(beside(&node.key())).unwrap();
    node.again();
    assert_eq!((node.asks(0x19), line(&node.me)), (Ok(()), None));
}

/// A node that no net named has the door that it had, and no file: so has
/// one with a new key under the name of one that a net named, and one with a
/// key for this run only.
#[test]
fn a_node_of_no_net_stays_one() {
    let net = NetFile::new("latch-none");
    let node = Node::start(0x20, &net);
    net.put(Some(&document(2, &[0x21], LATER)));
    for _ in 0..2 {
        assert_eq!((node.asks(0x2f), line(&node.me)), (Ok(()), None));
        node.again();
    }
    assert!(!beside(&node.key()).exists());
    let other = Node::start(0x21, &net);
    assert!(other.asks(0x2f).is_err());
    std::fs::rename(beside(&other.key()), beside(&node.key())).unwrap();
    node.again();
    assert_eq!((of(&node.me), node.asks(0x2f)), (Ok(None), Ok(())), "the file of another key");
    let once = key_of(0x22);
    net.put(Some(&document(3, &[0x22], LATER)));
    assert!(admit(None, once)(&key_of(0x2f), &Ask::Target).is_err());
    assert_eq!(of(&once), Ok(None));
}

/// A file that does not say what it should still keeps the door shut, and so
/// does the word of a hand-over alone.
#[test]
fn a_spoilt_file_and_the_word_of_a_hand_over_keep_the_door_shut() {
    let net = NetFile::new("latch-spoilt");
    let node = Node::start(0x28, &net);
    placed(Place::Cache);
    for body in [&b""[..], b"{", b"[1]", b"\xff\xfe", b"{\"net\":\"home\"}"] {
        store::replace(&beside(&node.key()), body).unwrap();
        node.again();
        let why = node.asks(0x29).expect_err("shut");
        assert!(why.contains("a net was this node's door") && why.contains("podssh net take"), "{body:?}: {why}");
    }
    tests_end(&node.me);
    std::fs::remove_file(beside(&node.key())).unwrap();
    node.again();
    crate::node_upgrade::parts::keep(&super::super::netted::part(&node.me), &[]);
    assert!(node.asks(0x29).is_err());
    node.again();
    assert!(node.asks(0x29).is_err(), "and after the next start");
}

/// A document that a member or a URL brings where none is held is of the
/// same owner, and of the last serial or a later one.
#[test]
fn a_document_comes_back_from_its_owner() {
    let net = NetFile::new("latch-back");
    let node = Node::start(0x30, &net);
    let place = Place::File(net.0.clone());
    let signed = |serial| verify_signed(&document(serial, &[0x30, 0x31], LATER)).unwrap();
    net.put(Some(&document(5, &[0x30, 0x31], LATER)));
    assert_eq!(node.asks(0x31), Ok(()));
    net.put(None);
    node.again();
    let owner = sign::owner_fingerprint(&signed(5).doc.owner);
    let last = || node.last();
    assert_eq!((last().serial, last().file), (5, beside(&node.key())));
    let take = |owner: &str, serial| take_known(&place, &signed(serial), owner, Some(last()), 1_793_577_600);
    let other = take(&owner, 4).expect_err("not the last one");
    assert!(matches!(&other, NotTaken::Before { offered: 4, last: 5, .. }), "{other:?}");
    assert!(other.to_string().contains(&beside(&node.key()).display().to_string()), "{other}");
    assert!(matches!(take("SHA256:other", 9), Err(NotTaken::OtherOwner(_))));
    assert!(!net.0.exists());
    assert!(matches!(take(&owner, 5), Ok(Taken::Kept { before: None, .. })), "the last one itself");
    assert!(matches!(take(&owner, 7), Ok(Taken::Kept { before: Some(5), .. })));
    assert_eq!(last().serial, 7, "each one taken is noted, with no session");
}

/// A damaged document is as one that went: the door is shut, the node online,
/// and the net's own document takes its place, by a member or a URL alone.
#[test]
fn a_damaged_document_is_mended_by_its_owner_s_alone() {
    let net = NetFile::new("latch-damaged");
    let node = Node::start(0x40, &net);
    let place = Place::File(net.0.clone());
    let signed = |serial| verify_signed(&document(serial, &[0x40, 0x41], LATER)).unwrap();
    net.put(Some(&document(5, &[0x40, 0x41], LATER)));
    assert_eq!(node.asks(0x41), Ok(()));
    net.put(Some(b"half of a docu"));
    node.again();
    assert!(node.asks(0x41).unwrap_err().contains("cannot be trusted"));
    assert_eq!(door_net(&node.me).as_deref(), Some("net-40"));
    assert!(line(&node.me).unwrap().contains("a member that connects with the net's own one puts it right"));
    let owner = sign::owner_fingerprint(&signed(5).doc.owner);
    let by_user = store::take(&signed(6), None, 1_793_577_600).unwrap_err().to_string();
    assert!(by_user.contains("move that file away"), "{by_user}");
    let take = |serial| take_known(&place, &signed(serial), &owner, Some(node.last()), 1_793_577_600);
    assert!(matches!(take(4), Err(NotTaken::Before { .. })));
    assert!(matches!(take(5), Ok(Taken::Kept { before: None, .. })));
    assert_eq!(node.asks(0x41), Ok(()));
}

/// Where the key's directory takes no file, the cache keeps it: tried by a
/// directory in the file's place, which no rename replaces.
#[test]
fn a_directory_that_takes_no_file_leaves_it_to_the_cache() {
    let net = NetFile::new("latch-cache");
    let node = Node::start(0x38, &net);
    std::fs::create_dir_all(beside(&node.key()).join("full")).unwrap();
    net.put(Some(&document(2, &[0x38], LATER)));
    assert!(node.asks(0x39).is_err());
    std::fs::remove_dir_all(beside(&node.key())).unwrap();
    placed(Place::Cache);
    node.again();
    let last = of(&node.me).unwrap().expect("kept");
    assert_ne!(last.file, beside(&node.key()));
    assert_eq!(last.seen.map(|seen| seen.serial), Some(2));
    assert!(node.asks(0x39).is_err());
    std::fs::remove_file(last.file).unwrap();
}

/// Where the cache took a later one than the key's directory did, the later
/// one counts, whichever file it is in; a file of another net does not.
#[test]
fn of_two_files_the_later_one_of_the_net_counts() {
    let net = NetFile::new("latch-two");
    let node = Node::start(0x48, &net);
    net.put(Some(&document(4, &[0x48], LATER)));
    assert!(node.asks(0x49).is_err());
    let whole: Value = serde_json::from_slice(&std::fs::read(beside(&node.key())).unwrap()).unwrap();
    for (field, value, want) in [("serial", json!(6), 6), ("serial", json!(3), 4), ("net", json!("other"), 4)] {
        let mut other = whole.clone();
        other[field] = value;
        other["serial"] = if field == "net" { json!(9) } else { other["serial"].clone() };
        cache::store_file(&elsewhere(&node.me), format!("{other}\n").as_bytes()).unwrap();
        node.again();
        assert_eq!(node.last().serial, want, "{field}");
    }
    cache::remove_named_from(&cache::candidate_dirs(), &elsewhere(&node.me));
}

/// The door reads the last document that the node saw, or a later one: at a
/// start, and while the node runs
/// too.
#[test]
fn a_node_reads_the_last_document_that_it_saw_or_a_later_one() {
    let net = NetFile::new("latch-last");
    let node = Node::start(0xd0, &net);
    let all = [0xd0, 0xd1, 0xd2];
    net.put(Some(&document(5, &all, LATER)));
    assert_eq!(node.asks(0xd1), Ok(()));
    net.put(Some(&document_without(5, &all, Some(0xd1), LATER)));
    assert_eq!((node.asks(0xd1).is_err(), node.asks(0xd2)), (true, Ok(())));
    net.put(Some(&document(5, &all, LATER)));
    for _ in 0..2 {
        for seed in [0xd1, 0xd2, 0xdf] {
            let why = node.asks(seed).expect_err("not the last one");
            let file = beside(&node.key()).display().to_string();
            assert!(why.contains("its serial 5 is older than 6") && why.contains(&file), "{why}");
        }
        assert!(Netted::of(&node.me).kept_out(&node.me, &key_of(0xdf)).is_some(), "no grant either");
        assert!(member_door(&node.me).is_err() && exit_ready(&node.me).is_err());
        assert!(matches!(store::latest_at(&Place::File(net.0.clone())), Err(why) if why.contains("older than 6")));
        assert_eq!(door_net(&node.me).as_deref(), Some("net-d0"), "online for the member that brings the last one");
        assert!(line(&node.me).unwrap().contains("a member that connects"));
        node.again();
    }
    let signed = verify_signed(&document_without(5, &all, Some(0xd1), LATER)).unwrap();
    let seen = of(&node.me).unwrap().unwrap().seen.unwrap();
    assert!(matches!(bring_back(&signed, &seen, node.last()), Ok(Taken::Kept { before: Some(5), .. })));
    assert_eq!((node.asks(0xd1).is_err(), node.asks(0xd2)), (true, Ok(())));
}

/// What a member brings is stored only as the same net's, with this node in
/// it, and with the same text where the serial is the last one seen.
#[test]
fn a_member_brings_back_this_net_alone() {
    let net = NetFile::new("latch-ours");
    let node = Node::start(0xd8, &net);
    let (all, later) = ([0xd8, 0xd9], LATER);
    net.put(Some(&document_without(5, &all, Some(0xd9), later)));
    assert!(node.asks(0xd9).is_err());
    net.put(None);
    node.again();
    let seen = of(&node.me).unwrap().unwrap().seen.unwrap();
    let brings = |bytes: Vec<u8>| bring_back(&verify_signed(&bytes).unwrap(), &seen, node.last());
    for (bytes, says) in [
        (document_of("other", 9, &all, None, later), "it is the net other, and the net net-d8 is this node's door"),
        (document(9, &[0xd9], later), "does not name this node"),
        (document(6, &all, later), "this is another document of that serial"),
        (document(5, &all, later), "its serial 5 is older than 6"),
        (document(9, &all, 1_793_577_601), "it ended at"),
    ] {
        let why = brings(bytes).expect_err(says).to_string();
        assert!(why.contains(says) && !net.0.exists(), "{says}: {why}");
    }
    assert!(matches!(brings(document_without(5, &all, Some(0xd9), later)), Ok(Taken::Kept { .. })));
    assert!(node.asks(0xd9).unwrap_err().contains("removed this key"));
}
