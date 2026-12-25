//! SSH certificates in `podssh serve` (T-1078, GitHub #372). A table of user
//! certificates against the server in the process, with russh's client over
//! a pipe: each kind of certificate (valid, expired, not yet valid, inside
//! the skew, another person's principal also when the client logs in under
//! that name, none, `--cert-principals`, a `principals=` of the line, no
//! account name, a wrong CA, a CA's SHA-1, an unknown critical option, a
//! source address on a pipe, a revoked serial, key and CA, a host's) logs in
//! or is refused, and serve's line names why with the certificate's ID and
//! serial. The principal is the account's, never the login name: serve
//! logs each login in as the one account that runs it. A forced command of the
//! certificate runs in place of the client's; the key of a `cert-authority`
//! line never logs in as itself. The host certificate: serve offers it, and
//! `podssh ssh` takes it under a `@cert-authority` line with no prompt, and
//! refuses one for another name or an expired one (255). The start: each
//! file that cannot be used refuses it (78), named; a gateway refuses the
//! flags (64). Against OpenSSH: `serve_certificates_openssh.rs`. Unix's, as
//! serve is.

#![cfg(unix)]

mod serve_kit;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use podssh_ssh::keygen::{self, KeyKind};
use podssh_ssh::russh::keys::signature::Signer;
use podssh_ssh::russh::keys::ssh_key::certificate::{Builder, CertType};
use podssh_ssh::russh::keys::ssh_key::private::{Ed25519Keypair, RsaKeypair};
use podssh_ssh::russh::keys::ssh_key::public::KeyData;
use podssh_ssh::russh::keys::ssh_key::{HashAlg, Signature};
use podssh_ssh::russh::keys::{Certificate, PrivateKey, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate};
use podssh_ssh::russh::{self, client, ChannelMsg};
use podssh_ssh::server::revoked::Revoked;
use podssh_ssh::server::{self, Authorized, Say, Settings};
use serve_kit::{finish, podssh_env, scratch, BIN};

/// A bound on each wait.
const LIMIT: Duration = Duration::from_secs(30);

/// The serial of each certificate of the tests.
const SERIAL: u64 = 77;

/// The account that the tests' server runs as, by its name.
const ACCOUNT: &str = "deploy";

/// A CA that signs with RSA and SHA-1 (`ssh-rsa`), as an old CA tool does.
struct Sha1Ca(RsaKeypair);

impl Signer<Signature> for Sha1Ca {
    fn try_sign(&self, message: &[u8]) -> Result<Signature, podssh_ssh::russh::keys::signature::Error> {
        (&self.0, None::<HashAlg>).try_sign(message)
    }
}

impl From<&Sha1Ca> for KeyData {
    fn from(ca: &Sha1Ca) -> KeyData {
        KeyData::Rsa(ca.0.public().clone())
    }
}

/// The extensions that OpenSSH's ssh-keygen gives a user certificate.
const PERMITS: &[&str] =
    &["permit-X11-forwarding", "permit-agent-forwarding", "permit-port-forwarding", "permit-pty", "permit-user-rc"];

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

/// A CA of the test, the same for each `seed`.
fn ca(seed: u8) -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]))
}

/// A certificate of `key` to be signed, as `kind`, for `principals` (none:
/// each), valid over `window`, seconds from now; a user certificate has
/// OpenSSH's extensions. A case adds its critical options, then signs.
fn builder(key: &KeyData, kind: CertType, principals: &[&str], window: (i64, i64)) -> Builder {
    let at = |offset: i64| now().saturating_add_signed(offset);
    let mut b = Builder::new([5u8; 16], key.clone(), at(window.0), at(window.1)).unwrap();
    b.serial(SERIAL).unwrap();
    b.key_id("alice-laptop").unwrap();
    b.cert_type(kind).unwrap();
    if principals.is_empty() {
        b.all_principals_valid().unwrap();
    }
    for principal in principals {
        b.valid_principal(*principal).unwrap();
    }
    if kind == CertType::User {
        for name in PERMITS {
            b.extension(*name, "").unwrap();
        }
    }
    b
}

/// A client that takes any host key: the user's certificate is the test.
struct Trusting;

impl client::Handler for Trusting {
    type Error = russh::Error;

