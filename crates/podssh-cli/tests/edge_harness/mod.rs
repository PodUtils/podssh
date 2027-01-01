//! A stand-in of the edge of Cloudflare's tunnels for a node that runs as a
//! process (T-1075), and its front for a visitor (T-1113), apart from
//! `serve_tunnel_roads.rs` for its length. The edge is podssh-relay's
//! `quick::stand_in` behind a TLS server of the test's CA for
//! `h2.cftunnel.com`, which `PODSSH_TEST_TUNNEL_EDGE` names. The front is a
//! TLS server of the same CA for the tunnel's name [`TUNNEL_HOST`]: it
//! answers a visitor's upgrade itself, then joins the visitor's bytes to a
//! visit of a registered connection, as Cloudflare's edge joins them; 502
//! while none is registered. A client reaches the front through [`Proxy`],
//! which also reaches the stand-in relay while the test lets it.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use podssh_relay::quick::stand_in::{self, Connection, Registered};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::AbortHandle;

use crate::throughput_harness::Session;

/// The token's account and tunnel, which the edge must see registered.
pub const ACCOUNT: &str = "0123456789abcdef0123456789abcdef";
pub const TUNNEL: &str = "8e9d2f0c-4b1a-4f6e-9c3d-5a7b2e1f0d4c";
pub const TUNNEL_ID: [u8; 16] =
    [0x8e, 0x9d, 0x2f, 0x0c, 0x4b, 0x1a, 0x4f, 0x6e, 0x9c, 0x3d, 0x5a, 0x7b, 0x2e, 0x1f, 0x0d, 0x4c];
/// The name that the tunnel's account routes to it, which the net's
/// document names for the node (T-1113).
pub const TUNNEL_HOST: &str = "lab-tunnel.example.test";
/// Each step of the edge's side, and each wait of a registration.
pub const LIMIT: Duration = Duration::from_secs(20);
/// The longest head of a request that a stand-in reads.
const MAX_HEAD: usize = 16 << 10;

/// The stand-in edge: a TLS server of the test's CA for the edge's name,
/// each connection registered by `stand_in` and held until dropped; while
/// `refusing`, each new one is closed at once, as a lost edge is. Its front
/// for [`TUNNEL_HOST`] takes visitors on `front`.
pub struct Edge {
    pub port: u16,
    pub front: u16,
    pub ca: PathBuf,
    held: Arc<Mutex<Vec<Arc<Connection>>>>,
    refusing: Arc<AtomicBool>,
    /// Each registration is refused for good, as of a token that was taken back.
    pub unknown: Arc<AtomicBool>,
    registered: Receiver<Result<Registered, String>>,
    /// The visits that the front joined, each cut by [`Edge::drop_all`].
    visits: Arc<Mutex<Vec<AbortHandle>>>,
    /// The head of each visitor's request, as the front read it.
    pub heads: Arc<Mutex<Vec<String>>>,
}

impl Edge {
    pub fn start(s: &Session, dir: &Path) -> Edge {
        std::fs::create_dir_all(dir).unwrap();
        let (acceptor, ca) = crate::update_support::acceptor(dir, &["h2.cftunnel.com", TUNNEL_HOST]);
        let listener = s.runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (held, refusing) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let (tx, registered) = mpsc::channel();
        let (keep, refuse, edge_acceptor) = (held.clone(), refusing.clone(), acceptor.clone());
        let unknown = Arc::new(AtomicBool::new(false));
        let taken_back = unknown.clone();
        s.runtime.spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                if refuse.load(Ordering::SeqCst) {
                    drop(tcp);
                    continue;
                }
                let (acceptor, keep, tx) = (edge_acceptor.clone(), keep.clone(), tx.clone());
                let taken_back = taken_back.load(Ordering::SeqCst);
                tokio::spawn(async move {
                    let Ok(tls) = acceptor.accept(tcp).await else { return };
                    let registered = match taken_back {
                        true => stand_in::refuse(tls, LIMIT).await,
                        false => stand_in::register(tls, LIMIT).await,
                    };
                    match registered {
                        Ok(connection) => {
                            let _ = tx.send(Ok(connection.registered.clone()));
                            keep.lock().unwrap().push(Arc::new(connection));
                        }
                        Err(why) => {
                            let _ = tx.send(Err(why));
                        }
                    }
                });
            }
        });
        let (visits, heads) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let front = s.runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let front_port = front.local_addr().unwrap().port();
        let (held_here, joined, seen) = (held.clone(), visits.clone(), heads.clone());
        s.runtime.spawn(async move {
            while let Ok((tcp, _)) = front.accept().await {
                let (acceptor, held, seen) = (acceptor.clone(), held_here.clone(), seen.clone());
                let task = tokio::spawn(async move {
                    let Ok(mut tls) = acceptor.accept(tcp).await else { return };
                    let Some(head) = head_of(&mut tls).await else { return };
                    seen.lock().unwrap().push(head.clone());
                    let Some(key) = header(&head, "sec-websocket-key") else { return };
                    let connection = held.lock().unwrap().last().cloned();
                    let visit = match connection {
                        Some(connection) => connection.visit(LIMIT).await.ok(),
                        None => None,
                    };
                    let Some(mut visit) = visit else {
                        let _ = tls.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await;
                        return;
                    };
                    let accept = podssh_ws::handshake::accept_key(&key);
                    let answer = format!(
                        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                         Sec-WebSocket-Accept: {accept}\r\n\r\n"
                    );
                    if tls.write_all(answer.as_bytes()).await.is_err() {
                        return;
                    }
                    let _ = tokio::io::copy_bidirectional(&mut tls, &mut visit).await;
                });
                joined.lock().unwrap().push(task.abort_handle());
            }
        });
        Edge { port, front: front_port, ca, held, refusing, unknown, registered, visits, heads }
    }

    /// The next registration, within `limit`; each must name the token's
    /// account and tunnel.
    pub fn next(&self, limit: Duration) -> Registered {
        let got = self.registered.recv_timeout(limit).unwrap_or_else(|_| panic!("no registration within {limit:?}"));
        let registered = got.unwrap_or_else(|why| panic!("the node's registration: {why}"));
        assert_eq!(registered.account_tag, ACCOUNT, "the token's account");
        assert_eq!(registered.tunnel_id, TUNNEL_ID, "the token's tunnel");
        registered
    }

    /// The payload of the first frame of a visitor on a registered connection.
    pub fn visitor_greeting(&self, s: &Session) -> Vec<u8> {
        let connection = self.held.lock().unwrap().last().cloned().expect("a registered connection");
        let first = s.runtime.block_on(connection.first_frame(LIMIT));
        first.unwrap_or_else(|why| panic!("a visitor of the tunnel: {why}"))
    }

    /// Each connection dropped and each visit cut, and each new connection
    /// refused while `refuse`.
    pub fn drop_all(&self, refuse: bool) {
        self.refusing.store(refuse, Ordering::SeqCst);
        self.held.lock().unwrap().clear();
        for visit in self.visits.lock().unwrap().drain(..) {
            visit.abort();
        }
    }
}

