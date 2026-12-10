//! Under `PODSSH_ECH=strict` each opener of a relay session sends no plain
//! hello to a name that was to be sealed (T-1272): `podssh ping`, `podssh
//! relay rank` and `podssh proxy`, with the token from the environment,
//! from the cache and minted. A proxy of the test refuses each CONNECT and
//! keeps its request line, so a plain hello shows as a CONNECT to the relay
//! host. The read of that host's HTTPS record goes to the resolvers through
//! the same proxy and is refused there, so strict has no list: each run
//! ends 69 with the strict line, and no CONNECT names the relay host.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::throughput_harness::{command_in, Session};

/// The relay host, which publishes nothing: no list, and no address here.
const HOST: &str = "relay-a.test";
/// A throwaway token of the test, which no relay ever reads.
const TOKEN: &str = "strict-ech-test-token-0123456789";

/// A proxy that refuses each CONNECT with 403, and keeps its request line.
fn refusing_proxy() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let kept = kept.clone();
            std::thread::spawn(move || refuse(stream, &kept));
        }
    });
    (port, seen)
}

/// Read one request's head (8 KiB at most, 5 s at most), keep its first
/// line, and refuse it.
fn refuse(mut stream: TcpStream, kept: &Mutex<Vec<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while head.len() < 8192 && !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => break,
        }
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    if let Some(line) = text.lines().next() {
        kept.lock().unwrap().push(line.to_string());
    }
    let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
}

/// How a run has its token.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    /// `PODSSH_RELAY_TOKEN`.
    Given,
    /// A file of the cache, as an earlier mint left it.
    Cached,
    /// None: the run mints one.
    Minted,
}

/// A token in the cache `dir` for `host_port`, as pod-relay keeps one: its
/// file's name escapes each byte but `[a-z0-9.-]` as `_` and two hex digits.
fn plant_token(dir: &Path, host_port: &str) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    let name = format!("relay-token-{}.json", host_port.replace(':', "_3a"));
    let text = format!(r#"{{"token":"{TOKEN}","expires":{},"minted_by":"{host_port}"}}"#, now + 3_600_000);
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

#[test]
fn strict_ech_refuses_each_opener_of_a_relay_session_with_a_token_or_none() {
    let s = Session::start("relay-rank-strict");
    // A port that nothing on the way may reach: the proxy refuses first.
    let host_port = format!("{HOST}:{}", TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port());
    let hp = host_port.as_str();
    let commands: [(&str, Vec<String>); 3] = [
        ("ping", ["ping", "--relay-host", hp, "--count", "1", "--target", "127.0.0.1:22"].map(String::from).into()),
        (
            "relay rank",
            ["relay", "rank", "--relay-host", hp, "--rounds", "1", "--count", "1", "--target", "127.0.0.1:22"]
                .map(String::from)
                .into(),
        ),
        ("proxy", ["proxy", "--relay-host", hp, "127.0.0.1", "22"].map(String::from).into()),
    ];
    for (i, (name, args)) in commands.iter().enumerate() {
        for token in [Token::Given, Token::Cached, Token::Minted] {
            // A file of the cache is read only where it is private.
            if token == Token::Cached && !cfg!(unix) {
                continue;
            }
            let cache = s.home.join(format!("cache-strict-{i}-{token:?}"));
            std::fs::create_dir_all(&cache).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o700)).unwrap();
            }
            if token == Token::Cached {
                plant_token(&cache, &host_port);
            }
            let (proxy, seen) = refusing_proxy();
            let mut cmd = command_in(&s.home, args);
            for var in ["https_proxy", "ALL_PROXY", "all_proxy", "NO_PROXY", "no_proxy", "PODSSH_RELAY"] {
                cmd.env_remove(var);
            }
            for var in ["PODSSH_RELAY_TOKEN", "PODSSH_RELAY_ADDR", "PODSSH_LEASE_FILE"] {
                cmd.env_remove(var);
            }
            cmd.env("HTTPS_PROXY", format!("http://127.0.0.1:{proxy}")).env("PODSSH_ECH", "strict");
            cmd.env("PODSSH_CACHE_DIR", &cache).env("PODSSH_CLEARTEXT", "no").env("PODSSH_DIRECT", "no");
            cmd.env("PODSSH_LAST_RESORT", "no").env("PODSSH_FORWARDER_FALLBACK", "no").env("PODSSH_QUIC", "no");
            if token == Token::Given {
                cmd.env("PODSSH_RELAY_TOKEN", TOKEN);
            }
            cmd.stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            let out = super::ran(cmd);
            let said = format!("{}{}", super::text(&out.stdout), super::text(&out.stderr));
            let row = format!("{name}, token {token:?}");
            assert_eq!(out.status.code(), Some(69), "{row}: {said}");
            assert!(said.contains("PODSSH_ECH=strict"), "{row}: the strict line: {said}");
            assert!(!said.contains(TOKEN), "{row}: no token in a line: {said}");
            let seen = seen.lock().unwrap().clone();
            assert!(!seen.is_empty(), "{row}: the record's read went through the proxy");
            assert!(!seen.iter().any(|line| line.contains(HOST)), "{row}: no CONNECT to the relay host: {seen:?}");
            // ping's and rank's lines name the token's step where the mint
            // failed: a token that was there reached the session's own TLS.
            if *name != "proxy" {
                let minted = said.contains("the relay token");
                assert_eq!(minted, token == Token::Minted, "{row}: {said}");
            }
        }
    }
}