    async fn check_server_key(&mut self, _key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

/// A new server over a pipe that trusts by `set`, and a login as `user`
/// with `key` and its certificate `cert`: whether it logged in, serve's
/// lines, and the connection.
async fn log_in(
    set: Authorized,
    user: &str,
    key: PrivateKey,
    cert: Certificate,
) -> (bool, String, client::Handle<Trusting>) {
    let heard = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = heard.clone();
    let say = Say(Arc::new(move |line: &str| sink.lock().unwrap().push(line.to_string())));
    let settings = Settings { say: Some(say), ..Settings::default() };
    let (near, far) = tokio::io::duplex(1 << 16);
    let host = keygen::generate(KeyKind::Ed25519, "host").unwrap();
    tokio::spawn(server::serve_with(far, host, Arc::new(set), Arc::new(settings)));
    let config = Arc::new(client::Config::default());
    let mut handle = client::connect_stream(config, near, Trusting).await.expect("the handshake");
    let answer = handle
        .authenticate_openssh_cert(user, PrivateKeyWithHashAlg::new(Arc::new(key), None), cert)
        .await
        .expect("an answer");
    let said = heard.lock().unwrap().join("\n");
    (answer.success(), said, handle)
}

/// How a case's server trusts the CA.
#[derive(Clone, Copy)]
enum Trust {
    /// A line of `--trusted-user-ca-keys`.
    File,
    /// A line of `authorized_keys` with these options.
    Line(&'static str),
}

/// What a case's revoked list holds.
#[derive(Clone, Copy, PartialEq)]
enum Revoke {
    Nothing,
    Serial,
    Key,
    Ca,
}

struct Case {
    name: &'static str,
    trust: Trust,
    /// Signed by another CA than the one that the server trusts.
    other_ca: bool,
    /// Signed by a trusted RSA CA with SHA-1.
    sha1: bool,
    kind: CertType,
    principals: &'static [&'static str],
    /// The login name that the client asks for: it grants nothing.
    user: &'static str,
    /// The server's principals where no `principals=` names them: the
    /// account's name, or `--cert-principals`; none with neither.
    accepted: &'static [&'static str],
    window: (i64, i64),
    critical: &'static [(&'static str, &'static str)],
    revoke: Revoke,
    /// None: it logs in; else the words of serve's line.
    refused: Option<&'static str>,
}

const fn case(name: &'static str, refused: Option<&'static str>) -> Case {
    Case {
        name,
        trust: Trust::File,
        other_ca: false,
        sha1: false,
        kind: CertType::User,
        principals: &[ACCOUNT],
        user: "anyone",
        accepted: &[ACCOUNT],
        window: (-600, 3600),
        critical: &[],
        revoke: Revoke::Nothing,
        refused,
    }
}

#[rustfmt::skip]
const CASES: &[Case] = &[
    case("valid, by --trusted-user-ca-keys", None),
    Case { trust: Trust::Line("cert-authority"), ..case("valid, by a cert-authority line", None) },
    Case { trust: Trust::Line(r#"cert-authority,principals="ops""#), principals: &["ops"],
           ..case("a principal of the line's principals=", None) },
    Case { trust: Trust::Line(r#"cert-authority,principals="ops""#),
           ..case("a principal that the line's principals= lacks", Some("none of the principals of the line's")) },
    Case { principals: &["ops"], accepted: &["ops", ACCOUNT],
           ..case("a principal of --cert-principals", None) },
    Case { accepted: &[], ..case("no name of the account, and no --cert-principals", Some("--cert-principals")) },
    Case { principals: &["bob"], user: "bob",
           ..case("another person's certificate, logged in under that person's name",
                  Some("none of the principals of the account that runs serve")) },
    Case { trust: Trust::Line("cert-authority"), principals: &["bob"], user: "bob",
           ..case("the same under a cert-authority line", Some("none of the principals of the account")) },
    Case { sha1: true, ..case("a CA's signature with SHA-1", Some("ssh-rsa")) },
    Case { window: (30, 3600), ..case("a start inside the skew", None) },
    Case { window: (-7200, -3600), ..case("expired", Some("has expired")) },
    Case { window: (3600, 7200), ..case("not valid yet", Some("not valid yet")) },
    Case { principals: &["bob"], ..case("a wrong principal", Some("none of the principals")) },
    Case { principals: &[], ..case("no principal", Some("names no principal")) },
    Case { other_ca: true, ..case("a CA that serve does not trust", Some("does not trust")) },
    Case { critical: &[("no-such-option@example.com", "")], ..case("an unknown critical option", Some("critical option")) },
    Case { critical: &[("source-address", "192.0.2.0/24")], ..case("a source address on a pipe", Some("knows no address")) },
    Case { revoke: Revoke::Serial, ..case("a revoked serial", Some("serial 77 is in the revoked keys")) },
    Case { revoke: Revoke::Key, ..case("a revoked key", Some("the key is in the revoked keys")) },
    Case { revoke: Revoke::Ca, ..case("a revoked CA", Some("its CA is in the revoked keys")) },
    Case { kind: CertType::Host, ..case("a host certificate", Some("not a user certificate")) },
];

/// The server's set for `case`: the CA of `ca_line` trusted as it says,
/// its principals, its revoked list.
fn set_for(case: &Case, ca_line: &str, key: &PrivateKey) -> Authorized {
    let mut set = Authorized::new();
    let accepted = case.accepted.iter().map(|p| p.to_string()).collect();
    set.set_principals(accepted, "the account that runs serve");
    match case.trust {
        Trust::File => assert_eq!(set.trust_cas_from(ca_line, "cas").added, 1),
        Trust::Line(options) => assert_eq!(set.add_text(&format!("{options} {ca_line}")).added, 1),
    }
    let revoked = match case.revoke {
        Revoke::Nothing => None,
        Revoke::Serial => Some(format!("serial: {SERIAL}")),
        Revoke::Key => Some(key.public_key().to_openssh().unwrap()),
        Revoke::Ca => Some(format!("key: {ca_line}")),
    };
    if let Some(text) = revoked {
        set.set_revoked(Revoked::parse(&text, "revoked").unwrap());
    }
    set
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_kind_of_user_certificate_logs_in_or_is_refused_with_its_reason() {
    let (ours, other) = (ca(3), ca(4));
    // Of 2048 bits: ssh-key verifies no shorter key.
    let rsa = Sha1Ca(RsaKeypair::random(&mut rand::rng(), 2048).unwrap());
    let ca_line = ours.public_key().to_openssh().unwrap();
    let rsa_line = PublicKey::new(KeyData::from(&rsa), "").to_openssh().unwrap();
    for case in CASES {
        let key = keygen::generate(KeyKind::Ed25519, "alice").unwrap();
        let signer = if case.other_ca { &other } else { &ours };
        let mut unsigned = builder(key.public_key().key_data(), case.kind, case.principals, case.window);
        for (name, value) in case.critical {
            unsigned.critical_option(*name, *value).unwrap();
        }
        let (cert, trusted) = match case.sha1 {
            true => (unsigned.sign(&rsa).unwrap(), &rsa_line),
            false => (unsigned.sign(signer).unwrap(), &ca_line),
        };
        let set = set_for(case, trusted, &key);
        let login = log_in(set, case.user, key, cert);
        let (ok, said, _handle) = tokio::time::timeout(LIMIT, login).await.expect("in time");
        match case.refused {
            None => assert!(ok, "{}: refused: {said}", case.name),
            Some(words) => {
                assert!(!ok, "{}: logged in", case.name);
                assert!(said.contains(words), "{}: {said}", case.name);
                assert!(said.contains("certificate ID \"alice-laptop\", serial 77"), "{}: {said}", case.name);
            }
        }
    }
}

/// A certificate's force-command runs in place of the command that the
/// client asks for, which goes in SSH_ORIGINAL_COMMAND, as sshd runs it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_certificate_s_forced_command_runs_in_place_of_the_client_s() {
    let ours = ca(3);
    let key = keygen::generate(KeyKind::Ed25519, "alice").unwrap();
    let mut unsigned = builder(key.public_key().key_data(), CertType::User, &[ACCOUNT], (-600, 3600));
    unsigned.critical_option("force-command", "echo forced \"$SSH_ORIGINAL_COMMAND\"").unwrap();
    let cert = unsigned.sign(&ours).unwrap();
    let set = set_for(&case("forced", None), &ours.public_key().to_openssh().unwrap(), &key);
    let (ok, said, handle) = tokio::time::timeout(LIMIT, log_in(set, "alice", key, cert)).await.expect("in time");
    assert!(ok, "{said}");
    let mut channel = handle.channel_open_session().await.expect("a session");
    channel.exec(true, "echo asked").await.expect("sent");
    let mut out = Vec::new();
    tokio::time::timeout(LIMIT, async {
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::Data { data } => out.extend_from_slice(&data),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
    })
    .await
    .expect("the channel closes in time");
    assert_eq!(String::from_utf8_lossy(&out), "forced echo asked\n");
}

/// The key of a `cert-authority` line is a CA: it signs certificates, and
/// never logs in as a plain key.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_key_of_a_cert_authority_line_never_logs_in_as_itself() {
    let ours = ca(3);
    let mut set = Authorized::new();
    assert_eq!(set.add_text(&format!("cert-authority {}", ours.public_key().to_openssh().unwrap())).added, 1);
    let (near, far) = tokio::io::duplex(1 << 16);
    let host = keygen::generate(KeyKind::Ed25519, "host").unwrap();
    tokio::spawn(server::serve_with(far, host, Arc::new(set), Arc::new(Settings::default())));
    let config = Arc::new(client::Config::default());
    let mut handle = client::connect_stream(config, near, Trusting).await.expect("the handshake");
    let login = PrivateKeyWithHashAlg::new(Arc::new(ours), None);
    let answer = tokio::time::timeout(LIMIT, handle.authenticate_publickey("alice", login)).await.expect("in time");
    assert!(!answer.expect("an answer").success(), "the CA's key logged in as a plain key");
}

/// A server on the loopback in a runtime of its own, offering `cert` with
/// its host key `host`, for the user key `login`.
fn serve_on_loopback(host: PrivateKey, cert: Certificate, login: KeyData) -> (tokio::runtime::Runtime, u16) {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let port = runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let mut set = Authorized::new();
                set.add(login.clone());
                let settings = Settings { host_certificate: Some(cert.clone()), ..Settings::default() };
                tokio::spawn(server::serve_with(stream, host.clone(), Arc::new(set), Arc::new(settings)));
            }
        });
        port
    });
    (runtime, port)
}

