//! A stand-in of hostc's server of version 6, written from
//! `apps/server/src/index.ts` and `tunnel.ts` of `akazwz/hostc` at
//! `7ea9401` (Apache-2.0), on this host's loopback, for the tests of the road
//! that need no container: it answers `426` with the server's words to a
//! `hostc-protocol` other than the one that it speaks, on the API and on the
//! socket; `201` with a tunnel of a 16-character id to `POST /api/tunnels`;
//! the upgrade of the tunnel's socket with its bearer token; and then, where
//! the test asks, a close of the socket with a code and a reason, as the
//! server's `retire` sends `4002` at a limit. It counts each tunnel, socket
//! and refusal, so a test sees what the node asked again.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use podssh_relay::hostc::{wire, Service};
use podssh_ws::frame::{self, Frame, Role};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// The id of each tunnel: 16 of the server's alphabet, as `7ea9401` gives.
pub const ID: &str = "abcdefghijkmnpq2";
/// The service's bearer token of the socket (base64url, as the server's).
pub const TOKEN: &str = "Zm9vYmFyYmF6cXV4cXV1eA-_";
/// The words of the server's `426` (`checkProtocol` of `index.ts`).
pub const REFUSAL: &str = "This hostc version is not supported by the server. Run `npx hostc@latest` to upgrade.";
/// Bound on each read of the stand-in.
const LIMIT: Duration = Duration::from_secs(10);
/// The largest head of a request that it reads.
const MAX_HEAD: usize = 16 * 1024;

/// What the stand-in answered.
#[derive(Default)]
pub struct Counts {
    creates: AtomicUsize,
    connects: AtomicUsize,
    refused: AtomicUsize,
}

/// A stand-in that listens on the loopback until it is dropped.
pub struct StandIn {
    /// The server, as the node names it: `http://127.0.0.1:PORT`.
    pub service: Service,
    counts: Arc<Counts>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl StandIn {
    /// The tunnels given (`201`).
    pub fn creates(&self) -> usize {
        self.counts.creates.load(Ordering::SeqCst)
    }

    /// The sockets upgraded (`101`).
    pub fn connects(&self) -> usize {
        self.counts.connects.load(Ordering::SeqCst)
    }

    /// The requests refused for their version (`426`).
    pub fn refused(&self) -> usize {
        self.counts.refused.load(Ordering::SeqCst)
    }
}

/// A stand-in that speaks the version `wants` alone, and closes each socket
/// with `close` (code, reason) a moment after its upgrade, where one is given.
pub async fn start(wants: u32, close: Option<(u16, &'static str)>) -> StandIn {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port of the loopback");
    let port = listener.local_addr().expect("its address").port();
    let service = Service::parse(&format!("http://127.0.0.1:{port}")).expect("a server of the loopback");
    let counts = Arc::new(Counts::default());
    let task = {
        let counts = counts.clone();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                tokio::spawn(answer(tcp, port, wants, close, counts.clone()));
            }
        })
    };
    StandIn { service, counts, task }
}

/// One connection: one request, and the socket where it is the upgrade.
async fn answer(mut tcp: TcpStream, port: u16, wants: u32, close: Option<(u16, &'static str)>, counts: Arc<Counts>) {
    let Some(head) = read_head(&mut tcp).await else { return };
    let mut lines = head.split("\r\n");
    let request = lines.next().unwrap_or_default().to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    let header = |name: &str| headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    // Each call of the API and the socket: one version, with no fallback.
    if header("hostc-protocol") != Some(wants.to_string().as_str()) {
        counts.refused.fetch_add(1, Ordering::SeqCst);
        return json(&mut tcp, "426 Upgrade Required", &format!("{{\"error\":\"{REFUSAL}\"}}")).await;
    }
    let connect = format!("/api/tunnels/{ID}/connect");
    if request.starts_with("POST /api/tunnels ") {
        counts.creates.fetch_add(1, Ordering::SeqCst);
        let body = format!(
            "{{\"id\":\"{ID}\",\"url\":\"http://{ID}.hostc.test\",\
             \"connectUrl\":\"ws://127.0.0.1:{port}{connect}\",\"token\":\"{TOKEN}\"}}"
        );
        return json(&mut tcp, "201 Created", &body).await;
    }
    let bearer = format!("Bearer {TOKEN}");
    let upgrade = request.starts_with(&format!("GET {connect} ")) && header("authorization") == Some(bearer.as_str());
    let Some(key) = header("sec-websocket-key").filter(|_| upgrade) else {
        return json(&mut tcp, "404 Not Found", "{\"error\":\"Tunnel not found\"}").await;
    };
    counts.connects.fetch_add(1, Ordering::SeqCst);
    let accept = podssh_ws::handshake::accept_key(key);
    let switched = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    if tcp.write_all(switched.as_bytes()).await.is_err() {
        return;
    }
    if let Some((code, reason)) = close {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let payload = wire::close(code, reason);
        let closing = frame::encode(&Frame { fin: true, opcode: frame::OPCODE_CLOSE, payload }, Role::Server, [0; 4]);
        let _ = tcp.write_all(&closing).await;
    }
    // What the node sends (its pings, its close) is let go until it ends.
    let mut sink = [0u8; 4096];
    while let Ok(Ok(n)) = tokio::time::timeout(LIMIT, tcp.read(&mut sink)).await {
        if n == 0 {
            break;
        }
    }
}

/// The head of a request, up to its empty line; none past [`MAX_HEAD`].
async fn read_head(tcp: &mut TcpStream) -> Option<String> {
    let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        if buf.len() > MAX_HEAD {
            return None;
        }
        let n = tokio::time::timeout(LIMIT, tcp.read(&mut chunk)).await.ok()?.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// An answer of JSON, and the end of the connection.
async fn json(tcp: &mut TcpStream, status: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = tcp.write_all(head.as_bytes()).await;
    let _ = tcp.write_all(body.as_bytes()).await;
    let _ = tcp.shutdown().await;
}
