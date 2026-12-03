//! The rules of the user certificates of a login (T-1100): which
//! certificate is valid to offer, and which key each one goes with. One
//! table for the validity, one for the pairing; what each case says is read
//! from a log in a file.

use super::*;
use crate::algorithms::{Algorithms, Kind};
use crate::options::LogLevel;
use russh::keys::ssh_key::certificate::Builder;
use russh::keys::ssh_key::private::Ed25519Keypair;
use russh::keys::ssh_key::public::{EcdsaPublicKey, Ed25519PublicKey, SkEcdsaSha2NistP256, SkEd25519};
use russh::keys::{Algorithm, EcdsaCurve};

/// A fixed time of the tests, in seconds since 1970.
const NOW: u64 = 1_800_000_000;

/// A key of the tests, the same for each `seed`.
fn key(seed: u8) -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]))
}

/// A certificate of `of`'s key, as `kind`, valid over `window` (seconds
/// from [`NOW`]; `None` for its end: forever), with the ID `id`, signed by
/// the test's CA.
fn cert(of: &PrivateKey, kind: CertType, window: (i64, Option<i64>), id: &str) -> Certificate {
    cert_of_data(of.public_key().key_data(), kind, window, id)
}

/// [`cert`] of the public key `data`: of a security key's, which no
/// private key here holds.
fn cert_of_data(data: &KeyData, kind: CertType, window: (i64, Option<i64>), id: &str) -> Certificate {
    let after = NOW.saturating_add_signed(window.0);
    let before = window.1.map_or(u64::MAX, |end| NOW.saturating_add_signed(end));
    let mut b = Builder::new([7u8; 16], data.clone(), after, before).unwrap();
    b.serial(9).unwrap();
    b.key_id(id).unwrap();
    b.cert_type(kind).unwrap();
    b.valid_principal("alice").unwrap();
    b.sign(&key(200)).unwrap()
}

/// A valid user certificate of `of`'s key.
fn valid(of: &PrivateKey, id: &str) -> Certificate {
    cert(of, CertType::User, (-600, Some(3600)), id)
}

