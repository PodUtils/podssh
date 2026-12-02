//! The binary KRL of `--revoked-keys` (T-1101), over bytes that a small
//! writer here builds by PROTOCOL.krl: each section and subsection read
//! into the set, a CA's serial and ID kept to that CA, and each form that
//! OpenSSH's krl.c refuses refused whole, the section named (the KRLs of
//! OpenSSH's own ssh-keygen: `revoked_openssh_tests.rs`).

use russh::keys::ssh_encoding::Encode;
use russh::keys::ssh_key::certificate::{Builder, CertType};
use russh::keys::ssh_key::private::{Ed25519Keypair, PrivateKey};
use sha2::Digest;

use super::*;

fn seeded(seed: u8) -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]))
}

/// The CAs A and B, the user whose certificates they sign, and a stranger.
fn a() -> PrivateKey {
    seeded(7)
}
fn b() -> PrivateKey {
    seeded(8)
}
fn user() -> KeyData {
    seeded(9).public_key().key_data().clone()
}
fn stranger() -> KeyData {
    seeded(10).public_key().key_data().clone()
}

fn blob(key: &KeyData) -> Vec<u8> {
    key.encode_vec().unwrap()
}

fn ca_blob(ca: &PrivateKey) -> Vec<u8> {
    blob(ca.public_key().key_data())
}

/// A user certificate of `ca` for [`user`], with `serial` and `id`.
fn cert(ca: &PrivateKey, serial: u64, id: &str) -> Certificate {
    let mut b = Builder::new([1u8; 16], user(), 0, u64::MAX).unwrap();
    b.cert_type(CertType::User).unwrap();
    b.serial(serial).unwrap();
    b.key_id(id).unwrap();
    b.valid_principal("alice").unwrap();
    b.sign(ca).unwrap()
}

// The writer: the wire forms of RFC 4251 in PROTOCOL.krl's order.

