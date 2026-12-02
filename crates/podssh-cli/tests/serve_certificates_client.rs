//! `podssh ssh` offers a user certificate (T-1100), against `podssh serve`'s
//! checks of one (T-1078), in a server of this process on the loopback that
//! trusts a CA. A table of cases: the certificate in `KEY-cert.pub` beside
//! `-i KEY` logs in, and serve's line names its ID and the principal taken;
//! an expired one is said in one line and not offered, and the plain key
//! goes on; one of `CertificateFile` logs in, and the one beside the key is
//! not read then, as OpenSSH's client reads it only with no
//! `CertificateFile`; one of `CertificateFile` whose key no key holds is said
//! when the keys run out. Unix's, as serve is.

#![cfg(unix)]

mod serve_kit;

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use podssh_ssh::keygen::{self, KeyKind};
use podssh_ssh::russh::keys::ssh_key::certificate::{Builder, CertType};
use podssh_ssh::russh::keys::ssh_key::private::Ed25519Keypair;
use podssh_ssh::russh::keys::ssh_key::public::KeyData;
use podssh_ssh::russh::keys::{Certificate, PrivateKey};
use podssh_ssh::server::{self, Authorized, Say, Settings};
use serve_kit::{finish, podssh_env, scratch, BIN};

/// The account that the server runs as, by the name that its CA's
/// certificates name.
const ACCOUNT: &str = "deploy";

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

/// A CA of the test, the same for each `seed`.
fn ca(seed: u8) -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]))
}

/// A user certificate of `key` for the account, valid over `window`
/// (seconds from now), with OpenSSH's extensions, signed by `ca`.
fn certificate(key: &KeyData, window: (i64, i64), ca: &PrivateKey) -> Certificate {
    let at = |offset: i64| now().saturating_add_signed(offset);
    let mut b = Builder::new([5u8; 16], key.clone(), at(window.0), at(window.1)).unwrap();
    b.serial(77).unwrap();
    b.key_id("alice-laptop").unwrap();
    b.cert_type(CertType::User).unwrap();
    b.valid_principal(ACCOUNT).unwrap();
    for name in ["permit-X11-forwarding", "permit-agent-forwarding", "permit-port-forwarding", "permit-pty"] {
        b.extension(name, "").unwrap();
    }
    b.sign(ca).unwrap()
}

/// A server on the loopback in a runtime of its own: it trusts the CA of
/// `ca_line` for the account, and also the plain key `plain` if given; its
/// lines go to `heard`.
fn serve(ca_line: String, plain: Option<KeyData>, heard: Arc<Mutex<Vec<String>>>) -> (tokio::runtime::Runtime, u16) {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let host = keygen::generate(KeyKind::Ed25519, "host").unwrap();
    let port = runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let mut set = Authorized::new();
                set.set_principals(vec![ACCOUNT.to_string()], "the account that runs serve");
                assert_eq!(set.trust_cas_from(&ca_line, "cas").added, 1);
                if let Some(key) = &plain {
                    set.add(key.clone());
                }
                let sink = heard.clone();
                let say = Say(Arc::new(move |line: &str| sink.lock().unwrap().push(line.to_string())));
                let settings = Settings { say: Some(say), ..Settings::default() };
                tokio::spawn(server::serve_with(stream, host.clone(), Arc::new(set), Arc::new(settings)));
            }
        });
        port
    });
    (runtime, port)
}

/// `podssh ssh --direct` to the loopback's `port` as alice with `-i id` and
/// `options`, a new host key taken: its exit code and stderr.
fn podssh_ssh_to(home: &Path, port: u16, id: &Path, options: &[String]) -> (Option<i32>, String) {
    let mut cmd = Command::new(BIN);
    cmd.args(["ssh", "--direct", "-p", &port.to_string(), "-o", "BatchMode=yes", "-o", "IdentitiesOnly=yes"]);
    cmd.args(["-o", "StrictHostKeyChecking=accept-new", "-o"]);
    cmd.arg(format!("UserKnownHostsFile={}", home.join(format!("known_hosts_{port}")).display()));
    cmd.args(options).arg("-i").arg(id).args(["alice@127.0.0.1", "true"]);
    cmd.env("PODSSH_SSH_CONFIG", "none").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    for name in ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"] {
        cmd.env_remove(name);
    }
    podssh_env(&mut cmd, home);
    finish(cmd)
}

/// Which certificate goes where in a case.
#[derive(Clone, Copy, PartialEq)]
enum Cert {
    None,
    Valid,
    Expired,
    /// A valid certificate of another key than the key file's.
    Other,
}

