//! A proxy of a test that refuses each CONNECT with 403 and keeps the first
//! line of each request: a road that went to a host shows as its CONNECT,
//! and nothing passes the proxy (T-1272, T-1273). Or with an answer of the
//! test's own: a status and a page, as a proxy of a company gives (T-1274).

// Each test target that takes this module uses one of its two proxies.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The answer of [`refusing_proxy`]: 403 and no body.
const BARE_403: &str = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// A proxy that refuses each CONNECT with 403, and keeps its request line.
pub fn refusing_proxy() -> (u16, Arc<Mutex<Vec<String>>>) {
    refusing_with(BARE_403.to_string())
}

/// A proxy that answers each CONNECT with `status` and `reason`, and a body
/// of `body` of the type `kind` (`text/html`, `text/plain`), its length
/// given, as a proxy that refuses with a page does.
pub fn refusing_proxy_with(status: u16, reason: &str, kind: &str, body: &str) -> (u16, Arc<Mutex<Vec<String>>>) {
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    refusing_with(format!("{head}{body}"))
}

/// A proxy that gives each request `answer`, and keeps its request line.
fn refusing_with(answer: String) -> (u16, Arc<Mutex<Vec<String>>>) {
    let answer: Arc<str> = answer.into();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let (kept, answer) = (kept.clone(), answer.clone());
            std::thread::spawn(move || refuse(stream, &kept, &answer));
        }
    });
    (port, seen)
}

/// Read one request's head (8 KiB at most, 5 s at most), keep its first
/// line, and refuse it with `answer`.
fn refuse(mut stream: TcpStream, kept: &Mutex<Vec<String>>, answer: &str) {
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
    let _ = stream.write_all(answer.as_bytes());
}
