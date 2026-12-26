//! The lists as OpenSSH 10.3p1 assembles them (`kex_assemble_names`), and
//! what they do to russh's lists and to the keys that podssh offers.

use russh::keys::ssh_key::certificate::Builder;
use russh::keys::ssh_key::public::{Ed25519PublicKey, KeyData, SkEd25519};
use russh::keys::{Algorithm, EcdsaCurve, HashAlg, PrivateKey};

use super::*;

fn names(kind: Kind, spec: &str) -> Vec<String> {
    assemble(kind, spec).unwrap_or_else(|e| panic!("{spec}: {e}")).names
}

#[test]
fn a_list_replaces_adds_takes_away_and_goes_first_as_in_openssh() {
    let own = own(Kind::Ciphers);
    assert!(own.contains(&"chacha20-poly1305@openssh.com".to_string()), "{own:?}");
    // A list, in its order; a pattern takes each name it matches.
    assert_eq!(names(Kind::Ciphers, "aes128-ctr,aes256-ctr"), ["aes128-ctr", "aes256-ctr"]);
    assert_eq!(names(Kind::Ciphers, "aes*-ctr"), ["aes128-ctr", "aes192-ctr", "aes256-ctr"]);
    // + adds after podssh's own, once each.
    let added = names(Kind::Ciphers, "+aes128-cbc,aes128-ctr");
    assert_eq!(added[..own.len()], own[..]);
    assert_eq!(added[own.len()..], ["aes128-cbc"]);
    // - takes away, with patterns.
    let taken = names(Kind::Ciphers, "-aes*-ctr");
    assert!(taken.iter().all(|n| !n.ends_with("-ctr")) && !taken.is_empty(), "{taken:?}");
    let taken = names(Kind::Kex, "-sntrup761*");
    assert_eq!(taken[..2], ["mlkem768x25519-sha256", "curve25519-sha256"], "both names of sntrup761 go");
    // ^ puts first, and the rest follows in podssh's order.
    let first = names(Kind::Ciphers, "^aes128-ctr");
    let rest: Vec<&String> = own.iter().filter(|n| *n != "aes128-ctr").collect();
    assert_eq!(first[0], "aes128-ctr");
    assert_eq!(first[1..].iter().collect::<Vec<&String>>(), rest, "{first:?}");
}

/// Each list by name: what podssh offers, then what a list may add to it.
/// The groups of algorithms are features of russh, and its own list changes
/// with its releases: a server or a key that podssh reached stays in reach.
#[test]
fn each_name_that_podssh_offered_or_spoke_is_still_there() {
    #[rustfmt::skip]
    let table: &[(Kind, &[&str], &[&str])] = &[
        (Kind::Ciphers,
            &["chacha20-poly1305@openssh.com", "aes256-gcm@openssh.com", "aes256-ctr", "aes192-ctr", "aes128-ctr"],
            &["aes128-gcm@openssh.com", "aes128-cbc", "aes192-cbc", "aes256-cbc"]),
        (Kind::Macs,
            &["hmac-sha2-512-etm@openssh.com", "hmac-sha2-256-etm@openssh.com", "hmac-sha2-512", "hmac-sha2-256"],
            &["hmac-sha1", "hmac-sha1-etm@openssh.com"]),
        (Kind::Kex,
            &["mlkem768x25519-sha256", "sntrup761x25519-sha512", "sntrup761x25519-sha512@openssh.com",
              "curve25519-sha256", "curve25519-sha256@libssh.org", "diffie-hellman-group-exchange-sha256", "diffie-hellman-group18-sha512",
              "diffie-hellman-group17-sha512", "diffie-hellman-group16-sha512", "diffie-hellman-group15-sha512",
              "diffie-hellman-group14-sha256"],
            &["diffie-hellman-group-exchange-sha1", "diffie-hellman-group1-sha1", "diffie-hellman-group14-sha1",
              "ecdh-sha2-nistp256", "ecdh-sha2-nistp384", "ecdh-sha2-nistp521"]),
        (Kind::HostKey,
            &["ssh-ed25519-cert-v01@openssh.com", "ecdsa-sha2-nistp256-cert-v01@openssh.com",
              "ecdsa-sha2-nistp384-cert-v01@openssh.com", "ecdsa-sha2-nistp521-cert-v01@openssh.com",
              "rsa-sha2-512-cert-v01@openssh.com", "rsa-sha2-256-cert-v01@openssh.com", "ssh-ed25519",
              "ecdsa-sha2-nistp256", "ecdsa-sha2-nistp384", "ecdsa-sha2-nistp521", "rsa-sha2-512",
              "rsa-sha2-256", "ssh-rsa"],
            &[]),
    ];
    for (kind, offered, more) in table {
        assert_eq!(own(*kind), *offered, "{}", kind.keyword());
        let speaks = super::names::spoken(*kind);
        for name in offered.iter().chain(*more) {
            assert!(speaks.iter().any(|n| n == name), "{}: {name} is spoken no more: {speaks:?}", kind.keyword());
        }
    }
}