struct Case {
    name: &'static str,
    /// The certificate in `id-cert.pub`, beside the key file.
    beside: Cert,
    /// The certificate of `-o CertificateFile=`.
    listed: Cert,
    /// The server also takes the plain key.
    plain: bool,
    /// The exit code of podssh ssh.
    code: i32,
    /// Whether serve's line names the certificate that logged in.
    by_certificate: bool,
    /// Words of podssh ssh's stderr, and words that it must not hold.
    said: &'static [&'static str],
    unsaid: &'static [&'static str],
}

#[rustfmt::skip]
const CASES: &[Case] = &[
    Case { name: "the certificate beside -i KEY logs in", beside: Cert::Valid, listed: Cert::None, plain: false,
           code: 0, by_certificate: true, said: &[], unsaid: &["did not offer"] },
    Case { name: "an expired one is said, and the plain key goes on", beside: Cert::Expired, listed: Cert::None,
           plain: true, code: 0, by_certificate: false,
           said: &["did not offer the certificate", "id-cert.pub (certificate ID \"alice-laptop\", serial 77): it \
                    expired at"],
           unsaid: &[] },
    Case { name: "an expired one and a server of the CA alone", beside: Cert::Expired, listed: Cert::None,
           plain: false, code: 255, by_certificate: false, said: &["it expired at", "Permission denied"], unsaid: &[] },
    Case { name: "a CertificateFile logs in, and the one beside is not read", beside: Cert::Expired,
           listed: Cert::Valid, plain: false, code: 0, by_certificate: true, said: &[], unsaid: &["expired"] },
    Case { name: "a CertificateFile of no key here is said", beside: Cert::None, listed: Cert::Other, plain: false,
           code: 255, by_certificate: false,
           said: &["listed-cert.pub (certificate ID \"alice-laptop\", serial 77): no key file or agent key here \
                    holds its key"],
           unsaid: &[] },
];

/// Each case of [`CASES`], against a new server with its own trust.
#[test]
fn podssh_ssh_offers_the_user_certificate_of_its_key_before_the_key() {
    let dir = scratch("client-certificates");
    let home = dir.0.clone();
    let id = home.join("id");
    serve_kit::keygen(&home, &id);
    let login = podssh_ssh::russh::keys::load_secret_key(&id, None).expect("the key reads");
    let other = keygen::generate(KeyKind::Ed25519, "other").unwrap();
    let ours = ca(8);
    let ca_line = ours.public_key().to_openssh().unwrap();
    let text = |which: Cert| -> Option<String> {
        let key = login.public_key().key_data();
        let cert = match which {
            Cert::None => return None,
            Cert::Valid => certificate(key, (-600, 3600), &ours),
            Cert::Expired => certificate(key, (-7200, -3600), &ours),
            Cert::Other => certificate(other.public_key().key_data(), (-600, 3600), &ours),
        };
        Some(cert.to_openssh().unwrap())
    };
    for case in CASES {
        let beside = home.join("id-cert.pub");
        let listed = home.join("listed-cert.pub");
        let _ = std::fs::remove_file(&beside);
        let _ = std::fs::remove_file(&listed);
        if let Some(line) = text(case.beside) {
            std::fs::write(&beside, line).unwrap();
        }
        let mut options = Vec::new();
        if let Some(line) = text(case.listed) {
            std::fs::write(&listed, line).unwrap();
            options = vec!["-o".to_string(), format!("CertificateFile={}", listed.display())];
        }
        let heard = Arc::new(Mutex::new(Vec::new()));
        let plain = case.plain.then(|| login.public_key().key_data().clone());
        let (_runtime, port) = serve(ca_line.clone(), plain, heard.clone());
        let (code, err) = podssh_ssh_to(&home, port, &id, &options);
        let lines = heard.lock().unwrap().join("\n");
        assert_eq!(code, Some(case.code), "{}: {err}\nserve: {lines}", case.name);
        let taken = "(certificate ID \"alice-laptop\", serial 77, CA SHA256:";
        let by_certificate = lines.contains(taken) && lines.contains(&format!("principal \"{ACCOUNT}\" is taken"));
        assert_eq!(by_certificate, case.by_certificate, "{}: serve: {lines}", case.name);
        for words in case.said {
            assert!(err.contains(*words), "{}: {words}: {err}", case.name);
        }
        for words in case.unsaid {
            assert!(!err.contains(*words), "{}: {words}: {err}", case.name);
        }
    }
}
