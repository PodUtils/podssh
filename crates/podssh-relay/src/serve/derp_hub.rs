//! The hub of the DERP route (T-106): the clients that are up, one for each
//! node key; the handshake of each; and the packets between them, as
//! derper forwards them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use super::{framed, read_keys, Link, REFUSED_CODE, REFUSED_REASON};
use crate::derp::frame::{kind, HEADER, KEY, MAGIC, MAX_FRAME, MAX_PACKET, NONCE};
use crate::derp::{Key, Secret};
use crate::serve::Config;

/// The packets that wait for one receiver; a packet past them is dropped,
/// as derper drops one of a full queue: WireGuard and the TCP inside it
/// send again what was lost.
const QUEUE: usize = 32;
/// A keepalive frame this often, as derper sends one, so that a proxy on
/// the way keeps an idle link.
const KEEPALIVE: Duration = Duration::from_secs(60);
/// How long a client has for its info after the server's key.
const HANDSHAKE: Duration = Duration::from_secs(30);
/// A refused key is said once in this time (T-1136): a stranger's client
/// that tries again each few seconds fills no journal.
const SAID_EVERY: Duration = Duration::from_secs(600);
/// The refused keys kept for that; past them, the record starts again.
const SAID_MOST: usize = 4096;

/// One client of the hub: its connection's number, and its queue.
pub(super) struct Client {
    pub(super) id: u64,
    queue: mpsc::Sender<Vec<u8>>,
}

/// The DERP server: its key, the file of the keys that it admits (none:
/// each key, T-720), and the clients that are up, one for each key.
pub struct Hub {
    secret: Secret,
    keys: Option<PathBuf>,
    /// How old the file may be, where a fetch keeps it (T-1133): past it,
    /// the hub admits nobody.
    stale: Option<Duration>,
    pub(super) clients: Mutex<HashMap<Key, Client>>,
    next: AtomicU64,
    /// When each refused key was said last, and how many times since.
    pub(super) said: Mutex<HashMap<Key, (std::time::Instant, u64)>>,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Hub {
    pub fn new(secret: Secret, keys: PathBuf) -> Hub {
        let said = Mutex::default();
        Hub { secret, keys: Some(keys), stale: None, clients: Mutex::default(), next: AtomicU64::new(0), said }
    }

    /// A hub for the keys of a file that a fetch writes (T-1133): a file
    /// written more than `stale` ago, or not yet, admits nobody.
    pub fn fetched(secret: Secret, keys: PathBuf, stale: Duration) -> Hub {
        Hub { stale: Some(stale), ..Hub::new(secret, keys) }
    }

    /// A hub that admits each node key, as derper with no
    /// `--verify-clients`: for a role whose owner mints for anyone (T-720).
    pub fn open(secret: Secret) -> Hub {
        let said = Mutex::default();
        Hub { secret, keys: None, stale: None, clients: Mutex::default(), next: AtomicU64::new(0), said }
    }

    /// The server's public key, which its first frame and its 101 name.
    pub fn public(&self) -> Key {
        self.secret.public()
    }

    /// Whether the file admits `key`, read now; `Err` when it cannot be read.
    /// An open hub admits each key.
    pub(super) fn admits(&self, key: &Key) -> Result<bool, String> {
        match &self.keys {
            Some(keys) => {
                self.fresh(keys)?;
                Ok(read_keys(keys)?.contains(key))
            }
            None => Ok(true),
        }
    }

    /// `Err` where a fetch keeps the file and its last write is older than
    /// the hub takes, or it has none yet.
    fn fresh(&self, keys: &std::path::Path) -> Result<(), String> {
        let Some(stale) = self.stale else { return Ok(()) };
        let written = std::fs::metadata(keys).and_then(|m| m.modified());
        let Ok(written) = written else {
            return Err(format!("{}: no list of node keys was fetched yet", keys.display()));
        };
        let age = SystemTime::now().duration_since(written).unwrap_or_default();
        if age > stale {
            let days = |d: Duration| d.as_secs() / 86_400;
            return Err(format!(
                "{}: the list of node keys was fetched {} days ago, past its {} days",
                keys.display(),
                days(age),
                days(stale)
            ));
        }
        Ok(())
    }

    /// The age of the copy, where a fetch keeps it (`None` within: no copy
    /// yet); none for a hub of no fetch.
    pub fn copy_age(&self) -> Option<Option<Duration>> {
        self.stale?;
        let keys = self.keys.as_ref()?;
        let written = std::fs::metadata(keys).and_then(|m| m.modified()).ok();
        Some(written.map(|at| SystemTime::now().duration_since(at).unwrap_or_default()))
    }

    /// Whether it admits a key now: open, or its file read and fresh, which
    /// `/health` says as `roads.derp`.
    pub fn ready(&self) -> bool {
        match &self.keys {
            Some(keys) => self.fresh(keys).is_ok() && read_keys(keys).is_ok(),
            None => true,
        }
    }

    /// Whether the refusal of `key` is to say now: `Some` with the refusals
    /// not said since its last line, at most once in [`SAID_EVERY`].
    pub(super) fn to_say(&self, key: &Key) -> Option<u64> {
        let mut said = lock(&self.said);
        let now = std::time::Instant::now();
        if said.len() >= SAID_MOST && !said.contains_key(key) {
            said.retain(|_, (at, _)| now.duration_since(*at) < SAID_EVERY);
            if said.len() >= SAID_MOST {
                said.clear();
            }
        }
        match said.get_mut(key) {
            Some((at, quiet)) if now.duration_since(*at) < SAID_EVERY => {
                *quiet += 1;
                None
            }
            Some((at, quiet)) => {
                let again = std::mem::take(quiet);
                *at = now;
                Some(again)
            }
            None => {
                said.insert(*key, (now, 0));
                Some(0)
            }
        }
    }

    /// Whether it admits each node key.
    pub fn is_open(&self) -> bool {
        self.keys.is_none()
    }

    /// `key` up on a new connection: an older one of the same key loses its
    /// queue and ends, as derper keeps the newest.
    pub(super) fn join(&self, key: Key) -> (u64, mpsc::Receiver<Vec<u8>>) {
        let (queue, waiting) = mpsc::channel(QUEUE);
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.clients).insert(key, Client { id, queue });
        (id, waiting)
    }