fn string(bytes: &[u8]) -> Vec<u8> {
    let mut out = (bytes.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(bytes);
    out
}

fn strings(items: &[&[u8]]) -> Vec<u8> {
    items.iter().flat_map(|item| string(item)).collect()
}

fn u64s(values: &[u64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn header(format: u32, comment: &[u8]) -> Vec<u8> {
    let mut out = KRL_MAGIC.to_vec();
    out.extend(format.to_be_bytes());
    for field in [3u64, 1_800_000_000, 0] {
        out.extend(field.to_be_bytes());
    }
    out.extend(string(b""));
    out.extend(string(comment));
    out
}

/// A section, or a subsection: its type, then its body as a string.
fn section(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend(string(body));
    out
}

fn krl(sections: &[Vec<u8>]) -> Vec<u8> {
    [header(1, b"test KRL"), sections.concat()].concat()
}

/// A certificates section of the CA blob `ca` (empty: each CA).
fn certs(ca: &[u8], subsections: &[Vec<u8>]) -> Vec<u8> {
    section(CERTIFICATES, &[string(ca), string(b""), subsections.concat()].concat())
}

fn bitmap(offset: u64, mpint: &[u8]) -> Vec<u8> {
    section(CERT_SERIAL_BITMAP, &[offset.to_be_bytes().to_vec(), string(mpint)].concat())
}

fn extension(name: &[u8], critical: u8) -> Vec<u8> {
    [string(name), vec![critical], string(b"contents")].concat()
}

const CERTIFICATES: u8 = 1;
const CERT_SERIAL_LIST: u8 = 0x20;
const CERT_SERIAL_RANGE: u8 = 0x21;
const CERT_SERIAL_BITMAP: u8 = 0x22;
const CERT_KEY_ID: u8 = 0x23;

/// A case read: its name, the KRL, each probe with the words of its line
/// (None: it may log in), and the words of a line passed over.
type ReadCase<'a> = (&'a str, Vec<u8>, Vec<(Probe, Option<&'a str>)>, Option<&'a str>);

/// What a case asks of the set.
// A row of a test's table, made once: the size of a certificate costs nothing.
#[allow(clippy::large_enum_variant)]
enum Probe {
    Key(KeyData),
    Cert(Certificate),
}

/// Each section and subsection read: what each probe is refused for (the
/// words of its line), or None where it may log in; and the line of what
/// the reader passed over.
#[test]
fn each_section_is_read_into_the_set() {
    use Probe::{Cert, Key};
    let (a, b) = (a(), b());
    let sha1 = sha1::Sha1::digest(blob(&user())).to_vec();
    let sha256 = sha2::Sha256::digest(blob(&user())).to_vec();
    let cases: Vec<ReadCase<'_>> = vec![
        ("an empty KRL", krl(&[]), vec![(Cert(cert(&a, 5, "x")), None), (Key(user()), None)], None),
        (
            "a serial list of one CA",
            krl(&[certs(&ca_blob(&a), &[section(CERT_SERIAL_LIST, &u64s(&[5, 9]))])]),
            vec![
                (Cert(cert(&a, 5, "x")), Some("its serial 5 is in the revoked keys of krl")),
                (Cert(cert(&a, 9, "x")), Some("its serial 9")),
                (Cert(cert(&a, 6, "x")), None),
                (Cert(cert(&b, 5, "x")), None),
            ],
            None,
        ),
        (
            "a serial range of each CA",
            krl(&[certs(b"", &[section(CERT_SERIAL_RANGE, &u64s(&[10, 20]))])]),
            vec![
                (Cert(cert(&b, 15, "x")), Some("its serial 15")),
                (Cert(cert(&a, 10, "x")), Some("its serial 10")),
                (Cert(cert(&a, 20, "x")), Some("its serial 20")),
                (Cert(cert(&a, 21, "x")), None),
            ],
            None,
        ),
        (
            "serial bitmaps: bits 0, 1 and 3; a sign byte; a second byte",
            krl(&[certs(
                &ca_blob(&a),
                &[bitmap(100, &[0x0b]), bitmap(200, &[0x00, 0x80]), bitmap(300, &[0x01, 0x00])],
            )]),
            vec![
                (Cert(cert(&a, 100, "x")), Some("its serial 100")),
                (Cert(cert(&a, 101, "x")), Some("its serial 101")),
                (Cert(cert(&a, 102, "x")), None),
                (Cert(cert(&a, 103, "x")), Some("its serial 103")),
                (Cert(cert(&a, 104, "x")), None),
                (Cert(cert(&a, 207, "x")), Some("its serial 207")),
                (Cert(cert(&a, 200, "x")), None),
                (Cert(cert(&a, 308, "x")), Some("its serial 308")),
                (Cert(cert(&a, 300, "x")), None),
                (Cert(cert(&b, 100, "x")), None),
            ],
            None,
        ),
        (
            "key IDs of one CA",
            krl(&[certs(&ca_blob(&a), &[section(CERT_KEY_ID, &strings(&[b"alice@laptop", b"bob"]))])]),
            vec![
                (Cert(cert(&a, 1, "alice@laptop")), Some("its key ID \"alice@laptop\"")),
                (Cert(cert(&a, 1, "bob")), Some("its key ID \"bob\"")),
                (Cert(cert(&b, 1, "alice@laptop")), None),
                (Cert(cert(&a, 1, "carol")), None),
            ],
            None,
        ),
        (
            "explicit keys",
            krl(&[section(2, &strings(&[&blob(&user())]))]),
            vec![
                (Key(user()), Some("the key is in the revoked keys of krl")),
                (Cert(cert(&a, 1, "x")), Some("the key is in")),
                (Key(stranger()), None),
            ],
            None,
        ),
        (
            "SHA-1 hashes",
            krl(&[section(3, &strings(&[&sha1]))]),
            vec![(Key(user()), Some("the key's SHA-1 hash is in")), (Key(stranger()), None)],
            None,
        ),
        (
            "SHA-256 hashes",
            krl(&[section(5, &strings(&[&sha256]))]),
            vec![(Key(user()), Some("the key's fingerprint is in")), (Key(stranger()), None)],
            None,
        ),
        (
            "a CA by its key",
            krl(&[section(2, &strings(&[&ca_blob(&a)]))]),
            vec![(Cert(cert(&a, 1, "x")), Some("its CA is in")), (Cert(cert(&b, 1, "x")), None)],
            None,
        ),
        (
            "a signature, passed over",
            [krl(&[certs(b"", &[section(CERT_SERIAL_LIST, &u64s(&[5]))])]), vec![4], string(b"key"), string(b"sig")]
                .concat(),
            vec![(Cert(cert(&b, 5, "x")), Some("its serial 5"))],
            Some("krl: the KRL's signature is not checked"),
        ),
        (
            "extensions that are not critical, passed over",
            krl(&[
                section(255, &extension(b"x@example.com", 0)),
                certs(b"", &[section(0x39, &extension(b"y@example.com", 0)), section(CERT_SERIAL_LIST, &u64s(&[6]))]),
            ]),
            vec![(Cert(cert(&b, 6, "x")), Some("its serial 6"))],
            Some("extension \"x@example.com\" (section 1) is not critical: passed over"),
        ),
    ];
    for (name, bytes, probes, note) in cases {
        let set = Revoked::read(&bytes, "krl").unwrap_or_else(|why| panic!("{name}: {why}"));
        for (probe, want) in probes {
            let got = match &probe {
                Key(key) => set.key(key),
                Cert(cert) => set.certificate(cert),
            };
            match (want, &got) {
                (None, None) => {}
                (Some(words), Some(why)) if why.contains(words) => {}
                _ => panic!("{name}: wanted {want:?}, got {got:?}"),
            }
        }
        match note {
            Some(words) => assert!(set.notes().iter().any(|n| n.contains(words)), "{name}: {:?}", set.notes()),
            None => assert!(set.notes().is_empty(), "{name}: {:?}", set.notes()),
        }
    }
    let two = krl(&[certs(&ca_blob(&a), &[section(CERT_SERIAL_LIST, &u64s(&[5, 9]))])]);
    assert_eq!(Revoked::read(&two, "krl").unwrap().len(), 2);
    assert!(Revoked::read(&krl(&[]), "krl").unwrap().is_empty());
}

/// Each form that OpenSSH refuses refuses the whole KRL, in one line that
/// names the section (and the subsection) and what is wrong with it.
#[test]
fn each_malformed_section_refuses_the_krl() {
    let a = ca_blob(&a());
    let sub = |kind: u8, body: &[u8]| krl(&[certs(&a, &[section(kind, body)])]);
    let full = vec![bitmap(1, &[0x55; 2048]); 129];
    // One byte past 2048 that is not a sign byte.
    let long: Vec<u8> = std::iter::once(1u8).chain([0u8; 2048]).collect();
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("format 2", header(2, b""), "header is of format 2"),
        ("a header cut short", header(1, b"")[..30].to_vec(), "header ends early"),
        ("a comment with a NUL", header(1, b"a\0b"), "header has a comment that holds a NUL byte"),
        ("a section of no known type", krl(&[section(7, b"")]), "section 1 (of no known type) is of type 7"),
        (
            "a section past the end",
            [krl(&[]), vec![2, 0, 0, 0, 9, 1, 2]].concat(),
            "section 1 (explicit keys) ends early",
        ),
        ("an explicit key cut short", krl(&[section(2, &[0, 0, 0, 5, 1])]), "(explicit keys) ends early"),
        (
            "a SHA-1 hash of 19 bytes",
            krl(&[section(3, &strings(&[&[1u8; 19]]))]),
            "a hash of 19 bytes, where each is of 20",
        ),
        ("a SHA-256 hash of 31 bytes", krl(&[section(5, &strings(&[&[1u8; 31]]))]), "where each is of 32"),
        ("a serial list of 7 bytes", sub(CERT_SERIAL_LIST, &[1u8; 7]), "subsection 1 (serial list) ends early"),
        ("serial 0 in a list", sub(CERT_SERIAL_LIST, &u64s(&[3, 0])), "revokes serial 0"),
        ("a range backwards", sub(CERT_SERIAL_RANGE, &u64s(&[9, 1])), "the range 9-1, whose start is past its end"),
        ("a range from 0", sub(CERT_SERIAL_RANGE, &u64s(&[0, 5])), "revokes serial 0"),
        ("a range with bytes after it", sub(CERT_SERIAL_RANGE, &u64s(&[1, 2, 3])), "has 8 bytes after its entries"),
        (
            "a negative bitmap",
            krl(&[certs(&a, &[bitmap(1, &[0x80])])]),
            "(serial bitmap) holds a bitmap that is a negative",
        ),
        ("a bitmap past OpenSSH's", krl(&[certs(&a, &[bitmap(1, &long)])]), "past the 2048"),
        ("a bitmap with serial 0", krl(&[certs(&a, &[bitmap(0, &[1])])]), "revokes serial 0"),
        ("a bitmap past the last serial", krl(&[certs(&a, &[bitmap(u64::MAX, &[2])])]), "runs past serial"),
        ("a key ID with a NUL", sub(CERT_KEY_ID, &strings(&[b"a\0b"])), "has a key ID that holds a NUL byte"),
        ("a subsection of no known type", sub(0x30, b""), "is of type 0x30"),
        ("a critical extension", krl(&[section(255, &extension(b"x@example.com", 1))]), "the critical extension"),
        ("a critical extension of certificates", sub(0x39, &extension(b"y@example.com", 1)), "the critical extension"),
        ("an extension with a byte after it", krl(&[section(255, &[extension(b"x", 0), vec![0]].concat())]), "after"),
        ("a CA key that does not read", krl(&[certs(b"garbage", &[])]), "names a CA key that does not read"),
        ("a CA key with a byte after it", krl(&[certs(&[a.clone(), vec![0]].concat(), &[])]), "1 bytes after it"),
        ("a signature cut short", [krl(&[]), vec![4], string(b"key")].concat(), "section 1 (signature) ends early"),
        ("more entries than serve reads", krl(&[certs(&a, &full)]), "more than 1048576 entries"),
    ];
    for (name, bytes, words) in cases {
        let why = Revoked::read(&bytes, "krl").expect_err(name);
        assert!(why.starts_with("krl: the KRL's ") && why.contains(words), "{name}: {why}");
    }
}