/// The head of a request, up to its empty line; none past [`MAX_HEAD`].
async fn head_of(from: &mut (impl AsyncRead + Unpin)) -> Option<String> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if from.read(&mut byte).await.ok()? == 0 || head.len() > MAX_HEAD {
            return None;
        }
        head.push(byte[0]);
    }
    Some(String::from_utf8_lossy(&head).into_owned())
}

/// The value of the header `name` of `head`, its name in any case.
pub fn header(head: &str, name: &str) -> Option<String> {
    head.lines().find_map(|line| {
        let (field, value) = line.split_once(':')?;
        field.trim().eq_ignore_ascii_case(name).then(|| value.trim().to_string())
    })
}

/// A token of a named tunnel, as Cloudflare's dashboard gives one, in a
/// private file: the test's account, tunnel and a secret of no account.
pub fn token_file(dir: &Path) -> String {
    let secret = base64::engine::general_purpose::STANDARD.encode([5u8; 32]);
    let json = format!(r#"{{"a":"{ACCOUNT}","t":"{TUNNEL}","s":"{secret}"}}"#);
    let path = dir.join("tunnel.token");
    std::fs::write(&path, base64::engine::general_purpose::STANDARD.encode(json)).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    path.display().to_string()
}

/// A client's proxy: `CONNECT TUNNEL_HOST:443` reaches the edge's front, and
/// `CONNECT RELAY:PORT` the stand-in relay on the loopback only while the
/// test lets it; each other is refused (403), as a proxy refuses a host.
pub struct Proxy {
    pub port: u16,
    relay_open: Arc<AtomicBool>,
}

impl Proxy {
    /// The proxy in front of `edge`'s front and of the relay named `relay`,
    /// which it refuses until [`Proxy::open_relay`].
    pub fn start(s: &Session, edge: &Edge, relay: &str) -> Proxy {
        let listener = s.runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let port = listener.local_addr().unwrap().port();
        let relay_open = Arc::new(AtomicBool::new(false));
        let (open, front, relay) = (relay_open.clone(), edge.front, relay.to_string());
        s.runtime.spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let (open, relay) = (open.clone(), relay.clone());
                tokio::spawn(async move {
                    let Some(head) = head_of(&mut client).await else { return };
                    let asked = head.strip_prefix("CONNECT ").and_then(|rest| rest.split_whitespace().next());
                    let port = match asked.and_then(|at| at.rsplit_once(':')) {
                        Some((host, "443")) if host == TUNNEL_HOST => Some(front),
                        Some((host, port)) if host == relay && open.load(Ordering::SeqCst) => port.parse().ok(),
                        _ => None,
                    };
                    let to = match port {
                        Some(port) => TcpStream::connect(("127.0.0.1", port)).await.ok(),
                        None => None,
                    };
                    let Some(mut to) = to else {
                        let _ = client.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n").await;
                        return;
                    };
                    if client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.is_ok() {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut to).await;
                    }
                });
            }
        });
        Proxy { port, relay_open }
    }

    /// The relay is reached from now on.
    pub fn open_relay(&self) {
        self.relay_open.store(true, Ordering::SeqCst);
    }
}
