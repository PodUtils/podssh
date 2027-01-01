//! The node's words of a peer that its net does not name (T-1220).

use podssh_relay::identity::Identity;

use super::super::doc::Doc;
use super::*;

const OWNER: &str = include_str!("testdata/owner.pub");

/// One rule for each peer that the net refuses: one line that names the
/// net, its serial, the peer's own key and the owner's command for that
/// key, and says that the member is the podssh key, not the SSH key.
#[test]
fn a_peer_that_the_net_does_not_name_is_refused_with_its_key_and_the_command_that_adds_it() {
    let doc = Doc::new("home", OWNER.trim(), 1_793_577_600, 4_102_444_800).unwrap();
    for seed in [1u8, 0x41, 0xfe] {
        let peer = Identity::from_seed(&[seed; 32]).public();
        let line = not_member(&doc, &peer);
        assert!(!line.contains('\n'), "one line: {line}");
        // The node's tests of the net find the refusal by these words.
        assert!(line.starts_with("it is not a member of the net home (serial 1)"), "{line}");
        assert!(line.contains(&format!("podssh net add NAME {},", peer.fingerprint())), "{line}");
        assert!(line.contains("client.key") && line.contains("never its SSH key"), "{line}");
        assert!(line.contains("podssh net take"), "{line}");
    }
}

/// A net of the owner's key with a member for each seed, signed: a file.
pub(in crate::net) fn document(serial: u64, seeds: &[u8], expires: i64) -> Vec<u8> {
    document_without(serial, seeds, None, expires)
}

/// [`document`], and then one more whose owner removed the member `gone`.
pub(in crate::net) fn document_without(serial: u64, seeds: &[u8], gone: Option<u8>, expires: i64) -> Vec<u8> {
    document_of("home", serial, seeds, gone, expires)
}

/// [`document_without`] of the net `net`.
pub(in crate::net) fn document_of(net: &str, serial: u64, seeds: &[u8], gone: Option<u8>, expires: i64) -> Vec<u8> {
    use podssh_ssh::russh::keys::PrivateKey;
    static OWNER_KEY: std::sync::OnceLock<PrivateKey> = std::sync::OnceLock::new();
    let key = OWNER_KEY
        .get_or_init(|| PrivateKey::random(&mut rand::rng(), podssh_ssh::russh::keys::Algorithm::Ed25519).unwrap());
    let line = key.public_key().to_openssh().unwrap();
    let mut doc = Doc::new(net, line.trim(), 1_793_577_600, expires).unwrap();
    let member = |seed: &u8| {
        super::super::doc::member_value(&super::super::doc::Member {
            name: format!("m{seed:02x}"),
            key: podssh_relay::identity::KeyName::Key(key_of(*seed)),
            roles: vec!["node".into()],
            tickets: Default::default(),
            routes: Vec::new(),
            relay: None,
            shares: Vec::new(),
            tunnel: None,
        })
    };
    let mut values: Vec<_> = seeds.iter().map(member).collect();
    while doc.serial < serial {
        doc = doc.next(1_793_577_600, expires, |list| list.append(&mut values)).unwrap();
    }
    if let Some(seed) = gone {
        let name = format!("m{seed:02x}");
        doc = doc.next(1_793_577_600, expires, |list| list.retain(|member| member["name"] != name.as_str())).unwrap();
    }
    let bytes = doc.to_bytes();
    let by = crate::keygen_sign::Signing::Key(Box::new(key.clone()));
    [bytes.clone(), super::super::sign::sign_bytes(&by, &bytes).unwrap().into_bytes()].concat()
}

pub(in crate::net) fn key_of(seed: u8) -> PublicKey {
    Identity::from_seed(&[seed; 32]).public()
}

/// This thread's net in a file of the test, which `put` writes and `None`
/// takes away, as a disk that fails a read.
pub(in crate::net) struct NetFile(pub(in crate::net) PathBuf);

impl NetFile {
    pub(in crate::net) fn new(tag: &str) -> NetFile {
        let dir = std::env::temp_dir().join(format!("podssh-admit-{tag}-{}", std::process::id()));
        podssh_relay::cache::private_dir(&dir).unwrap();
        let path = dir.join("net.doc");
        store::TEST_PLACE.with(|place| *place.borrow_mut() = Some(store::Place::File(path.clone())));
        NetFile(path)
    }