/// `podssh keygen`'s throwaway Ed25519 key at `path`, read back.
fn made_key(home: &Path, path: &Path) -> PrivateKey {
    serve_kit::keygen(home, path);
    podssh_ssh::russh::keys::load_secret_key(path, None).expect("the key reads")
}

/// `podssh ssh --direct` to the loopback's `port` as alice with `id`,
/// strict, with `known` alone as known_hosts: its exit code and stderr.
fn podssh_ssh_to(home: &Path, port: u16, id: &Path, known: &Path) -> (Option<i32>, String) {
    let mut cmd = Command::new(BIN);
    cmd.args(["ssh", "--direct", "-p", &port.to_string(), "-o", "BatchMode=yes", "-o", "IdentitiesOnly=yes"]);
    cmd.args(["-o", "StrictHostKeyChecking=yes"]).arg("-o").arg(format!("UserKnownHostsFile={}", known.display()));
    cmd.arg("-i").arg(id).args(["alice@127.0.0.1", "true"]);
    cmd.env("PODSSH_SSH_CONFIG", "none").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    for name in ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"] {
        cmd.env_remove(name);
    }
    podssh_env(&mut cmd, home);
    finish(cmd)
}

/// serve offers its host certificate, and podssh ssh takes one of a CA of
/// a `@cert-authority` line for the host with no prompt and records
/// nothing; one for another name, and an expired one, are refused (255).
#[test]
fn podssh_ssh_takes_serve_s_host_certificate_from_a_known_ca_and_refuses_a_wrong_one() {
    let dir = scratch("certificates-host");
    let home = dir.0.clone();
    let id = home.join("id");
    let login = made_key(&home, &id);
    let ours = ca(5);
    let host = keygen::generate(KeyKind::Ed25519, "host").unwrap();
    // The case's name, the certificate's principal, its window in seconds
    // from now, and the refusal's words, if refused.
    type Case<'a> = (&'a str, &'a str, (i64, i64), Option<&'a str>);
    let cases: [Case; 3] = [
        ("valid for the host", "127.0.0.1", (-600, 3600), None),
        ("another name", "other.example", (-600, 3600), Some("names other.example, not 127.0.0.1")),
        ("expired", "127.0.0.1", (-7200, -3600), Some("has expired")),
    ];
    for (name, principal, window, refused) in cases {
        let cert = builder(host.public_key().key_data(), CertType::Host, &[principal], window).sign(&ours).unwrap();
        let (_runtime, port) = serve_on_loopback(host.clone(), cert, login.public_key().key_data().clone());
        let known = home.join(format!("known_hosts_{port}"));
        let line = format!("@cert-authority [127.0.0.1]:{port} {}\n", ours.public_key().to_openssh().unwrap());
        std::fs::write(&known, &line).unwrap();
        let (code, err) = podssh_ssh_to(&home, port, &id, &known);
        match refused {
            None => {
                assert_eq!(code, Some(0), "{name}: {err}");
                assert_eq!(std::fs::read_to_string(&known).unwrap(), line, "{name}: nothing is recorded: {err}");
            }
            Some(words) => {
                assert_eq!(code, Some(255), "{name}: {err}");
                assert!(err.contains(words), "{name}: {err}");
            }
        }
    }
}

