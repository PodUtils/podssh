//! An `https://` proxy (T-1097): HTTP CONNECT inside TLS to the proxy
//! itself, from end to end. A stand-in proxy on the loopback takes TLS with
//! a certificate of the test's own CA, reads the CONNECT inside it, and
//! carries `ssh.example:22` to the test's SSH server. The CA is in
//! `podssh-ca.pem` beside a copy of the binary: the proxy's certificate is
//! checked with podssh's default roots, which that file adds to, and not with
//! `--ca-file` or `SSL_CERT_FILE`, which name the relay's roots.
//!
//! `podssh ssh --direct` through it reaches the server; the user and the
//! password of the proxy URL go inside the TLS alone (the stand-in reads them
//! after its handshake, and no byte of them, nor of the CONNECT, is on the
//! wire in clear); and a proxy whose certificate is for another name is
//! refused at its handshake, with one line that names the proxy and the
//! name, before any CONNECT.

mod cleanup;
mod ssh_harness;
mod update_support;

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use base64::Engine as _;
use ssh_harness::GREETING;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Runtime;

const LIMIT: Duration = Duration::from_secs(60);

/// The target that the CONNECT names: a name, never the loopback, which
/// podssh never sends to a proxy.
const TARGET: &str = "ssh.example:22";

/// What the stand-in saw.
#[derive(Default)]
struct Seen {
    /// The bytes that came on the wire, before TLS, of each connection.
    wire: Vec<u8>,
    /// The head of each request, read inside the TLS.
    heads: Vec<String>,
    /// The TLS handshakes that did not end.
    refused: usize,
}

/// The TCP of a connection, with each byte that comes kept in `seen`.
struct Tap {
    inner: TcpStream,
    seen: Arc<Mutex<Seen>>,
}

impl AsyncRead for Tap {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        let before = buf.filled().len();
        let polled = Pin::new(&mut this.inner).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = &polled {
            this.seen.lock().unwrap().wire.extend_from_slice(&buf.filled()[before..]);
        }
        polled
    }
}

impl AsyncWrite for Tap {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.get_mut().inner).poll_write(cx, data)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

/// A CONNECT proxy behind TLS on the loopback, with the certificate of
/// `acceptor`: a CONNECT of [`TARGET`] goes to the SSH server on
/// `ssh_port`, any other gets 403. Its port, and what it saw.
fn stand_in(runtime: &Runtime, acceptor: tokio_rustls::TlsAcceptor, ssh_port: u16) -> (u16, Arc<Mutex<Seen>>) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let listener = runtime.block_on(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))).unwrap();
    let port = listener.local_addr().unwrap().port();
    let kept = seen.clone();
    runtime.spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, seen) = (acceptor.clone(), kept.clone());
            tokio::spawn(async move {
                let tapped = Tap { inner: tcp, seen: seen.clone() };
                let Ok(mut tls) = acceptor.accept(tapped).await else {
                    seen.lock().unwrap().refused += 1;
                    return;
                };
                let (mut head, mut byte) = (Vec::new(), [0u8; 1]);
                while !head.ends_with(b"\r\n\r\n") {
                    match tls.read(&mut byte).await {
                        Ok(1) if head.len() < 16 * 1024 => head.push(byte[0]),
                        _ => return,
                    }
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                seen.lock().unwrap().heads.push(head.clone());
                if !head.starts_with(&format!("CONNECT {TARGET} ")) {
                    let _ = tls.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n").await;
                    return;
                }
                let Ok(mut far) = TcpStream::connect((Ipv4Addr::LOCALHOST, ssh_port)).await else { return };
                if tls.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.is_err() {
                    return;
                }
                let _ = tokio::io::copy_bidirectional(&mut tls, &mut far).await;
            });
        }
    });
    (port, seen)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("podssh-https-proxy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir
}

/// The binary, copied into `dir` beside a `podssh-ca.pem` of `ca`, which
/// podssh's default roots read: the roots of the proxy's certificate.
fn binary_beside(dir: &Path, ca: &Path) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let copy = bin.join(format!("podssh{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_podssh"), &copy).expect("the binary is copied");
    std::fs::copy(ca, bin.join("podssh-ca.pem")).expect("the test's CA beside it");
    copy
}

/// The test's SSH server, in a runtime that the caller keeps; its host key
/// is made by the binary under test.
fn server(home: &Path) -> (Runtime, u16) {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let host_key = home.join("host_key");
    let status = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&host_key)
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let port = runtime.block_on(ssh_harness::start(&host_key));
    (runtime, port)
}

