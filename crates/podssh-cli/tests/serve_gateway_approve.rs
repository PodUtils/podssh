//! `podssh serve --gateway approve:URL` (T-1087) between OpenSSH's client,
//! with the gateway as its ProxyCommand, and a stock OpenSSH server that
//! trusts the gateway's CA, with an approval service that the test plays
//! over plain HTTP on the loopback. A grant runs the command at once; a
//! pending login is let in, its session says where to approve and waits,
//! and runs once the service grants, or ends with 255 when the hold runs
//! out; a denial and an upstream outside the allowed networks are refused
//! with one line; a preamble of the WebSocket lane names the machine and
//! the client when its mac holds, and closes the connection when not; a
//! client with no key is told the approval URL and let in once approved.
//! `ssh -R` binds at the upstream after a grant, and is refused with the URL
//! while pending (T-1091). Each call carries the token as a bearer and
//! nothing else does. Unix's; a
//! host with no OpenSSH client or no sshd says the test did not run.

#![cfg(unix)]

mod live_harness;
mod remote_kit;
mod serve_kit;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use live_harness::sshd::{self, Sshd};
use serve_kit::{finish, have_openssh, keygen, podssh_env, run, scratch, Scratch, BIN};
use sha2::{Digest, Sha256};

const TOKEN: &str = "test-token-0123456789";
const VIA_KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const MACHINE: &str = "eph-test-a";
const URL: &str = "https://eph.example/a/ABCD-EFGH";

/// One call that the service took.
#[derive(Debug, Clone)]
struct Call {
    method: String,
    path: String,
    auth: String,
    body: String,
}

/// An answer for a call: its status and body, from the call and the number
/// of calls of its method before it.
type Answer = dyn Fn(&Call, usize) -> (u16, String) + Send + Sync;

/// The approval service, on a port of the loopback, each connection on a
/// thread of its own.
struct Service {
    port: u16,
    calls: Arc<Mutex<Vec<Call>>>,
}

impl Service {
    fn start(answer: Box<Answer>) -> Service {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let answer: Arc<Answer> = Arc::from(answer);
        let kept = calls.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (calls, answer) = (kept.clone(), answer.clone());
                std::thread::spawn(move || serve_one(stream, &calls, &*answer));
            }
        });
        Service { port, calls }
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    fn logins(&self) -> Vec<serde_json::Value> {
        let calls = self.calls();
        calls.iter().filter(|c| c.path == "/api/gw/login").map(|c| serde_json::from_str(&c.body).unwrap()).collect()
    }
}