    /// The connection `id` of `key` ended: its entry goes, unless a newer
    /// connection took the key.
    pub(super) fn leave(&self, key: &Key, id: u64) {
        let mut clients = lock(&self.clients);
        if clients.get(key).is_some_and(|c| c.id == id) {
            clients.remove(key);
        }
    }

    /// A SendPacket of `from`: its packet to the key that it names, as a
    /// RecvPacket that names `from`. A receiver that is not up, or whose
    /// queue is full, loses it.
    pub(super) fn forward(&self, from: &Key, body: &[u8]) {
        if body.len() < KEY || body.len() - KEY > MAX_PACKET {
            return;
        }
        let mut to = [0u8; KEY];
        to.copy_from_slice(&body[..KEY]);
        let Some(queue) = lock(&self.clients).get(&Key(to)).map(|c| c.queue.clone()) else { return };
        let _ = queue.try_send(framed(kind::RECV_PACKET, &[&from.0[..], &body[KEY..]].concat()));
    }

    /// The handshake, then the packets of one node until its end; `stream`
    /// holds the bytes that came after the request's head.
    pub(crate) async fn serve<S>(&self, link: Arc<Link<S>>, mut stream: Vec<u8>, cfg: &Config)
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let first = [&MAGIC[..], &self.secret.public().0[..]].concat();
        if !link.send(&framed(kind::SERVER_KEY, &first)).await {
            return;
        }
        let info = match tokio::time::timeout(HANDSHAKE, next(&link, &mut stream)).await {
            Ok(Some((kind::CLIENT_INFO, body))) if body.len() >= KEY + NONCE + 16 => body,
            _ => return,
        };
        let mut raw = [0u8; KEY];
        raw.copy_from_slice(&info[..KEY]);
        let key = Key(raw);
        // A box that does not open was not sealed by the key that it names.
        if self.secret.open(&key, &info[KEY..]).is_err() {
            link.close(1002, "the client's info does not open").await;
            return;
        }
        let refused = match self.admits(&key) {
            Ok(true) => None,
            // The whole key, which is public, so that its owner can list it.
            Ok(false) => Some(format!("nodekey:{}, not in {}", key.hex(), self.file())),
            Err(why) => Some(format!("nodekey:{}: {why}", key.hex())),
        };
        if let Some(why) = refused {
            if let Some(again) = self.to_say(&key) {
                let again =
                    if again > 0 { format!(" (and {again} times more since it was said)") } else { String::new() };
                cfg.event(&format!("derp: refused the node key {why}{again}"));
            }
            link.close(REFUSED_CODE, REFUSED_REASON).await;
            return;
        }
        let (id, waiting) = self.join(key);
        let sealed = self.secret.seal(&key, br#"{"version":2}"#, rand::random());
        if !link.send(&framed(kind::SERVER_INFO, &sealed)).await {
            self.leave(&key, id);
            return;
        }
        cfg.event(&format!("derp: the node key {} is up", key.short()));
        let mut writer = tokio::spawn(write_queue(link.clone(), waiting));
        loop {
            let frame = tokio::select! {
                frame = next(&link, &mut stream) => frame,
                // A newer connection of the key took its queue.
                _ = &mut writer => None,
            };
            let Some((t, body)) = frame else { break };
            match t {
                kind::SEND_PACKET => self.forward(&key, &body),
                kind::PING if body.len() >= 8 => {
                    let _ = link.send(&framed(kind::PONG, &body[..8])).await;
                }
                // NotePreferred, WatchConns and the mesh's frames ask nothing here.
                _ => {}
            }
        }
        writer.abort();
        self.leave(&key, id);
        cfg.event(&format!("derp: the node key {} is down", key.short()));
    }
}

