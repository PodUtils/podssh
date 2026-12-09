//! `podssh agent remove FILE` takes a certificate out with its key, as
//! `ssh-add -d FILE` does (T-1197). The agent is podssh's, on a socket of
//! the test; the certificate goes in as `ssh-add` sends one, as podssh's
//! `add` sends the key alone. Unix only: the test speaks to the socket.
#![cfg(unix)]

mod cleanup;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use russh::keys::ssh_key::{Certificate, Encode, PrivateKey};

const LIMIT: Duration = Duration::from_secs(30);

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-agent-{name}-{}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir
}

fn podssh(home: &Path, sock: Option<&str>, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.args(args).env("HOME", home).env("USERPROFILE", home).env("PODSSH_SSH_CONFIG", "none").env("TMPDIR", home);
    for name in ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_ASKPASS"] {
        cmd.env_remove(name);
    }
    cmd.env_remove("PODSSH_LISTEN").env_remove("XDG_RUNTIME_DIR");
    match sock {
        Some(sock) => cmd.env("SSH_AUTH_SOCK", sock),
        None => cmd.env_remove("SSH_AUTH_SOCK"),
    };
    cmd
}

fn ran(mut cmd: Command) -> Output {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let deadline = Instant::now() + LIMIT;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("{cmd:?} did not end within {LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn agent(home: &Path) -> (Running, String) {
    let mut child = podssh(home, None, &["agent"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let first = lines.next().expect("a line").expect("the line of SSH_AUTH_SOCK");
    let sock = first
        .strip_prefix("SSH_AUTH_SOCK=")
        .and_then(|rest| rest.split_once(';'))
        .map(|(sock, _)| sock.to_string())
        .unwrap_or_else(|| panic!("not the line of SSH_AUTH_SOCK: {first}"));
    std::thread::spawn(move || for _ in lines {});
    (Running(child), sock)
}

fn put_string(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u32).to_be_bytes());
    out.extend_from_slice(value);
}

/// `key` with `cert`, to the agent, as `ssh-add` sends an Ed25519
/// certificate: the blob, then the private fields without the type's name.
fn add_certified(sock: &str, key: &PrivateKey, cert: &Certificate) {
    let mut plain = Vec::new();
    key.key_data().encode(&mut plain).unwrap();
    let name = u32::from_be_bytes(plain[..4].try_into().unwrap()) as usize;
    let mut body = vec![17u8];
    put_string(&mut body, cert.algorithm().to_certificate_type().as_bytes());
    put_string(&mut body, &cert.to_bytes().unwrap());
    body.extend_from_slice(&plain[4 + name..]);
    put_string(&mut body, b"cert-test");
    let mut stream = UnixStream::connect(sock).unwrap();
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    stream.write_all(&(body.len() as u32).to_be_bytes()).unwrap();
    stream.write_all(&body).unwrap();
    let mut answer = [0u8; 5];
    stream.read_exact(&mut answer).unwrap();
    assert_eq!(answer[4], 6, "the agent refused the certificate");
}

/// A key `user`, certified by a CA, and the agent that holds the key
/// (`with_cert`: its certificate too).
fn setup(name: &str, with_cert: bool) -> (PathBuf, Running, String, PathBuf) {
    let home = scratch(name);
    let (ca, user) = (home.join("ca"), home.join("user"));
    for path in [&ca, &user] {
        let made = Command::new(env!("CARGO_BIN_EXE_podssh"))
            .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(path)
            .status()
            .unwrap();
        assert!(made.success());
    }
    let public = format!("{}.pub", user.display());
    let certified = ran(podssh(&home, None, &["keygen", "-q", "-s", ca.to_str().unwrap(), "-I", "id", "-n", "a", &public]));
    assert_eq!(certified.status.code(), Some(0), "{}", String::from_utf8_lossy(&certified.stderr));
    let (running, sock) = agent(&home);
    let added = ran(podssh(&home, Some(&sock), &["agent", "add", user.to_str().unwrap()]));
    assert_eq!(added.status.code(), Some(0), "{}", String::from_utf8_lossy(&added.stderr));
    if with_cert {
        let key = PrivateKey::read_openssh_file(&user).unwrap();
        let cert = Certificate::read_file(home.join("user-cert.pub")).unwrap();
        add_certified(&sock, &key, &cert);
    }
    (home, running, sock, user)
}

fn listed(home: &Path, sock: &str) -> (Option<i32>, String) {
    let out = ran(podssh(home, Some(sock), &["agent", "list"]));
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn remove_takes_the_certificate_with_its_key() {
    let (home, running, sock, user) = setup("cert-rm", true);
    let (code, shown) = listed(&home, &sock);
    assert!(code == Some(0) && shown.contains("(ED25519-CERT)") && shown.contains("(ED25519)"), "{shown}");
    let removed = ran(podssh(&home, Some(&sock), &["agent", "remove", user.to_str().unwrap()]));
    let err = String::from_utf8_lossy(&removed.stderr);
    assert_eq!(removed.status.code(), Some(0), "{err}");
    assert!(err.contains("Identity removed:") && err.contains("user-cert.pub"), "each one removed is said: {err}");
    let (code, shown) = listed(&home, &sock);
    assert_eq!(code, Some(1), "nothing is left: {shown}");
    drop(running);
}

#[test]
fn a_certificate_not_in_the_agent_or_not_there_is_no_error() {
    // The key alone in the agent, with a certificate file that is not in it.
    let (home, running, sock, user) = setup("cert-rm-absent", false);
    let removed = ran(podssh(&home, Some(&sock), &["agent", "remove", user.to_str().unwrap()]));
    let err = String::from_utf8_lossy(&removed.stderr);
    assert_eq!(removed.status.code(), Some(0), "{err}");
    assert!(!err.contains("user-cert.pub"), "{err}");
    // No certificate file at all.
    let added = ran(podssh(&home, Some(&sock), &["agent", "add", user.to_str().unwrap()]));
    assert_eq!(added.status.code(), Some(0));
    std::fs::remove_file(home.join("user-cert.pub")).unwrap();
    let removed = ran(podssh(&home, Some(&sock), &["agent", "remove", user.to_str().unwrap()]));
    assert_eq!(removed.status.code(), Some(0), "{}", String::from_utf8_lossy(&removed.stderr));
    drop(running);
}

#[test]
fn a_certificate_of_another_key_is_not_removed() {
    let (home, running, sock, user) = setup("cert-rm-other", true);
    // `user-cert.pub` now holds the certificate of a key that is not `user`.
    let other = home.join("other");
    let made = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&other)
        .status()
        .unwrap();
    assert!(made.success());
    let held = std::fs::read(home.join("user-cert.pub")).unwrap();
    let ca = home.join("ca");
    let other_pub = format!("{}.pub", other.display());
    let certified =
        ran(podssh(&home, None, &["keygen", "-q", "-s", ca.to_str().unwrap(), "-I", "o", "-n", "a", &other_pub]));
    assert_eq!(certified.status.code(), Some(0));
    std::fs::copy(home.join("other-cert.pub"), home.join("user-cert.pub")).unwrap();
    let removed = ran(podssh(&home, Some(&sock), &["agent", "remove", user.to_str().unwrap()]));
    let err = String::from_utf8_lossy(&removed.stderr);
    assert_eq!(removed.status.code(), Some(0), "{err}");
    assert!(err.contains("another key") && err.contains("not removed"), "{err}");
    let (_, shown) = listed(&home, &sock);
    assert!(shown.contains("(ED25519-CERT)") && !shown.contains("(ED25519)\n"), "the certificate stays: {shown}");
    // The right file takes it.
    std::fs::write(home.join("user-cert.pub"), held).unwrap();
    let cert_file = home.join("user-cert.pub");
    let removed = ran(podssh(&home, Some(&sock), &["agent", "remove", cert_file.to_str().unwrap()]));
    assert_eq!(removed.status.code(), Some(0), "{}", String::from_utf8_lossy(&removed.stderr));
    assert_eq!(listed(&home, &sock).0, Some(1));
    drop(running);
}