#[test]
fn a_name_that_podssh_does_not_speak_is_left_out_and_a_list_of_none_is_refused() {
    let a = assemble(Kind::Ciphers, "3des-cbc,aes128-ctr").unwrap();
    assert_eq!((a.names, a.dropped), (vec!["aes128-ctr".to_string()], vec!["3des-cbc".to_string()]));
    for (kind, spec) in [
        (Kind::Ciphers, "3des-cbc"),
        (Kind::Ciphers, "-*"),
        (Kind::Ciphers, "none"),
        (Kind::Macs, "umac-128@openssh.com"),
        (Kind::Kex, "mlkem1024nistp384-sha384"),
        (Kind::Kex, "ext-info-c"),
        (Kind::Pubkey, "ssh-dss-cert-v01@openssh.com"),
        (Kind::Ciphers, ""),
    ] {
        let err = assemble(kind, spec).unwrap_err();
        assert!(err.contains("podssh") || err.contains("names no"), "{spec}: {err}");
    }
    let err = assemble(Kind::Ciphers, "3des-cbc").unwrap_err();
    assert!(err.contains("chacha20-poly1305@openssh.com"), "the refusal names what podssh speaks: {err}");
    // A negated name, outside a list that takes away, as OpenSSH refuses it.
    assert!(assemble(Kind::Macs, "!hmac-sha1").unwrap_err().contains("!hmac-sha1"));
    assert!(!names(Kind::Macs, "-hmac*,!hmac-sha2-256").is_empty());
}

#[test]
fn the_lists_of_keys_name_certificates_and_the_extensions_stay() {
    let host = own(Kind::HostKey);
    let cert = host.iter().position(|n| n == "ssh-ed25519-cert-v01@openssh.com").expect("a certificate");
    let plain = host.iter().position(|n| n == "ssh-ed25519").expect("a plain key");
    assert!(cert < plain, "the certificates first, as OpenSSH lists them: {host:?}");
    assert!(!host.contains(&"ssh-rsa-cert-v01@openssh.com".to_string()), "no certificate of SHA-1 RSA");
    assert!(own(Kind::Kex).iter().all(|n| !n.starts_with("ext-info") && !n.starts_with("kex-strict")));
    let mut chosen = Algorithms::default();
    chosen.set(Kind::Kex, vec!["curve25519-sha256".into()]);
    chosen.set(Kind::Ciphers, vec!["aes128-ctr".into()]);
    chosen.set(Kind::HostKey, vec!["rsa-sha2-512".into(), "ssh-ed25519-cert-v01@openssh.com".into()]);
    let mut preferred = preferred();
    restrict(&mut preferred, &chosen);
    let kex: Vec<&str> = preferred.kex.iter().map(|k| k.as_ref()).collect();
    assert_eq!(kex[0], "curve25519-sha256");
    assert!(kex.contains(&"ext-info-c") && kex.contains(&"kex-strict-c-v00@openssh.com"), "{kex:?}");
    assert_eq!(preferred.cipher.iter().map(|c| c.as_ref()).collect::<Vec<&str>>(), ["aes128-ctr"]);
    assert_eq!(preferred.key.to_vec(), [Algorithm::Rsa { hash: Some(HashAlg::Sha512) }]);
    assert_eq!(apply::certificates(chosen.given(Kind::HostKey).unwrap()), [Algorithm::Ed25519]);
}