fn serve_one(stream: TcpStream, calls: &Mutex<Vec<Call>>, answer: &Answer) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
    let (mut auth, mut length) = (String::new(), 0usize);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        let (name, value) = line.split_once(':').unwrap_or((&line, ""));
        match name.to_ascii_lowercase().as_str() {
            "authorization" => auth = value.trim().to_string(),
            "content-length" => length = value.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
    let mut body = vec![0u8; length];
    let _ = reader.read_exact(&mut body);
    let call = Call { method, path, auth, body: String::from_utf8_lossy(&body).into_owned() };
    let (status, text) = {
        let mut calls = calls.lock().unwrap();
        let before = calls.iter().filter(|c| c.method == call.method).count();
        calls.push(call.clone());
        answer(&call, before)
    };
    let reply = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    let mut stream = stream;
    let _ = stream.write_all(reply.as_bytes());
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn pending() -> String {
    format!(
        r#"{{"decision": "pending", "request": "r_1", "code": "ABCD-EFGH", "url": "{URL}", "expires": {}}}"#,
        now() + 600
    )
}

/// HMAC-SHA256 of `text` with `key` (64 bytes at most), as lower-case hex.
fn hmac(key: &[u8], text: &str) -> String {
    let mut block = [0u8; 64];
    block[..key.len()].copy_from_slice(key);
    let pad = |byte: u8| block.iter().map(|b| b ^ byte).collect::<Vec<u8>>();
    let inner = Sha256::new().chain_update(pad(0x36)).chain_update(text.as_bytes()).finalize();
    let outer = Sha256::new().chain_update(pad(0x5c)).chain_update(inner).finalize();
    outer.iter().map(|b| format!("{b:02x}")).collect()
}

/// The scratch home with the client's key, the CA, the secret files and
/// one upstream that trusts the CA and lists no key.
struct Lab {
    home: Scratch,
    user: String,
    up: Sshd,
}

impl Lab {
    fn start(tag: &str) -> Option<Lab> {
        // USER, else LOGNAME, else `id -un`: a container's shell may set neither.
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .ok()
            .filter(|u| !u.is_empty())
            .or_else(|| {
                let out = std::process::Command::new("id").arg("-un").output().ok()?;
                Some(String::from_utf8(out.stdout).ok()?.trim().to_string()).filter(|u| !u.is_empty())
            })
            .filter(|_| have_openssh());
        let Some(user) = user else {
            eprintln!("did not run: no OpenSSH client or no user name here");
            return None;
        };
        let home = scratch(tag);
        keygen(&home.0, &home.0.join("id"));
        keygen(&home.0, &home.0.join("ca"));
        for (name, text) in [("token", format!("{TOKEN}\n")), ("via", format!("{VIA_KEY}\n"))] {
            let path = home.0.join(name);
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let dir = home.0.join("up");
        std::fs::create_dir_all(&dir).unwrap();
        let none = dir.join("authorized_keys");
        std::fs::write(&none, "").unwrap();
        let trust = format!("TrustedUserCAKeys {}\nLogLevel VERBOSE\n", home.0.join("ca.pub").display());
        match sshd::start_with(&dir, &none, &trust) {
            Ok(up) => Some(Lab { home, user, up }),
            Err(why) => {
                eprintln!("did not run: {why}");
                None
            }
        }
    }

    fn dir(&self) -> &Path {
        &self.home.0
    }

    /// The service's grant of the upstream, as the contract writes it.
    fn grant(&self) -> String {
        let key = std::fs::read_to_string(self.dir().join("up").join("sshd_host_key.pub")).unwrap();
        let key: Vec<&str> = key.split_whitespace().take(2).collect();
        format!(
            r#"{{"decision": "granted", "until": {until}, "machine": {{"name": "{MACHINE}",
                "upstream": "127.0.0.1:{port}", "host_key": "{key}", "principal": "{user}", "expires": {until}}}}}"#,
            until = now() + 3600,
            port = self.up.port,
            key = key.join(" "),
            user = self.user
        )
    }

    /// serve's command line for `service`, with `more` after it.
    fn serve(&self, service: &Service, more: &str) -> String {
        let d = self.dir().display();
        format!(
            "'{BIN}' serve --stdio --gateway approve:http://127.0.0.1:{port}/api/gw --gateway-token '{d}/token' \
             --gateway-ca '{d}/ca' --gateway-via-key '{d}/via' --host-key '{d}/gateway_host_key' \
             --gateway-label eph-ssh{more}",
            port = service.port
        )
    }

    /// OpenSSH's client as `user@box` with `proxy` as its ProxyCommand,
    /// with the key `id` (none: no key, and keyboard-interactive).
    fn ssh(&self, proxy: &str, user: &str, keyed: bool, remote: &[&str]) -> Command {
        let mut cmd = Command::new("ssh");
        cmd.args(["-F", "/dev/null", "-o", "LogLevel=INFO"])
            .arg("-o")
            .arg(format!("UserKnownHostsFile={}", self.dir().join("known_hosts").display()))
            .args(["-o", "StrictHostKeyChecking=no", "-o", "HostKeyAlias=podssh-approve-test"])
            .args(["-o", "ConnectTimeout=30", "-o", "IdentitiesOnly=yes"]);
        if keyed {
            cmd.args(["-o", "BatchMode=yes", "-o", "PreferredAuthentications=publickey", "-i"])
                .arg(self.dir().join("id"));
        } else {
            cmd.args(["-o", "PubkeyAuthentication=no", "-o", "PreferredAuthentications=keyboard-interactive"]);
        }
        cmd.arg("-o")
            .arg(format!("ProxyCommand={proxy}"))
            .arg(format!("{user}@box"))
            .args(remote)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        podssh_env(&mut cmd, self.dir());
        cmd
    }

    /// A ProxyCommand that puts `line` before the client's bytes, as the
    /// service's WebSocket lane does. serve takes the shell's place, so that
    /// the client sees its end at once; the client's bytes go by a FIFO, and
    /// by descriptor 3, as a command of `&` gets /dev/null as its stdin.
    fn via(&self, line: &str, serve: &str) -> String {
        let pre: PathBuf = self.dir().join("preamble");
        std::fs::write(&pre, format!("{line}\r\n")).unwrap();
        let (script, fifo) = (self.dir().join("via.sh"), self.dir().join("via.fifo"));
        let text = format!(
            "rm -f '{f}'; mkfifo '{f}' || exit 1\nexec 3<&0\n{{ cat '{p}'; exec cat; }} <&3 >'{f}' &\nexec 3<&-\nexec {serve} <'{f}'\n",
            f = fifo.display(),
            p = pre.display()
        );
        std::fs::write(&script, text).unwrap();
        format!("sh '{}'", script.display())
    }

    /// A ProxyCommand that dials `port` of the loopback, as a client of a
    /// gateway of `--listen`, with `line` first where there is one; bash's
    /// /dev/tcp, so that no tool of the host is needed.
    fn tcp(&self, port: u16, line: Option<&str>) -> String {
        let pre = self.dir().join("tcp-preamble");
        std::fs::write(&pre, line.map(|line| format!("{line}\r\n")).unwrap_or_default()).unwrap();
        let script = self.dir().join("tcp.sh");
        let text = format!(
            "exec 3<>/dev/tcp/127.0.0.1/{port} || exit 1\nexec 4<&0\n{{ cat '{}'; exec cat <&4; }} >&3 &\nexec cat <&3\n",
            pre.display()
        );
        std::fs::write(&script, text).unwrap();
        format!("bash '{}'", script.display())
    }
}

