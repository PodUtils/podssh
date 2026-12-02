//! The rules that a user certificate logs in under (T-1078): its options
//! merged with a `cert-authority` line's, the stricter of each, and its
//! `source-address` against the client's address, which a test over a pipe
//! cannot give; the principals of the account, never the login name; a CA
//! that signed with SHA-1; and a shared shell's name, which no revoked key
//! and no invalid certificate takes (the logins themselves:
//! `crates/podssh-cli/tests/serve_certificates.rs`).

use std::net::IpAddr;

use russh::keys::signature::Signer;
use russh::keys::ssh_key::certificate::{Builder, CertType};
use russh::keys::ssh_key::private::{Ed25519Keypair, PrivateKey, RsaKeypair};
use russh::keys::ssh_key::public::KeyData;
use russh::keys::ssh_key::{HashAlg, Signature};

use crate::server::revoked::Revoked;

use super::*;
use crate::server::authorized::{Admission, Authorized};

const NOW: i64 = 1_800_000_000;

fn ca() -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[7; 32]))
}

fn user() -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[9; 32]))
}

/// A user certificate of [`ca`] for `alice`, valid an hour around [`NOW`],
/// with `critical` options and `extensions`.
fn cert(critical: &[(&str, &str)], extensions: &[&str]) -> Certificate {
    cert_for(&["alice"], critical, extensions)
}

fn cert_for(principals: &[&str], critical: &[(&str, &str)], extensions: &[&str]) -> Certificate {
    let now = NOW as u64;
    let mut b = Builder::new([1u8; 16], user().public_key().key_data().clone(), now - 3600, now + 3600).unwrap();
    b.cert_type(CertType::User).unwrap();
    for principal in principals {
        b.valid_principal(*principal).unwrap();
    }
    for (name, value) in critical {
        b.critical_option(*name, *value).unwrap();
    }
    for name in extensions {
        b.extension(*name, "").unwrap();
    }
    b.sign(&ca()).unwrap()
}

/// The CA as a line of `authorized_keys`, with `options` before it, run
/// by the account `alice`.
fn trusting(options: &str) -> Authorized {
    let mut set = Authorized::new();
    set.set_principals(vec!["alice".into()], "the account that runs serve");
    let line = format!("{options} {}", ca().public_key().to_openssh().unwrap());
    let read = set.add_text(line.trim());
    assert_eq!(read.added, 1, "{line}: {read:?}");
    set
}

fn at(peer: Option<&str>) -> Context {
    Context { peer: peer.map(|p| p.parse::<IpAddr>().unwrap()), now: NOW }
}

fn admitted(set: &Authorized, cert: &Certificate, peer: Option<&str>) -> Result<Rules, String> {
    match set.admit_certificate(cert, &at(peer)) {
        Admission::Admitted(rules) => Ok((*rules).clone()),
        Admission::Refused(why) => Err(why.join("; ")),
        Admission::Unlisted => Err("unlisted".into()),
    }
}

const ALL: &[&str] =
    &["permit-pty", "permit-port-forwarding", "permit-agent-forwarding", "permit-X11-forwarding", "permit-user-rc"];

#[test]
fn a_missing_permit_turns_its_rule_off_and_a_line_s_rule_stays() {
    let open = admitted(&trusting("cert-authority"), &cert(&[], ALL), None).unwrap();
    assert!(!open.no_pty && !open.no_port_forwarding && !open.no_agent_forwarding, "{open:?}");
    assert!(!open.cert_authority && open.principals.is_none(), "a login's rules, not the CA's line");
    assert_eq!(open.expiry, Some(NOW + 3600 - 1), "its end is its expiry");
    let bare = admitted(&trusting("cert-authority"), &cert(&[], &[]), None).unwrap();
    assert!(bare.no_pty && bare.no_port_forwarding && bare.no_x11_forwarding && bare.no_user_rc, "{bare:?}");
    let line = admitted(&trusting("cert-authority,no-pty"), &cert(&[], ALL), None).unwrap();
    assert!(line.no_pty && !line.no_port_forwarding, "the line's no-pty holds: {line:?}");
}