#[test]
fn a_key_of_another_algorithm_or_under_the_rsa_floor_is_not_offered() {
    let ed25519 = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("a key").public_key().clone();
    let mut chosen = Algorithms::default();
    assert_eq!(UserKeys::of(&chosen).refuses(&ed25519), None, "podssh's own list takes it");
    chosen.set(Kind::Pubkey, vec!["rsa-sha2-512".into()]);
    let why = UserKeys::of(&chosen).refuses(&ed25519).expect("refused");
    assert!(why.contains("ssh-ed25519") && why.contains("PubkeyAcceptedAlgorithms"), "{why}");
    // The hash of RSA: the server's best when the list takes it, else the list's.
    let keys = UserKeys::of(&chosen);
    assert_eq!(keys.rsa_hash(Some(HashAlg::Sha512), false), Some(HashAlg::Sha512));
    assert_eq!(keys.rsa_hash(Some(HashAlg::Sha256), false), Some(HashAlg::Sha512));
    chosen.set(Kind::Pubkey, vec!["ssh-ed25519".into(), "rsa-sha2-256".into()]);
    assert_eq!(UserKeys::of(&chosen).rsa_hash(Some(HashAlg::Sha512), false), Some(HashAlg::Sha256));
    assert_eq!(UserKeys::of(&Algorithms::default()).rsa_hash(None, false), None, "as before, with no list");
    // OpenSSH's floor holds under a smaller RequiredRSASize.
    chosen.required_rsa_size = Some(512);
    assert_eq!(chosen.rsa_floor(), MIN_RSA);
    chosen.required_rsa_size = Some(4096);
    assert_eq!(chosen.rsa_floor(), 4096);
}

#[test]
fn an_rsa_key_under_required_rsa_size_is_refused() {
    let rsa = crate::rsa_key::generate(2048).expect("an RSA key");
    let public = PrivateKey::from(rsa).public_key().clone();
    let mut chosen = Algorithms { required_rsa_size: Some(4096), ..Algorithms::default() };
    let why = UserKeys::of(&chosen).refuses(&public).expect("refused");
    assert!(why.contains("2048 bits") && why.contains("RequiredRSASize 4096"), "{why}");
    let offered = russh::keys::PublicKeyOrCertificate::from(public.clone());
    let why = HostLimits::of(&chosen).refuses(&offered, Vec::new, "[127.0.0.1]:2222").expect("refused");
    assert!(why.contains("'[127.0.0.1]:2222'") && why.contains("2048 bits"), "{why}");
    chosen.required_rsa_size = Some(2048);
    assert_eq!(UserKeys::of(&chosen).refuses(&public), None);
    assert_eq!(HostLimits::of(&chosen).refuses(&offered, Vec::new, "h"), None);
    // A list with no signature of RSA leaves an RSA key out.
    chosen.set(Kind::Pubkey, vec!["ssh-ed25519".into()]);
    assert!(UserKeys::of(&chosen).refuses(&public).is_some());
}

/// The public key of a new key of `algorithm`.
fn random(algorithm: Algorithm) -> KeyData {
    PrivateKey::random(&mut rand::rng(), algorithm).expect("a key").public_key().key_data().clone()
}