/// A child that is killed when the test ends, also on a failure.
struct Killed(std::process::Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Each call of the service carries the token as its bearer.
fn bearer_only(service: &Service) {
    for call in service.calls() {
        assert_eq!(call.auth, format!("Bearer {TOKEN}"), "{call:?}");
        assert!(!call.path.contains(TOKEN) && !call.body.contains(TOKEN), "{call:?}");
    }
}

#[test]
fn a_grant_runs_at_once_and_a_denial_or_a_far_upstream_is_refused() {
    let Some(lab) = Lab::start("approve-grant") else { return };
    let grant = lab.grant();
    let service = Service::start(Box::new(move |_, _| (200, grant.clone())));
    let proxy = lab.serve(&service, " --gateway-upstream-net 127.0.0.0/8");
    let (code, out, err) = run(lab.ssh(&proxy, MACHINE, true, &["echo ran-$USER"]), None);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(String::from_utf8_lossy(&out).trim(), format!("ran-{}", lab.user));
    let logins = service.logins();
    assert_eq!(logins.len(), 1, "{logins:?}");
    let login = &logins[0];
    assert_eq!((login["target"].as_str(), login["user"].as_str()), (Some(MACHINE), Some(MACHINE)));
    assert_eq!(login["lane"], "direct");
    assert!(login["key"].as_str().is_some_and(|k| k.starts_with("ssh-ed25519 ")), "{login}");
    assert!(login["client"]["version"].as_str().is_some_and(|v| v.starts_with("SSH-2.0-OpenSSH")), "{login}");
    bearer_only(&service);

    // A login name that is no machine's goes as no target.
    let (code, _, err) = run(lab.ssh(&proxy, "root", true, &["true"]), None);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(service.logins()[1]["target"], serde_json::Value::Null);

    // The default networks are the tailnet's: the loopback is none of them.
    let (code, err) = finish(lab.ssh(&lab.serve(&service, ""), MACHINE, true, &["true"]));
    assert_eq!(code, Some(255), "{err}");
    assert!(err.contains("is in none of the networks of --gateway-upstream-net"), "{err}");

    let denied = Service::start(Box::new(|_, _| (200, r#"{"decision": "denied", "why": "not today"}"#.into())));
    let (code, err) = finish(lab.ssh(&lab.serve(&denied, ""), MACHINE, true, &["true"]));
    assert_eq!(code, Some(255), "{err}");
    assert!(err.contains("the approval service said denied: not today"), "{err}");
    let broken = Service::start(Box::new(|_, _| (503, "{}".into())));
    let (code, err) = finish(lab.ssh(&lab.serve(&broken, ""), MACHINE, true, &["true"]));
    assert_eq!(code, Some(255), "{err}");
    assert!(err.contains("answered HTTP 503"), "{err}");
    assert!(!err.contains(TOKEN), "the token in serve's lines: {err}");
}

#[test]
fn a_pending_session_says_where_to_approve_and_runs_once_granted_or_ends_with_its_hold() {
    let Some(lab) = Lab::start("approve-pending") else { return };
    let grant = lab.grant();
    // Pending at the login and at the first wait; granted at the second.
    let service = Service::start(Box::new(move |call, before| match (call.method.as_str(), before) {
        ("GET", n) if n >= 1 => (200, grant.clone()),
        _ => (200, pending()),
    }));
    let proxy = lab.serve(&service, " --gateway-upstream-net 127.0.0.0/8 --gateway-hold 20");
    let (code, out, err) = run(lab.ssh(&proxy, MACHINE, true, &["echo approved"]), None);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(String::from_utf8_lossy(&out).trim(), "approved");
    assert!(err.contains(&format!("eph-ssh: the operator opens {URL} (code ABCD-EFGH).")), "{err}");
    assert!(err.contains("eph-ssh: approval needed for key SHA256:"), "{err}");
    let waits: Vec<Call> = service.calls().into_iter().filter(|c| c.method == "GET").collect();
    assert_eq!(waits.len(), 2, "{waits:?}");
    assert!(waits[0].path.starts_with("/api/gw/wait/r_1?timeout="), "{waits:?}");
    bearer_only(&service);

    // With a pty: the held pty request is replayed upstream before the start.
    let grant = lab.grant();
    let service = Service::start(Box::new(move |call, before| match (call.method.as_str(), before) {
        ("GET", n) if n >= 1 => (200, grant.clone()),
        _ => (200, pending()),
    }));
    let proxy = lab.serve(&service, " --gateway-upstream-net 127.0.0.0/8 --gateway-hold-pty 20");
    let (code, out, err) = run(lab.ssh(&proxy, MACHINE, true, &["-tt", "tty; echo on-a-pty"]), None);
    assert_eq!(code, Some(0), "{err}");
    let out = String::from_utf8_lossy(&out);
    // `tty` names the pty: `/dev/pts/N` on Linux, `/dev/ttysNNN` on macOS.
    assert!((out.contains("/dev/pts/") || out.contains("/dev/ttys")) && out.contains("on-a-pty"), "{out}");
    assert!(err.contains("eph-ssh: waiting up to 20 s;"), "{err}");

    // Pending each time: the hold runs out, and the session ends with 255.
    let never = Service::start(Box::new(|_, _| (200, pending())));
    let proxy = lab.serve(&never, " --gateway-upstream-net 127.0.0.0/8 --gateway-hold 3");
    let (code, out, err) = run(lab.ssh(&proxy, MACHINE, true, &["echo never"]), None);
    assert_eq!(code, Some(255), "{err}");
    assert!(out.is_empty(), "{out:?}");
    assert!(err.contains("eph-ssh: no approval within 3 s; run the same command again once approved."), "{err}");
    // A forward while pending is refused with where to approve.
    let (code, err) = finish(lab.ssh(&proxy, MACHINE, true, &["-W", "127.0.0.1:9"]));
    assert_eq!(code, Some(255), "{err}");
    assert!(err.contains(URL), "{err}");
}

#[test]
fn a_preamble_names_the_machine_and_the_client_and_one_whose_mac_fails_closes() {
    let Some(lab) = Lab::start("approve-via") else { return };
    let grant = lab.grant();
    let service = Service::start(Box::new(move |_, _| (200, grant.clone())));
    let serve = lab.serve(&service, " --gateway-upstream-net 127.0.0.0/8");
    let body = format!("PODSSH-VIA v1 {MACHINE} 2001:db8::7 {} 0123456789abcdef", now());
    let line = format!("{body} {}", hmac(VIA_KEY.as_bytes(), &body));
    let (code, out, err) = run(lab.ssh(&lab.via(&line, &serve), "root", true, &["echo via"]), None);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(String::from_utf8_lossy(&out).trim(), "via");
    let login = &service.logins()[0];
    assert_eq!((login["target"].as_str(), login["lane"].as_str()), (Some(MACHINE), Some("ws")), "{login}");
    assert_eq!(login["client"]["ip"], "2001:db8::7", "{login}");

    let forged = format!("{body} {}", hmac(b"another key", &body));
    let (code, err) = finish(lab.ssh(&lab.via(&forged, &serve), "root", true, &["echo via"]));
    assert_eq!(code, Some(255), "{err}");
    assert!(err.contains("a preamble whose mac does not hold: closed"), "{err}");
    assert_eq!(service.logins().len(), 1, "a forged preamble reached the service");
}

#[test]
fn a_client_with_no_key_is_told_the_url_and_let_in_once_approved() {
    let Some(lab) = Lab::start("approve-keyless") else { return };
    let grant = lab.grant();
    let service = Service::start(Box::new(move |call, before| match (call.method.as_str(), before) {
        ("GET", n) if n >= 1 => (200, grant.clone()),
        _ => (200, pending()),
    }));
    let proxy = lab.serve(&service, " --gateway-upstream-net 127.0.0.0/8 --gateway-hold-pty 20");
    let (code, out, err) = run(lab.ssh(&proxy, MACHINE, false, &["echo keyless"]), None);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(String::from_utf8_lossy(&out).trim(), "keyless");
    assert!(err.contains(URL), "{err}");
    assert_eq!(service.logins()[0]["key"], serde_json::Value::Null);
    bearer_only(&service);
}

/// Under `--listen`, as the gateway's host runs it: the direct lane's client
/// is the TCP peer, a preamble is taken, and the same preamble again is
/// refused before the service hears of it.
#[test]
fn a_listening_gateway_names_the_tcp_peer_and_takes_each_preamble_once() {
    let Some(lab) = Lab::start("approve-listen") else { return };
    let grant = lab.grant();
    let service = Service::start(Box::new(move |_, _| (200, grant.clone())));
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let serve = lab.serve(&service, " --gateway-upstream-net 127.0.0.0/8 --login-timeout 30");
    let serve = serve.replacen(" --stdio ", &format!(" --listen 127.0.0.1:{port} "), 1);
    let log = lab.dir().join("serve.log");
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(format!("exec {serve}")).stdin(Stdio::null()).stdout(Stdio::null());
    cmd.stderr(std::fs::File::create(&log).unwrap());
    podssh_env(&mut cmd, lab.dir());
    let _serve = Killed(cmd.spawn().unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(std::time::Instant::now() < deadline, "serve did not listen: {:?}", std::fs::read_to_string(&log));
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    let (code, out, err) = run(lab.ssh(&lab.tcp(port, None), MACHINE, true, &["echo direct"]), None);
    let said = std::fs::read_to_string(&log).unwrap_or_default();
    assert_eq!(code, Some(0), "{err}; the gateway: {said}");
    assert_eq!(String::from_utf8_lossy(&out).trim(), "direct");
    let login = &service.logins()[0];
    assert_eq!((login["lane"].as_str(), login["client"]["ip"].as_str()), (Some("direct"), Some("127.0.0.1")));

    let body = format!("PODSSH-VIA v1 {MACHINE} 203.0.113.9 {} 0123456789abcdef", now());
    let line = format!("{body} {}", hmac(VIA_KEY.as_bytes(), &body));
    let (code, out, err) = run(lab.ssh(&lab.tcp(port, Some(&line)), "root", true, &["echo via"]), None);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(String::from_utf8_lossy(&out).trim(), "via");
    assert_eq!(service.logins()[1]["client"]["ip"], "203.0.113.9");
    let (code, err) = finish(lab.ssh(&lab.tcp(port, Some(&line)), "root", true, &["echo again"]));
    assert_eq!(code, Some(255), "{err}");
    assert_eq!(service.logins().len(), 2, "a copied preamble reached the service");
    let said = std::fs::read_to_string(&log).unwrap();
    assert!(said.contains("a preamble whose nonce was taken already: closed"), "{said}");
    assert!(!said.contains(TOKEN), "the token in serve's lines");
}

/// T-1091, GitHub #375: after a grant, `ssh -R` binds its port at the
/// machine, and a connection there comes back to the client; the client's
/// end lets it go. While pending it is refused with where to approve, as
/// OpenSSH asks it before its session waits.
#[test]
fn ssh_r_binds_after_a_grant_and_is_refused_with_the_url_while_pending() {
    let Some(lab) = Lab::start("approve-remote") else { return };
    let grant = lab.grant();
    let service = Service::start(Box::new(move |_, _| (200, grant.clone())));
    let proxy = lab.serve(&service, " --gateway-upstream-net 127.0.0.0/8");
    let (target, port) = (remote_kit::echo(), remote_kit::free_port());
    let forward = format!("{port}:127.0.0.1:{target}");
    let options = ["-o", "ExitOnForwardFailure=yes", "-R", forward.as_str(), "sleep 30"];
    let ssh = Killed(lab.ssh(&proxy, MACHINE, true, &options).stdout(Stdio::null()).spawn().expect("ssh runs"));
    let trip = remote_kit::round_trip(port, "granted");
    drop(ssh);
    assert!(trip.is_ok(), "{trip:?}");
    assert!(remote_kit::freed(port), "port {port} outlived the client");

    let never = Service::start(Box::new(|_, _| (200, pending())));
    let proxy = lab.serve(&never, " --gateway-upstream-net 127.0.0.0/8 --gateway-hold 3");
    let (code, err) = finish(lab.ssh(&proxy, MACHINE, true, &options));
    assert_eq!(code, Some(255), "{err}");
    assert!(err.contains("remote port forwarding failed"), "{err}");
    let words = format!("-R localhost:{port} refused: waiting for the operator's approval at {URL}");
    assert!(err.contains(&words), "{err}");
}