impl Hub {
    /// The file of its keys, in words.
    fn file(&self) -> String {
        self.keys.as_ref().map_or_else(|| "no file".to_string(), |keys| keys.display().to_string())
    }
}

/// The frames of a client's queue to its link, and a keepalive each
/// [`KEEPALIVE`]; ends when the queue's sender goes, or a write fails.
async fn write_queue<S>(link: Arc<Link<S>>, mut waiting: mpsc::Receiver<Vec<u8>>)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let mut tick = tokio::time::interval(KEEPALIVE);
    tick.tick().await;
    loop {
        tokio::select! {
            frame = waiting.recv() => match frame {
                Some(frame) => {
                    if !link.send(&frame).await {
                        return;
                    }
                }
                None => {
                    link.close(1000, "a newer connection of this node key").await;
                    return;
                }
            },
            _ = tick.tick() => {
                if !link.send(&framed(kind::KEEP_ALIVE, &[])).await {
                    return;
                }
            }
        }
    }
}

/// The next DERP frame of the client: its kind and its body; `None` at the
/// end of the link, or at a frame longer than DERP's largest. The frames
/// span a WebSocket's messages: their ends mean nothing.
async fn next<S>(link: &Link<S>, stream: &mut Vec<u8>) -> Option<(u8, Vec<u8>)>
where
    S: AsyncRead + AsyncWrite + Send,
{
    loop {
        if stream.len() >= HEADER {
            let len = u32::from_be_bytes([stream[1], stream[2], stream[3], stream[4]]) as usize;
            if len > MAX_FRAME {
                return None;
            }
            if stream.len() >= HEADER + len {
                let t = stream[0];
                let body = stream[HEADER..HEADER + len].to_vec();
                stream.drain(..HEADER + len);
                return Some((t, body));
            }
        }
        if !link.more(stream).await {
            return None;
        }
    }
}