/// A certificate is judged by its own name, as OpenSSH's
/// `key_type_allowed_by_config` judges it: the name of each kind that
/// podssh signs is spoken and in podssh's own list; a list of the plain key
/// alone keeps its certificate back, and a list of the certificate alone
/// takes it and keeps the plain key back.
#[test]
fn a_certificate_is_judged_by_its_own_name() {
    let ca = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("a CA");
    let certify = |data: &KeyData| {
        let mut b = Builder::new([7u8; 16], data.clone(), 0, u64::MAX).expect("a builder");
        b.valid_principal("alice").expect("a principal");
        b.sign(&ca).expect("a certificate")
    };
    let ed = random(Algorithm::Ed25519);
    let p256 = random(Algorithm::Ecdsa { curve: EcdsaCurve::NistP256 });
    let sk = KeyData::from(SkEd25519::new(Ed25519PublicKey([3; 32]), "ssh:"));
    let rsa = PrivateKey::from(crate::rsa_key::generate(2048).expect("an RSA key")).public_key().key_data().clone();
    // The key, the list, and words of the refusal; `None`: offered.
    #[rustfmt::skip]
    let cases: &[(&KeyData, &str, Option<&str>)] = &[
        (&ed, "ssh-ed25519-cert-v01@openssh.com", None),
        (&ed, "ssh-ed25519-cert-v01@openssh.com,rsa-sha2-512", None),
        (&ed, "ssh-ed25519", Some("ssh-ed25519-cert-v01@openssh.com is not in PubkeyAcceptedAlgorithms")),
        (&p256, "ecdsa-sha2-nistp256-cert-v01@openssh.com", None),
        (&p256, "ssh-ed25519-cert-v01@openssh.com", Some("ecdsa-sha2-nistp256-cert-v01@openssh.com is not in")),
        (&sk, "sk-ssh-ed25519-cert-v01@openssh.com", None),
        (&sk, "sk-ssh-ed25519@openssh.com", Some("sk-ssh-ed25519-cert-v01@openssh.com is not in")),
        (&rsa, "rsa-sha2-256-cert-v01@openssh.com", None),
        (&rsa, "ssh-rsa-cert-v01@openssh.com", None),
        (&rsa, "rsa-sha2-512,rsa-sha2-256", Some("names no signature of an RSA certificate")),
    ];
    for (key, list, refused) in cases {
        let cert = certify(key);
        let name = cert.algorithm().to_certificate_type();
        assert_eq!(UserKeys::of(&Algorithms::default()).refuses_certificate(&cert), None, "podssh's own: {name}");
        assert_eq!(names(Kind::Pubkey, &name), std::slice::from_ref(&name), "{name} is spoken");
        let mut chosen = Algorithms::default();
        chosen.set(Kind::Pubkey, names(Kind::Pubkey, list));
        let got = UserKeys::of(&chosen).refuses_certificate(&cert);
        match refused {
            None => assert_eq!(got, None, "{list}: {name}"),
            Some(words) => assert!(got.as_deref().is_some_and(|why| why.contains(words)), "{list}: {got:?}"),
        }
        // A list of certificates alone keeps the plain key back.
        if !list.contains(',') && list.ends_with("-cert-v01@openssh.com") {
            let plain = russh::keys::PublicKey::new((*key).clone(), "");
            assert!(UserKeys::of(&chosen).refuses(&plain).is_some(), "{list}: the plain key");
        }
    }
    // A pattern takes each certificate that podssh signs, OpenSSH's first.
    let certs = names(Kind::Pubkey, "*-cert-v01@openssh.com");
    assert_eq!(certs.len(), 9, "{certs:?}");
    assert_eq!(own(Kind::Pubkey)[..9], certs[..], "the certificates first, as OpenSSH lists them");
    // The hash of an RSA certificate comes from the names of RSA's certificates.
    let mut chosen = Algorithms::default();
    chosen.set(Kind::Pubkey, vec!["rsa-sha2-512".into(), "rsa-sha2-256-cert-v01@openssh.com".into()]);
    let keys = UserKeys::of(&chosen);
    assert_eq!(keys.rsa_hash(Some(HashAlg::Sha512), true), Some(HashAlg::Sha256));
    assert_eq!(keys.rsa_hash(Some(HashAlg::Sha512), false), Some(HashAlg::Sha512));
}