/// `bin ssh --direct tester@ssh.example greet` with `HTTPS_PROXY=proxy` and
/// none of the settings of the machine that runs the test: its code, read
/// directly, its stdout and its stderr.
fn ssh(bin: &Path, home: &Path, proxy: &str) -> (i32, String, String) {
    let mut cmd = Command::new(bin);
    let known = format!("UserKnownHostsFile={}", home.join("known_hosts").display());
    cmd.args(["ssh", "--direct", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10"]);
    cmd.args(["-o", "StrictHostKeyChecking=accept-new", "-o", &known, "tester@ssh.example", "greet"]);
    cmd.env("PODSSH_SSH_CONFIG", "none").env("PODSSH_SETTINGS", "none");
    for name in [
        "PODSSH_OFFLINE",
        "PODSSH_RELAY",
        "PODSSH_RELAY_TOKEN",
        "PODSSH_DIRECT",
        "PODSSH_MPTCP",
        "SSL_CERT_FILE",
        "SSH_AUTH_SOCK",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        cmd.env_remove(name);
    }
    cmd.env("HTTPS_PROXY", proxy);
    cmd.env("HOME", home).env("USERPROFILE", home);
    cmd.env("XDG_CACHE_HOME", home.join("cache")).env("LOCALAPPDATA", home.join("cache"));
    let started = Instant::now();
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            panic!("podssh ssh --direct through {proxy:?} still ran after {} s", LIMIT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
}

/// Whether `needle` is anywhere in `hay`.
fn holds(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn the_session_goes_inside_the_tls_of_the_proxy_with_its_credentials() {
    let home = scratch("reaches");
    let (runtime, ssh_port) = server(&home);
    let (acceptor, ca) = update_support::acceptor(&home, &["127.0.0.1"]);
    let bin = binary_beside(&home, &ca);
    let (port, seen) = stand_in(&runtime, acceptor, ssh_port);
    let (user, password) = ("proxy-user", "pa55-secret");
    let proxy = format!("https://{user}:{password}@127.0.0.1:{port}");

    let (rc, out, err) = ssh(&bin, &home, &proxy);
    assert_eq!(rc, 0, "stdout {out:?}, stderr {err}");
    assert_eq!(out, GREETING, "the command's output through the proxy's TLS");
    assert!(!err.contains(password), "the password is shown: {err}");

    let seen = seen.lock().unwrap();
    let head = seen.heads.first().unwrap_or_else(|| panic!("the stand-in read no CONNECT: {err}"));
    assert!(head.starts_with(&format!("CONNECT {TARGET} HTTP/1.1\r\n")), "{head:?}");
    // The credentials, as Basic, read inside the TLS.
    let basic = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
    let lower = head.to_ascii_lowercase();
    assert!(lower.contains("proxy-authorization: basic ") && head.contains(&basic), "{head:?}");
    // Not a byte of the request in clear on the wire: TLS came first.
    for clear in [b"CONNECT".as_slice(), basic.as_bytes(), password.as_bytes()] {
        assert!(!holds(&seen.wire, clear), "{:?} was on the wire in clear", String::from_utf8_lossy(clear));
    }
    assert!(!seen.wire.is_empty(), "the tap saw the handshake");
    drop(seen);
    drop(runtime);
}

#[test]
fn a_proxy_whose_certificate_is_for_another_name_is_refused_before_any_connect() {
    let home = scratch("other-name");
    let (runtime, ssh_port) = server(&home);
    // A certificate of a trusted CA, for proxy.example alone: the URL names
    // the proxy by 127.0.0.1, which the certificate does not hold.
    let (acceptor, ca) = update_support::acceptor(&home, &["proxy.example"]);
    let bin = binary_beside(&home, &ca);
    let (port, seen) = stand_in(&runtime, acceptor, ssh_port);
    let proxy = format!("https://proxy-user:pa55-secret@127.0.0.1:{port}");

    let (rc, out, err) = ssh(&bin, &home, &proxy);
    assert_eq!(rc, 255, "stdout {out:?}, stderr {err}");
    assert!(out.is_empty(), "{out:?}");
    // One line names the proxy, TLS and the name that the certificate holds.
    let shown = format!("the proxy 127.0.0.1:{port}");
    let lines: Vec<&str> = err.lines().filter(|l| l.contains(&shown)).collect();
    assert_eq!(lines.len(), 1, "one line names the proxy: {err}");
    assert!(lines[0].contains("TLS") && lines[0].contains("proxy.example"), "{}", lines[0]);
    assert!(!err.contains("pa55-secret"), "the password is shown: {err}");

    // The stand-in counts the handshake that the client ended once it reads
    // the client's alert, which can come a moment after podssh exits.
    let waited = Instant::now();
    while seen.lock().unwrap().refused == 0 && waited.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let seen = seen.lock().unwrap();
    assert!(seen.heads.is_empty(), "a CONNECT came after a refused certificate: {:?}", seen.heads);
    assert!(seen.refused >= 1, "the stand-in saw no handshake end short");
    for clear in [b"CONNECT".as_slice(), b"pa55-secret".as_slice()] {
        assert!(!holds(&seen.wire, clear), "{:?} was on the wire in clear", String::from_utf8_lossy(clear));
    }
    drop(seen);
    drop(runtime);
}