/// podssh's own `PubkeyAcceptedAlgorithms`, which takes each certificate.
fn own_list() -> UserKeys {
    UserKeys::of(&Algorithms::default())
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("podssh-keys-cert-{tag}-{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A log at DEBUG into a file of `dir`, and a way to read what it said.
fn log_in(dir: &Path) -> (Log, PathBuf) {
    let path = dir.join("log");
    (Log::to_file(LogLevel::Debug1, &path).unwrap(), path)
}

fn said(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Each kind of certificate is offered or said, with its reason: a host's
/// is not, the start is taken 60 s early and the end strict, as a server
/// checks them.
#[test]
fn a_certificate_is_offered_only_while_it_is_a_valid_user_certificate() {
    let alice = key(1);
    // The case's name, its type, its window from now in seconds (no end:
    // valid forever), and why it is not offered, if not.
    type Case<'a> = (&'a str, CertType, (i64, Option<i64>), Option<&'a str>);
    #[rustfmt::skip]
    let cases: &[Case] = &[
        ("valid", CertType::User, (-600, Some(3600)), None),
        ("valid forever", CertType::User, (-600, None), None),
        ("a start inside the skew", CertType::User, (30, Some(3600)), None),
        ("a start just past the skew", CertType::User, (61, Some(3600)), Some("not valid before")),
        ("not valid yet", CertType::User, (3600, Some(7200)), Some("not valid before")),
        ("expired", CertType::User, (-7200, Some(-3600)), Some("expired at")),
        ("an end at this second", CertType::User, (-600, Some(0)), Some("expired at")),
        ("a host's", CertType::Host, (-600, Some(3600)), Some("a host certificate")),
    ];
    for (name, kind, window, refused) in cases {
        let got = usable(&cert(&alice, *kind, *window, "c"), NOW);
        match refused {
            None => assert_eq!(got, Ok(()), "{name}"),
            Some(words) => {
                let why = got.expect_err(name);
                assert!(why.contains(*words), "{name}: {why}");
                if *kind == CertType::User {
                    assert!(why.contains("this host's clock says 2027-01-15 08:00:00 UTC"), "{name}: {why}");
                }
            }
        }
    }
}

/// The text of a file: a certificate reads; a public key, or another text,
/// is said as what it is.
#[test]
fn the_text_of_a_certificate_file_is_read_or_said_as_what_it_is() {
    let alice = key(1);
    let line = valid(&alice, "c").to_openssh().unwrap();
    assert!(certificate_of(&format!("{line}\n")).is_ok());
    let public = alice.public_key().to_openssh().unwrap();
    assert_eq!(certificate_of(&public).unwrap_err(), "a public key, not a certificate");
    for text in ["", "garbage", "ssh-ed25519-cert-v01@openssh.com AAAA"] {
        let why = certificate_of(text).unwrap_err();
        assert!(why.starts_with("not an OpenSSH certificate"), "{text:?}: {why}");
    }
}

/// Where a case's certificates are: each of `CertificateFile`, and the one
/// beside the key file.
struct Pairing {
    name: &'static str,
    /// The certificates of `CertificateFile`, each a file, in order.
    listed: Vec<Certificate>,
    /// The certificate in `KEY-cert.pub` beside the key file.
    beside: Option<Certificate>,
    /// The key IDs that go out for alice's key file, in order.
    offered: &'static [&'static str],
    /// Words of the log, after the keys ran out.
    lines: &'static [&'static str],
}

/// Each certificate goes with the key that it holds: `CertificateFile`'s in
/// their order, else the one beside the key file; each at most once; one
/// not valid now is said and passed over; one of no key is said at the end.
#[test]
fn each_certificate_goes_with_the_key_that_it_holds_once() {
    let (alice, bob) = (key(1), key(2));
    let expired = cert(&alice, CertType::User, (-7200, Some(-3600)), "old");
    let cases = vec![
        Pairing {
            name: "a CertificateFile of the key",
            listed: vec![valid(&alice, "listed")],
            beside: None,
            offered: &["listed"],
            lines: &[],
        },
        Pairing {
            name: "two of the key, the first expired",
            listed: vec![expired.clone(), valid(&alice, "fresh")],
            beside: None,
            offered: &["fresh"],
            lines: &["(certificate ID \"old\", serial 9): it expired at"],
        },
        Pairing {
            name: "a CertificateFile of another key",
            listed: vec![valid(&bob, "bobs")],
            beside: None,
            offered: &[],
            lines: &["(certificate ID \"bobs\", serial 9): no key file or agent key here holds its key SHA256:"],
        },
        Pairing {
            name: "the one beside the key file",
            listed: vec![],
            beside: Some(valid(&alice, "beside")),
            offered: &["beside"],
            lines: &[],
        },
        Pairing {
            name: "an expired one beside the key file",
            listed: vec![],
            beside: Some(expired.clone()),
            offered: &[],
            lines: &["id-cert.pub (certificate ID \"old\", serial 9): it expired at"],
        },
        Pairing {
            name: "one beside the key file of another key",
            listed: vec![],
            beside: Some(valid(&bob, "bobs")),
            offered: &[],
            lines: &["it is of the key SHA256:"],
        },
        Pairing {
            name: "a CertificateFile: the one beside is not read, as OpenSSH's",
            listed: vec![valid(&alice, "listed")],
            beside: Some(valid(&alice, "beside")),
            offered: &["listed"],
            lines: &[],
        },
        Pairing {
            name: "the same certificate twice",
            listed: vec![valid(&alice, "twice"), valid(&alice, "twice")],
            beside: None,
            offered: &["twice"],
            lines: &[],
        },
    ];
    for case in cases {
        let dir = scratch("pairing");
        let (log, log_path) = log_in(&dir);
        let mut files = Vec::new();
        for (n, cert) in case.listed.iter().enumerate() {
            let path = dir.join(format!("listed-{n}-cert.pub"));
            std::fs::write(&path, cert.to_openssh().unwrap()).unwrap();
            files.push(path);
        }
        let id = dir.join("id");
        if let Some(cert) = &case.beside {
            std::fs::write(dir.join("id-cert.pub"), cert.to_openssh().unwrap()).unwrap();
        }
        let mut certs = Certs::read(&files, own_list(), &log);
        let data = alice.public_key().key_data().clone();
        let mut ids = Vec::new();
        while let Some((_, cert)) = certs.next_for(Some(id.as_path()), &data, NOW, &log) {
            ids.push(cert.key_id().to_string());
            assert!(ids.len() <= 4, "{}: no end: {ids:?}", case.name);
        }
        certs.say_unpaired(&log);
        assert_eq!(ids, case.offered, "{}", case.name);
        let text = said(&log_path);
        for words in case.lines {
            assert!(text.contains(*words), "{}: {words}: {text}", case.name);
        }
        // Asked again, each is out: nothing goes twice, nothing more is said.
        assert!(certs.next_for(Some(id.as_path()), &data, NOW, &log).is_none(), "{}", case.name);
        certs.say_unpaired(&log);
        assert_eq!(said(&log_path), text, "{}: said twice", case.name);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A file of `CertificateFile` that is no certificate is said once at the
/// start; one that is not there, at -v alone; a certificate of the agent
/// that a file also gave goes once.
#[test]
fn a_file_that_is_no_certificate_is_said_and_a_certificate_goes_once() {
    let dir = scratch("files");
    let (log, log_path) = log_in(&dir);
    let alice = key(1);
    let public = dir.join("id.pub");
    std::fs::write(&public, alice.public_key().to_openssh().unwrap()).unwrap();
    let big = dir.join("big-cert.pub");
    std::fs::write(&big, vec![b'a'; 70 * 1024]).unwrap();
    let missing = dir.join("missing-cert.pub");
    let mut certs = Certs::read(&[public.clone(), big.clone(), missing.clone()], own_list(), &log);
    let text = said(&log_path);
    assert!(text.contains(&format!("{}: a public key, not a certificate", public.display())), "{text}");
    assert!(text.contains(&format!("{}: larger than 64 KiB", big.display())), "{text}");
    assert!(text.contains(&format!("no certificate file at {}", missing.display())), "{text}");
    assert!(!certs.beside(), "a CertificateFile was given");
    let fresh = valid(&alice, "agent");
    assert!(certs.take("in the agent", &fresh, NOW, &log));
    assert!(!certs.take("in the agent", &fresh, NOW, &log), "offered twice");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `PubkeyAcceptedAlgorithms` judges a certificate by its own name, where
/// each certificate is taken: a list of the plain key alone keeps it back,
/// said at -v once; a list that names it takes it.
#[test]
fn the_list_judges_a_certificate_by_its_own_name_where_it_is_taken() {
    let alice = key(1);
    // The list, and whether the certificate of alice's Ed25519 key goes.
    let cases: &[(&str, bool)] = &[
        ("ssh-ed25519", false),
        ("ssh-ed25519-cert-v01@openssh.com", true),
        ("ssh-ed25519,ssh-ed25519-cert-v01@openssh.com", true),
        ("ecdsa-sha2-nistp256-cert-v01@openssh.com", false),
    ];
    for (list, goes) in cases {
        let dir = scratch("list");
        let (log, log_path) = log_in(&dir);
        let mut chosen = Algorithms::default();
        chosen.set(Kind::Pubkey, list.split(',').map(String::from).collect());
        let mut certs = Certs::read(&[], UserKeys::of(&chosen), &log);
        let cert = valid(&alice, "c");
        assert_eq!(certs.take("in the agent", &cert, NOW, &log), *goes, "{list}");
        let text = said(&log_path);
        let words =
            "(certificate ID \"c\", serial 9): ssh-ed25519-cert-v01@openssh.com is not in PubkeyAcceptedAlgorithms";
        assert_eq!(text.contains(words), !goes, "{list}: {text}");
        assert!(!certs.take("in the agent", &cert, NOW, &log), "{list}: taken or said once");
        assert_eq!(said(&log_path), text, "{list}: said twice");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A certificate of a security key's key (`id_ed25519_sk`, `id_ecdsa_sk`),
/// or of a TPM's ECDSA key, pairs as a key file's does: beside its key file
/// and of `CertificateFile`, once; the list judges it by its own name, so
/// that a list of the plain key's name alone keeps it back.
#[test]
fn a_certificate_of_a_security_key_or_a_tpm_key_pairs_as_a_key_file_s() {
    let ecdsa = PrivateKey::random(&mut rand::rng(), Algorithm::Ecdsa { curve: EcdsaCurve::NistP256 }).unwrap();
    let Some(EcdsaPublicKey::NistP256(point)) = ecdsa.public_key().key_data().ecdsa() else { panic!("a P-256 key") };
    // The key, the name of its key file, and the name of its certificate.
    let cases = [
        (KeyData::from(SkEd25519::new(Ed25519PublicKey([5; 32]), "ssh:")), "id_ed25519_sk", "sk-ssh-ed25519"),
        (KeyData::from(SkEcdsaSha2NistP256::new(*point, "ssh:")), "id_ecdsa_sk", "sk-ecdsa-sha2-nistp256"),
        (ecdsa.public_key().key_data().clone(), "id_ecdsa_tpm", "ecdsa-sha2-nistp256"),
    ];
    for (data, file, kind) in cases {
        let cert = cert_of_data(&data, CertType::User, (-600, Some(3600)), file);
        let name = cert.algorithm().to_certificate_type();
        assert_eq!(name, format!("{kind}-cert-v01@openssh.com"), "{file}");
        let dir = scratch("device");
        let (log, _) = log_in(&dir);
        let id = dir.join(file);
        std::fs::write(dir.join(format!("{file}-cert.pub")), cert.to_openssh().unwrap()).unwrap();
        let listed = dir.join("listed-cert.pub");
        std::fs::write(&listed, cert.to_openssh().unwrap()).unwrap();
        // Beside the key file, then of CertificateFile: each once.
        for files in [vec![], vec![listed.clone()]] {
            let mut certs = Certs::read(&files, own_list(), &log);
            let got = certs.next_for(Some(id.as_path()), &data, NOW, &log).map(|(_, c)| c);
            assert_eq!(got.as_ref(), Some(&cert), "{file}: {files:?}");
            assert!(certs.next_for(Some(id.as_path()), &data, NOW, &log).is_none(), "{file}: once");
        }
        // A list of the plain key's name alone keeps the certificate back.
        let mut chosen = Algorithms::default();
        chosen.set(Kind::Pubkey, vec![data.algorithm().as_str().to_string()]);
        let mut certs = Certs::read(&[], UserKeys::of(&chosen), &log);
        assert!(certs.next_for(Some(id.as_path()), &data, NOW, &log).is_none(), "{file}: {kind} alone");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// `KEY-cert.pub` beside a key file that is no certificate is said in one
/// line at the default level (INFO), whatever it holds instead, and the
/// plain key goes next (T-1108): text that is no certificate, an empty
/// file, bytes that are not UTF-8, a public key, a directory.
#[test]
fn a_file_beside_a_key_that_is_no_certificate_is_said_at_the_default_level() {
    let alice = key(1);
    let public = alice.public_key().to_openssh().unwrap();
    // The case's name, what the file holds (None: a directory), and a part
    // of the reason.
    let cases: &[(&str, Option<&[u8]>, &str)] = &[
        ("garbage", Some(b"garbage\n"), "not an OpenSSH certificate"),
        ("empty", Some(b""), "not an OpenSSH certificate"),
        ("not UTF-8", Some(&[0xff, 0xfe, 0x00, 0x80]), ""),
        ("a public key", Some(public.as_bytes()), "a public key, not a certificate"),
        ("a directory", None, ""),
    ];
    for (name, holds, why) in cases {
        let dir = scratch("beside-bad");
        let path = dir.join("log");
        let log = Log::to_file(LogLevel::Info, &path).unwrap();
        let id = dir.join("id");
        let beside = dir.join("id-cert.pub");
        match holds {
            Some(bytes) => std::fs::write(&beside, bytes).unwrap(),
            None => std::fs::create_dir(&beside).unwrap(),
        }
        let mut certs = Certs::read(&[], own_list(), &log);
        let data = alice.public_key().key_data().clone();
        assert!(certs.next_for(Some(id.as_path()), &data, NOW, &log).is_none(), "{name}");
        assert!(certs.next_for(Some(id.as_path()), &data, NOW, &log).is_none(), "{name}: read once");
        let text = said(&path);
        let head = format!("could not use the certificate file {}: {why}", beside.display());
        assert!(text.contains(&head), "{name}: {text}");
        assert_eq!(text.lines().count(), 1, "{name}: one line: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