/// `podssh serve --stdio` with `flags` after its host key and its key file,
/// on a null input: its exit code and stderr.
fn serve_start(home: &Path, flags: &[&str]) -> (Option<i32>, String) {
    let mut cmd = Command::new(BIN);
    cmd.args(["serve", "--stdio", "--host-key"]).arg(home.join("host_key"));
    cmd.arg("--authorized-keys").arg(home.join("id.pub")).args(flags);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    podssh_env(&mut cmd, home);
    finish(cmd)
}

/// Each file of the certificates that cannot be used refuses the start
/// with 78 and its reason; a host certificate that can is said; a gateway
/// refuses the flags of user certificates (64).
#[test]
fn each_certificate_file_that_cannot_be_used_refuses_the_start() {
    let dir = scratch("certificates-start");
    let home = dir.0.clone();
    let host = made_key(&home, &home.join("host_key"));
    serve_kit::keygen(&home, &home.join("id"));
    let ours = ca(6);
    let write = |name: &str, text: &[u8]| {
        let path = home.join(name);
        std::fs::write(&path, text).unwrap();
        // Public files, as serve reads them: no other may write one.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        path.display().to_string()
    };
    let host_cert = |kind: CertType, key: &KeyData, window: (i64, i64)| {
        let cert = builder(key, kind, &["box"], window).sign(&ours).unwrap();
        cert.to_openssh().unwrap().into_bytes()
    };
    let other = keygen::generate(KeyKind::Ed25519, "other").unwrap();
    let hk = host.public_key().key_data();
    let valid = write("valid-cert.pub", &host_cert(CertType::Host, hk, (-600, 3600)));
    let user = write("user-cert.pub", &host_cert(CertType::User, hk, (-600, 3600)));
    let others = write("other-cert.pub", &host_cert(CertType::Host, other.public_key().key_data(), (-600, 3600)));
    let expired = write("expired-cert.pub", &host_cert(CertType::Host, hk, (-7200, -3600)));
    let public = write("public.pub", ours.public_key().to_openssh().unwrap().as_bytes());
    // A KRL cut short in its header (T-1101): refused whole, named.
    let krl = write("revoked.krl", b"SSHKRL\n\0\x00\x00\x00\x01\xff\xfe\xfd");
    let no_ca = write("no-ca", b"# no CA yet\n");
    let bad_list = write("revoked.txt", b"serial: 9-1\n");
    let cases: [(&[&str], i32, &str); 8] = [
        (&["--host-certificate", user.as_str()], 78, "a user certificate, not a host certificate"),
        (&["--host-certificate", others.as_str()], 78, "not of the host key"),
        (&["--host-certificate", expired.as_str()], 78, "the certificate expired at"),
        (&["--host-certificate", public.as_str()], 78, "a public key, not a certificate"),
        (&["--revoked-keys", krl.as_str()], 78, "the KRL's header ends early"),
        (&["--trusted-user-ca-keys", no_ca.as_str()], 78, "no CA's public key"),
        (&["--revoked-keys", bad_list.as_str()], 78, "line 1: serial: 9-1"),
        (&["--trusted-user-ca-keys", public.as_str(), "--cert-principals", "deploy,,ops"], 64, "--cert-principals"),
    ];
    for (flags, want, words) in cases {
        let (code, err) = serve_start(&home, flags);
        assert_eq!(code, Some(want), "{flags:?}: {err}");
        assert!(err.contains(words), "{flags:?}: {err}");
    }
    let (_, err) = serve_start(&home, &["--host-certificate", valid.as_str()]);
    assert!(err.contains("host certificate of the CA SHA256:") && err.contains("\"box\""), "{err}");
    let routes = write("routes", b"");
    let mut cmd = Command::new(BIN);
    cmd.args(["serve", "--stdio", "--gateway", routes.as_str(), "--trusted-user-ca-keys", public.as_str()]);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    podssh_env(&mut cmd, &home);
    let (code, err) = finish(cmd);
    assert_eq!(code, Some(64), "{err}");
    assert!(err.contains("--gateway and --trusted-user-ca-keys"), "{err}");
}