#[test]
fn a_touch_is_waived_only_where_both_say_so() {
    let waived = ["permit-pty", "no-touch-required"];
    let both = admitted(&trusting("cert-authority,no-touch-required"), &cert(&[], &waived), None).unwrap();
    assert!(both.no_touch_required);
    let cert_alone = admitted(&trusting("cert-authority"), &cert(&[], &waived), None).unwrap();
    assert!(!cert_alone.no_touch_required);
    let line_alone = admitted(&trusting("cert-authority,no-touch-required"), &cert(&[], ALL), None).unwrap();
    assert!(!line_alone.no_touch_required);
    // A CA of --trusted-user-ca-keys: the certificate decides alone.
    let mut file = Authorized::new();
    file.set_principals(vec!["alice".into()], "--cert-principals");
    file.trust_cas_from(&ca().public_key().to_openssh().unwrap(), "cas");
    assert!(admitted(&file, &cert(&[], &waived), None).unwrap().no_touch_required);
    let verify = admitted(&file, &cert(&[("verify-required", "")], ALL), None).unwrap();
    assert!(verify.verify_required);
}

#[test]
fn each_critical_option_is_met_or_refuses() {
    let set = trusting("cert-authority");
    let forced = admitted(&set, &cert(&[("force-command", "echo forced")], ALL), None).unwrap();
    assert_eq!(forced.command.as_deref(), Some("echo forced"));
    let same = trusting(r#"cert-authority,command="echo forced""#);
    assert!(admitted(&same, &cert(&[("force-command", "echo forced")], ALL), None).is_ok());
    let other = trusting(r#"cert-authority,command="echo line""#);
    let why = admitted(&other, &cert(&[("force-command", "echo forced")], ALL), None).unwrap_err();
    assert!(why.contains("force-command") && why.contains("echo line"), "{why}");
    let from = cert(&[("source-address", "192.0.2.0/24,2001:db8::1")], ALL);
    for (peer, ok) in [
        (Some("192.0.2.7"), true),
        (Some("2001:db8::1"), true),
        (Some("::ffff:192.0.2.9"), true),
        (Some("198.51.100.1"), false),
        (None, false),
    ] {
        assert_eq!(admitted(&set, &from, peer).is_ok(), ok, "{peer:?}");
    }
    let bad = admitted(&set, &cert(&[("source-address", "192.0.2.0/99")], ALL), Some("192.0.2.1")).unwrap_err();
    assert!(bad.contains("source-address"), "{bad}");
    let unknown = admitted(&set, &cert(&[("no-such-option@example.com", "")], ALL), None).unwrap_err();
    assert!(unknown.contains("critical option") && unknown.contains("no-such-option@example.com"), "{unknown}");
}

#[test]
fn the_key_of_a_cert_authority_line_never_logs_in_as_itself() {
    let set = trusting("cert-authority");
    assert!(matches!(set.admit(ca().public_key(), &at(None)), Admission::Unlisted));
}

/// The principal is the account's (or `--cert-principals`', or the line's
/// `principals=`), never the name that the client logs in as: a certificate
/// of another person is refused, and the one that matched is in the rules.
#[test]
fn the_principal_is_the_account_s_never_the_login_name() {
    let set = trusting("cert-authority");
    assert_eq!(admitted(&set, &cert(&[], ALL), None).unwrap().principal.as_deref(), Some("alice"));
    let bob = admitted(&set, &cert_for(&["bob"], &[], ALL), None).unwrap_err();
    assert!(bob.contains("none of the principals of the account that runs serve"), "{bob}");
    let ops = trusting(r#"cert-authority,principals="ops,deploy""#);
    assert_eq!(admitted(&ops, &cert_for(&["deploy"], &[], ALL), None).unwrap().principal.as_deref(), Some("deploy"));
    let why = admitted(&ops, &cert(&[], ALL), None).unwrap_err();
    assert!(why.contains("the line's principals="), "{why}");
    let mut nobody = trusting("cert-authority");
    nobody.set_principals(Vec::new(), "the account that runs serve");
    assert!(nobody.needs_principals());
    let why = admitted(&nobody, &cert(&[], ALL), None).unwrap_err();
    assert!(why.contains("--cert-principals"), "{why}");
    let mut listed = trusting(r#"cert-authority,principals="ops""#);
    listed.set_principals(Vec::new(), "the account that runs serve");
    assert!(!listed.needs_principals(), "a line's principals= needs no other");
}

/// A CA that signs with RSA and SHA-1 (`ssh-rsa`), as an old CA tool does.
struct Sha1Ca(RsaKeypair);

impl Signer<Signature> for Sha1Ca {
    fn try_sign(&self, message: &[u8]) -> Result<Signature, russh::keys::signature::Error> {
        (&self.0, None::<HashAlg>).try_sign(message)
    }
}

impl From<&Sha1Ca> for KeyData {
    fn from(ca: &Sha1Ca) -> KeyData {
        KeyData::Rsa(ca.0.public().clone())
    }
}

/// A certificate whose CA signed it with SHA-1 is refused, a user's and a
/// host's, as sshd refuses it since 8.2; the same CA's SHA-512 passes.
#[test]
fn a_ca_signature_with_sha1_is_refused() {
    let rsa = Sha1Ca(RsaKeypair::random(&mut rand::rng(), 2048).unwrap());
    let ca_line = russh::keys::PublicKey::new(KeyData::from(&rsa), "").to_openssh().unwrap();
    let mut set = Authorized::new();
    set.set_principals(vec!["alice".into()], "--cert-principals");
    set.trust_cas_from(&ca_line, "cas");
    let now = NOW as u64;
    let builder = |kind: CertType, key: KeyData| {
        let mut b = Builder::new([2u8; 16], key, now - 3600, now + 3600).unwrap();
        b.cert_type(kind).unwrap();
        b.valid_principal("alice").unwrap();
        b
    };
    let sha1 = builder(CertType::User, user().public_key().key_data().clone()).sign(&rsa).unwrap();
    assert_eq!(sha1.signature().algorithm(), russh::keys::Algorithm::Rsa { hash: None });
    let why = admitted(&set, &sha1, None).unwrap_err();
    assert!(why.contains("ssh-rsa") && why.contains("SHA-1"), "{why}");
    let rsa_sha512 = PrivateKey::from(rsa.0.clone());
    let sha512 = builder(CertType::User, user().public_key().key_data().clone()).sign(&rsa_sha512).unwrap();
    assert!(admitted(&set, &sha512, None).is_ok());
    let host = user();
    let host_cert = builder(CertType::Host, host.public_key().key_data().clone()).sign(&rsa).unwrap();
    let text = host_cert.to_openssh().unwrap();
    let why = crate::server::host_certificate(&text, host.public_key(), now).unwrap_err();
    assert!(why.contains("ssh-rsa"), "{why}");
}

/// A shared shell's name takes any key, but no revoked key and no
/// certificate that is not valid now, whoever its CA is.
#[test]
fn a_shared_shell_s_name_takes_no_revoked_key_and_no_invalid_certificate() {
    let mut set = trusting("cert-authority");
    let (key, good) = (user(), cert(&[], ALL));
    assert_eq!(set.share_refusal(key.public_key(), None, &at(None)), None);
    assert_eq!(set.share_refusal(key.public_key(), Some(&good), &at(None)), None);
    let late = Context { peer: None, now: NOW + 7200 };
    let why = set.share_refusal(key.public_key(), Some(&good), &late).expect("expired");
    assert!(why.contains("has expired"), "{why}");
    set.set_revoked(Revoked::parse(&key.public_key().to_openssh().unwrap(), "revoked").unwrap());
    assert!(set.share_refusal(key.public_key(), None, &at(None)).is_some_and(|w| w.contains("revoked keys")));
    assert!(set.share_refusal(key.public_key(), Some(&good), &at(None)).is_some());
}
