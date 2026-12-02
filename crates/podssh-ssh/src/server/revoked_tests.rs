//! The text list of `--revoked-keys` (T-1078), and the choice between it
//! and a binary KRL (T-1101): each line read or refusing the list, a serial
//! and an ID of the text for each CA, and a file that is neither form.

use russh::keys::ssh_key::certificate::{Builder, CertType};
use russh::keys::ssh_key::private::{Ed25519Keypair, PrivateKey};
use russh::keys::ssh_key::HashAlg;

use super::*;

fn key_line() -> (KeyData, String) {
    let key = crate::keygen::generate(crate::keygen::KeyKind::Ed25519, "t").unwrap();
    (key.public_key().key_data().clone(), key.public_key().to_openssh().unwrap())
}

fn seeded(seed: u8) -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]))
}

/// A user certificate of `ca` with `serial` and the key ID `id`.
fn cert(ca: &PrivateKey, serial: u64, id: &str) -> Certificate {
    let key = seeded(9).public_key().key_data().clone();
    let mut b = Builder::new([1u8; 16], key, 0, u64::MAX).unwrap();
    b.cert_type(CertType::User).unwrap();
    b.serial(serial).unwrap();
    b.key_id(id).unwrap();
    b.valid_principal("alice").unwrap();
    b.sign(ca).unwrap()
}

/// Each kind of line of the list, and each line that refuses it whole.
#[test]
fn each_line_is_read_or_refuses_the_list() {
    let ((a, a_line), (b, b_line), (c, _)) = (key_line(), key_line(), key_line());
    let fp = b.fingerprint(HashAlg::Sha256).to_string();
    let text = format!("# revoked\n\n{a_line}\nhash: {fp}\nserial: 5\nserial: 10-20\nid: alice@laptop\n");
    let list = Revoked::parse(&text, "list").unwrap();
    assert_eq!(list.len(), 5);
    assert!(list.notes().is_empty());
    assert!(list.key(&a).is_some() && list.key(&b).is_some() && list.key(&c).is_none());
    assert!(list.key(&b).unwrap().contains("fingerprint"));
    let keyed = Revoked::parse(&format!("key: {b_line}\n"), "list").unwrap();
    assert!(keyed.key(&b).is_some());
    for (bad, words) in [
        ("serial: 20-10", "past its end"),
        ("serial: -1", "is not a serial"),
        ("serial: 0x10", "is not a serial"),
        ("id:", "names no key ID"),
        ("hash: MD5:ab", "is not a fingerprint"),
        // 43 characters whose last one leaves bits over: no SHA-256.
        ("hash: SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAB", "is not a fingerprint"),
        ("ssh-ed25519 notbase64", "not a public key"),
        ("nonsense", "not a public key"),
    ] {
        let why = Revoked::parse(&format!("{a_line}\n{bad}\n"), "list").expect_err(bad);
        assert!(why.starts_with("list, line 2: ") && why.contains(words), "{bad}: {why}");
    }
    // A text that begins as a KRL is read as one, and this one is cut short.
    // Two bytes of a format word of four.
    let krl = Revoked::parse("SSHKRL\n\0re", "krl").expect_err("binary");
    assert!(krl.starts_with("krl: the KRL's header ends early"), "{krl}");
}

/// A serial and an ID of the text hold for the certificates of each CA; a
/// certificate is refused by its key and by its CA's key too.
#[test]
fn a_serial_or_an_id_of_the_text_holds_for_each_ca() {
    let (ca, other) = (seeded(7), seeded(8));
    let list = Revoked::parse("serial: 5\nserial: 10-20\nid: alice@laptop\n", "list").unwrap();
    for signer in [&ca, &other] {
        let serial = list.certificate(&cert(signer, 5, "x")).expect("serial 5");
        assert!(serial.contains("its serial 5 is in the revoked keys of list"), "{serial}");
        assert!(list.certificate(&cert(signer, 15, "x")).is_some());
        let id = list.certificate(&cert(signer, 7, "alice@laptop")).expect("the ID");
        assert!(id.contains("its key ID \"alice@laptop\""), "{id}");
        assert!(list.certificate(&cert(signer, 21, "bob")).is_none());
    }
    let user = seeded(9).public_key().to_openssh().unwrap();
    let by_key = Revoked::parse(&user, "list").unwrap();
    assert!(by_key.certificate(&cert(&ca, 1, "x")).unwrap().contains("the key is in"));
    let by_ca = Revoked::parse(&ca.public_key().to_openssh().unwrap(), "list").unwrap();
    assert!(by_ca.certificate(&cert(&ca, 1, "x")).unwrap().contains("its CA is in"));
    assert!(by_ca.certificate(&cert(&other, 1, "x")).is_none());
}

/// `read` takes text in UTF-8 or a KRL, and refuses anything else, and a
/// file past [`MAX_FILE`], in one line.
#[test]
fn read_refuses_a_file_of_neither_form_or_too_large() {
    assert_eq!(Revoked::read(b"serial: 5\n", "list").unwrap().len(), 1);
    let why = Revoked::read(b"serial: 5\n\xff\xfe\n", "list").expect_err("not UTF-8");
    assert!(why.starts_with("list is neither a binary KRL") && why.contains("byte 11"), "{why}");
    let large = vec![b'#'; MAX_FILE as usize + 1];
    let why = Revoked::read(&large, "list").expect_err("too large");
    assert!(why.contains("more than the 16 MiB"), "{why}");
}
