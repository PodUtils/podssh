//! A join token (T-1079) made and read back here: each field and the
//! document checked, the namespace of a token apart from a document's, a
//! changed byte refused, and the claim of a token used on a host.

use podssh_relay::identity::{Identity, KeyName};
use podssh_ssh::russh::keys::{Algorithm, PrivateKey};

use super::super::doc::{Doc, Member};
use super::super::edit;
use super::super::sign;
use super::super::store::Place;
use super::*;
use crate::keygen_sign::Signing;

const ID: &str = "0123456789abcdef0123456789abcdef";

/// An owner's key, a net of one member made by a token's key, and that
/// key.
fn made() -> (Signing, Signed, Identity) {
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    let owner = key.public_key().to_openssh().unwrap();
    let first = Doc::new("home", owner.trim(), 1_793_577_600, 4_102_444_800).unwrap();
    let identity = Identity::from_seed(&[7u8; 32]);
    let member = Member {
        name: "node-07".into(),
        key: KeyName::Key(identity.public()),
        roles: vec!["node".into()],
        tickets: Default::default(),
        routes: Vec::new(),
        relay: None,
        shares: Vec::new(),
        tunnel: None,
    };
    let (next, _) = edit::with_member(&first, &member, 1_793_577_600, 4_102_444_800).unwrap();
    let signing = Signing::Key(Box::new(key));
    let signed = sign::sign_with(&next, &signing).unwrap();
    (signing, signed, identity)
}

fn minted<'a>(signed: &'a Signed, identity: &'a Identity, role: &'a str) -> Minted<'a> {
    Minted {
        id: ID,
        net: &signed.doc.name,
        owner: &signed.doc.owner,
        member: "node-07",
        role,
        issued: 1_793_577_600,
        expires: 1_793_581_200,
        identity,
        signed,
    }
}

#[test]
fn a_token_reads_back_whole_and_names_its_key_in_no_word() {
    let (signing, signed, identity) = made();
    let text = text(&minted(&signed, &identity, "node"), &signing).unwrap();
    let token = read(&text).expect("the token");
    assert_eq!((token.id.as_str(), token.short(), token.net.as_str()), (ID, "01234567", "home"));
    assert_eq!((token.member.as_str(), token.role.as_str(), token.expires), ("node-07", "node", 1_793_581_200));
    assert_eq!(token.identity.public(), identity.public());
    assert_eq!(token.signed.bytes, signed.bytes);
    let seed = hex(&identity.seed()[..]);
    assert!(text.contains(&seed), "the token holds the member's key");
    assert!(!format!("{token:?}").contains(&seed), "the Debug of a token shows its key");
}

#[test]
fn a_changed_token_another_namespace_and_a_role_that_its_document_does_not_give_are_refused() {
    let (signing, signed, identity) = made();
    let text = text(&minted(&signed, &identity, "node"), &signing).unwrap();
    let changed = text.replacen("\"member\":\"node-07\"", "\"member\":\"node-08\"", 1);
    assert_ne!(changed.as_str(), text.as_str());
    let why = read(&changed).unwrap_err();
    assert!(why.contains("incorrect signature") || why.contains("signature"), "{why}");
    // The same line signed as a document is no token: the namespaces differ.
    let (body, _) = sign::split(text.as_bytes()).unwrap();
    let as_doc = sign::sign_bytes(&signing, body).unwrap();
    let doc_signed = format!("{}{as_doc}", String::from_utf8_lossy(body));
    let why = read(&doc_signed).unwrap_err();
    assert!(why.contains("namespace"), "{why}");
    // Signed rightly, but its document does not give the member the role.
    let exit = text_of(&signing, &minted(&signed, &identity, "exit"));
    let why = read(&exit).unwrap_err();
    assert!(why.contains("with the role exit"), "{why}");
    // Another member's key in the token.
    let other = Identity::from_seed(&[8u8; 32]);
    let why = read(&text_of(&signing, &Minted { identity: &other, ..minted(&signed, &identity, "node") })).unwrap_err();
    assert!(why.contains("does not name the token's key"), "{why}");
    // Each text that is no signed token says what it is (T-1108).
    let table: &[(&str, &str)] = &[
        ("", "the token file is empty"),
        (" \n\n", "the token file is empty"),
        ("{}\n", "it is no join token of podssh net"),
        ("not a token\n", "it is no join token of podssh net"),
        ("{\"podssh-net-token\":1}\n", "no owner's signature after the token's line"),
    ];
    for (junk, says) in table {
        let why = read(junk).unwrap_err();
        assert!(why.contains(says), "{junk:?}: {why}");
    }
}

fn text_of(signing: &Signing, minted: &Minted<'_>) -> String {
    text(minted, signing).unwrap().to_string()
}

#[test]
fn a_token_is_claimed_once_and_any_marker_refuses_it() {
    let dir = std::env::temp_dir().join(format!("podssh-net-token-used-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    podssh_relay::cache::private_dir(&dir).unwrap();
    let place = Place::File(dir.join("net.doc"));
    assert!(!spent(&place, ID), "no marker yet");
    let first = claim(&place, ID, 1_000).expect("the first claim");
    assert_eq!(first.path, dir.join(format!("net.doc.token-{ID}{USED_SUFFIX}")));
    assert!(spent(&place, ID) && spent(&place, &ID.to_uppercase()));
    assert!(matches!(claim(&place, ID, 1_000), Err(NotClaimed::Used)), "a second claim");
    // A claim given up: the token can join again.
    first.release();
    assert!(!spent(&place, ID));
    // Of claims at once, one is made.
    let made: Vec<bool> = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..8).map(|_| scope.spawn(|| claim(&place, ID, 1_000).is_ok())).collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    assert_eq!(made.iter().filter(|made| **made).count(), 1, "{made:?}");
    // A marker that this host cannot trust refuses the token too.
    let other = "fedcba9876543210fedcba9876543210";
    let marker = dir.join(format!("net.doc.token-{other}{USED_SUFFIX}"));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.join("gone"), &marker).unwrap();
        assert!(spent(&place, other) && matches!(claim(&place, other, 1_000), Err(NotClaimed::Used)));
        std::fs::remove_file(&marker).unwrap();
    }
    std::fs::write(&marker, "not ours\n").unwrap();
    assert!(matches!(claim(&place, other, 1_000), Err(NotClaimed::Used)), "a marker of another mode");
    let _ = std::fs::remove_dir_all(&dir);
}