    pub(in crate::net) fn put(&self, bytes: Option<&[u8]>) {
        match bytes {
            Some(bytes) => drop(store::replace(&self.0, bytes).unwrap()),
            None => std::fs::remove_file(&self.0).unwrap(),
        }
    }
}

impl Drop for NetFile {
    fn drop(&mut self) {
        store::TEST_PLACE.with(|place| *place.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}

pub(in crate::net) const LATER: i64 = 4_102_444_800;

/// One read that fails refuses its own session alone (T-1412): a node that
/// the net of its host does not name has its door again at the next one, and
/// a member's node lets in its members again.
#[test]
fn one_fault_of_the_disk_refuses_one_session_and_no_more() {
    for (seeds, stranger) in [(&[0x51u8, 0x52][..], true), (&[0x50, 0x51][..], false)] {
        let file = NetFile::new("fault");
        let net = document(2, seeds, LATER);
        // The fault can also be there as the node starts.
        for at_start in [false, true] {
            file.put(Some(&net));
            if at_start {
                file.put(None);
            }
            let door = admit(None, key_of(0x50));
            if !at_start {
                assert_eq!(door(&key_of(0x51), &Ask::Target), Ok(()));
                file.put(None);
            }
            let why = door(&key_of(0x51), &Ask::Target).expect_err("a door that cannot be read");
            assert!(why.contains("cannot be trusted"), "{why}");
            file.put(Some(&net));
            assert_eq!(door(&key_of(0x51), &Ask::Target), Ok(()), "right again, {seeds:x?}");
            assert_eq!(door(&key_of(0x5f), &Ask::Target).is_ok(), stranger, "{seeds:x?}");
        }
    }
}

/// A net that named the node and goes leaves nobody in by a wider door, and
/// a door made again in this run, or in the binary after it, keeps that; the
/// owner who names the node again gets it back with no start (T-1412).
#[test]
fn a_net_that_goes_while_the_node_runs_opens_nothing() {
    let file = NetFile::new("gone");
    let (me, member) = (key_of(0x60), key_of(0x61));
    file.put(Some(&document(2, &[0x60, 0x61], LATER)));
    let door = admit(None, me);
    assert_eq!(door(&member, &Ask::Target), Ok(()));
    file.put(Some(&document(3, &[0x61], LATER)));
    // The hand-over carries each part of the run; a start again has them too.
    let again = admit(None, me);
    for door in [&door, &again] {
        let why = door(&member, &Ask::Target).expect_err("the net went");
        assert!(why.contains(&format!("podssh net add NAME {me}")) && !why.contains("start"), "{why}");
    }
    assert!(crate::node_upgrade::parts::part(&netted::part(&me)).is_some(), "the next binary gets it");
    let name = netted::part(&me);
    assert!(name.len() <= crate::node_upgrade::state::MAX_PART_NAME, "a longer name fails each hand-over: {name}");
    file.put(Some(&document(4, &[0x60, 0x61], LATER)));
    for door in [&door, &again] {
        assert_eq!(door(&member, &Ask::Target), Ok(()));
    }
    // The keys of --allow come in beside it all the while.
    let allow = file.0.with_file_name("allow");
    std::fs::write(&allow, format!("{}\n", key_of(0x62))).unwrap();
    let door = admit(Some(allow), me);
    file.put(Some(&document(5, &[0x61], LATER)));
    assert_eq!((door(&key_of(0x62), &Ask::Target), door(&member, &Ask::Target).is_ok()), (Ok(()), false));
}

/// A document that ended lets nobody in, and the node still goes online on
/// a road that needs a door, as a member brings the newer document there.
#[test]
fn a_document_that_ended_shuts_the_door_and_not_the_node() {
    let file = NetFile::new("ended");
    let me = key_of(0x70);
    file.put(Some(&document(2, &[0x70, 0x71], 1_793_577_601)));
    assert!(member_door(&me).unwrap_err().contains("ended at"));
    assert_eq!(door_net(&me).as_deref(), Some("home"));
    assert_eq!(door_net(&key_of(0x7f)), None, "a key that it does not name");
    assert!(members_only(me).0(&key_of(0x71), &Ask::Target).unwrap_err().contains("ended at"));
    assert!(line(&me).unwrap().contains("so it lets nobody in"));
}

/// A node that its net's owner removed goes online on a road that needs a
/// door, and lets nobody in there until it is added again, which a client
/// with the newer document brings. Two doors of one process agree.
#[test]
fn a_node_that_was_removed_is_online_for_the_document_that_adds_it() {
    let file = NetFile::new("removed");
    let (me, member) = (key_of(0x80), key_of(0x81));
    let early = Netted::of(&me);
    file.put(Some(&document_without(2, &[0x80, 0x81], Some(0x80), LATER)));
    assert!(member_door(&me).is_err());
    assert_eq!(door_net(&me).as_deref(), Some("home"), "it stays online");
    assert!(members_only(me).0(&member, &Ask::Target).is_err());
    assert!(admit(None, me)(&member, &Ask::Target).is_err());
    assert!(early.was(&me), "what one door saw, each knows");
    file.put(Some(&document(4, &[0x80, 0x81], LATER)));
    assert_eq!(members_only(me).0(&member, &Ask::Target), Ok(()));
}

/// With the net's document gone while the node runs, neither the token nor a
/// credential that somebody made for a key opens the door; a node of no net
/// has the door that it had.
#[test]
fn a_list_that_went_proves_no_key() {
    let (me, peer) = (Identity::from_seed(&[7; 32]).public(), Identity::from_seed(&[8; 32]).public());
    // No net names these keys here.
    assert_eq!(verdict(&me, &peer, Asks::Any), Verdict::Outside);
    let was = Netted(std::sync::atomic::AtomicBool::new(true));
    assert_eq!(was.verdict(&me, &peer, Asks::Target(None)), Verdict::Refused(netted::net_gone(&me, None)));
    assert_eq!(Netted::of(&me).verdict(&me, &peer, Asks::Target(None)), Verdict::Outside);
    // The list of removed keys went with it, so no credential proves a key
    // clean (T-1372).
    assert_eq!(was.kept_out(&me, &peer), Some(netted::net_gone(&me, None)));
    assert_eq!(Netted::of(&me).kept_out(&me, &peer), None);
}

/// A credential lets a guest in while the net's document is in force, and not
/// past its time. Neither has a
/// word for a node that it does not name.
#[test]
fn a_credential_goes_with_a_document_in_force() {
    let file = NetFile::new("past");
    let (me, guest, removed) = (key_of(0xc0), key_of(0xc5), key_of(0xc1));
    let all = [0xc0, 0xc1, 0xc2];
    let ended = 1_793_577_601;
    let out = |of: &PublicKey, peer: &PublicKey| Netted::of(of).kept_out(of, peer);
    file.put(Some(&document_without(2, &all, Some(0xc1), LATER)));
    assert_eq!(out(&me, &guest), None);
    assert!(out(&me, &removed).unwrap().contains("its owner removed this key"));
    file.put(Some(&document_without(2, &all, Some(0xc1), ended)));
    let why = out(&me, &guest).expect("the list is past its time");
    for part in ["ended at", "podssh net renew", "no grant and no bearer", "--allow still comes in"] {
        assert!(why.contains(part) && !why.contains('\n'), "{part}: {why}");
    }
    assert!(out(&me, &removed).unwrap().contains("its owner removed this key"), "a removal has no end");
    assert_eq!(out(&key_of(0xcf), &guest), None, "a node of no net");
    file.put(Some(&document_without(3, &all, Some(0xc1), LATER)));
    assert_eq!(out(&me, &guest), None, "renewed");
}

/// The open session's question over one list after another (T-1319): a
/// removal ends it; a file that is gone or damaged, a document that ended
/// and one of no change do not, though none of them lets a new one in.
#[test]
fn an_open_session_ends_by_a_removal_alone() {
    let file = NetFile::new("open");
    let (me, gone, stays) = (key_of(0x90), key_of(0x91), key_of(0x92));
    let all = [0x90, 0x91, 0x92];
    file.put(Some(&document(2, &all, LATER)));
    let door = admit(None, me);
    let open = |peer: &PublicKey| super::super::door::of_open(|| door(peer, &Ask::Target));
    // As a look of the watch or a session of another key brings it.
    let looked = || super::super::door::saw_net(&store::door().unwrap().unwrap());
    assert_eq!((door(&gone, &Ask::Target), open(&gone), open(&stays)), (Ok(()), Ok(()), Ok(())));
    for bytes in [None, Some(&b"half of a docu"[..])] {
        file.put(bytes);
        assert!(door(&gone, &Ask::Target).is_err(), "nobody new");
        assert_eq!((open(&gone), open(&stays)), (Ok(()), Ok(())), "nobody out: {bytes:?}");
        file.put(Some(&document(2, &all, LATER)));
    }
    file.put(Some(&document(3, &all, 1_793_577_601)));
    looked();
    assert!(door(&gone, &Ask::Target).unwrap_err().contains("ended at"));
    assert_eq!((open(&gone), open(&stays)), (Ok(()), Ok(())), "an end is no removal");
    file.put(Some(&document_without(3, &all, Some(0x91), LATER)));
    looked();
    assert!(open(&gone).unwrap_err().contains("its owner removed this key"));
    assert_eq!(open(&stays), Ok(()));
    // The net that named the node goes on to one that does not.
    file.put(Some(&document(9, &[0x92], LATER)));
    looked();
    assert!(open(&stays).unwrap_err().contains("no net that it holds names it now"));
}

/// What the pair's token let in before a net was the door stays when one
/// comes, as nobody took it away; a key that the net removed does not.
#[test]
fn a_session_of_the_token_stays_when_a_net_comes() {
    let file = NetFile::new("token");
    file.put(Some(&document(2, &[0x99], LATER)));
    let node = podssh_relay::e2e::node(
        Arc::new(Identity::from_seed(&[0xa0; 32])),
        admit(None, key_of(0xa0)),
        Arc::new(|_| {}),
        None,
        None,
    );
    let seat = |seed: u8| {
        let session = super::super::door::seated(&node);
        move || (session.admit)(&key_of(seed), &Ask::Target)
    };
    let (stranger, removed) = (seat(0xa1), seat(0xa2));
    assert_eq!((stranger(), removed()), (Ok(()), Ok(())));
    file.put(Some(&document_without(3, &[0xa0, 0xa2], Some(0xa2), LATER)));
    super::super::door::saw_net(&store::door().unwrap().unwrap());
    assert!(seat(0xa1)().unwrap_err().contains("not a member"), "nobody new by the token");
    assert_eq!(stranger(), Ok(()));
    assert!(removed().unwrap_err().contains("its owner removed this key"));
}

/// Over the iroh road with no channel, whose door alone knows the key: a
/// document that ended lets no member connect anew, and closes no connection
/// of one when a list changes; a removal does.
#[cfg(feature = "iroh")]
#[test]
fn the_iroh_door_with_no_channel_keeps_a_member_s_connection_when_the_document_ended() {
    use crate::node_iroh::admission::Gate;
    let file = NetFile::new("iroh");
    let (me, all) = (key_of(0xb0), [0xb0, 0xb1, 0xb2]);
    file.put(Some(&document(2, &all, LATER)));
    let _watched = admit(None, me);
    let gate = Gate::new(None, me, false, |_| {});
    let key = |seed: u8| iroh::PublicKey::from_bytes(&key_of(seed).0).unwrap();
    assert!(gate.admits(&key(0xb1)));
    file.put(Some(&document(3, &all, 1_793_577_601)));
    crate::net::door::saw_net(&store::door().unwrap().unwrap());
    crate::net::door::tests_changed();
    assert!(gate.admits(&key(0xb1)), "its open connection");
    assert!(!gate.admits(&key(0xb2)), "a new one");
    file.put(Some(&document_without(4, &all, Some(0xb1), LATER)));
    crate::net::door::saw_net(&store::door().unwrap().unwrap());
    crate::net::door::tests_changed();
    assert!(!gate.admits(&key(0xb1)), "a removal");
}
