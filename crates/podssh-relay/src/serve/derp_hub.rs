//! The hub of the DERP route (T-106): the clients that are up, one for each
//! node key; the handshake of each; and the packets between them, as
//! derper forwards them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use super::{framed, read_keys, Link, REFUSED_CODE, REFUSED_REASON};
use crate::derp::frame::{kind, HEADER, KEY, MAGIC, MAX_FRAME, MAX_PACKET, NONCE};
use crate::derp::{Key, Secret};
use crate::serve::Config;

/// The packets that wait for one client's link: iroh-relay's depth. derper
/// keeps 32, and a burst of one TCP segment of 64 KiB inside WireGuard, about
/// 45 packets, overflowed it while the writer drained: 21 to 26 % of such
/// bursts lost at the role, 12 % at derper, each loss a stall of the TCP
/// stream inside (T-1151).
const QUEUE: usize = 512;
/// The most bytes that wait for one client: four such bursts, so that a
/// client's queue holds at most this much, also of DERP's largest packets.
const QUEUE_BYTES: usize = 256 * 1024;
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
    /// The bytes in `queue` now, which [`Waiting`] gives back as it takes them.
    queued: Arc<AtomicUsize>,
}

/// A client's end of its queue: each frame taken gives its bytes back.
pub(super) struct Waiting {
    rx: mpsc::Receiver<Vec<u8>>,
    queued: Arc<AtomicUsize>,
}

impl Waiting {
    pub(super) async fn recv(&mut self) -> Option<Vec<u8>> {
        let frame = self.rx.recv().await?;
        self.queued.fetch_sub(frame.len(), Ordering::Relaxed);
        Some(frame)
    }

    pub(super) fn try_recv(&mut self) -> Result<Vec<u8>, mpsc::error::TryRecvError> {
        let frame = self.rx.try_recv()?;
        self.queued.fetch_sub(frame.len(), Ordering::Relaxed);
        Ok(frame)
    }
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
    /// What the hub carried and dropped since the start (T-1151).
    pub(super) counts: Arc<Counts>,
}

/// The counts of DERP's links and packets, as derper's `/debug/vars` keeps
/// them, for `/health`: each packet that a client sends goes to its peer's
/// queue, or is dropped for one of the reasons here.
#[derive(Default)]
pub struct Counts {
    /// Links that passed the handshake and the list.
    pub accepted: AtomicU64,
    /// Handshakes of a key that the list does not hold.
    pub refused: AtomicU64,
    /// Packets that reached a peer's queue, and their bytes.
    pub forwarded: AtomicU64,
    pub forwarded_bytes: AtomicU64,
    /// Packets to a key with no link here.
    pub dropped_no_peer: AtomicU64,
    /// Packets to a peer whose queue was full, as derper drops them.
    pub dropped_queue_full: AtomicU64,
    /// Packets whose write to the peer failed or timed out: its link ends.
    pub dropped_write: AtomicU64,
}

/// One more of `counter`.
pub(super) fn add(counter: &AtomicU64, n: u64) {
    counter.fetch_add(n, Ordering::Relaxed);
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Hub {
    pub fn new(secret: Secret, keys: PathBuf) -> Hub {
        let said = Mutex::default();
        let counts = Arc::new(Counts::default());
        Hub { secret, keys: Some(keys), stale: None, clients: Mutex::default(), next: AtomicU64::new(0), said, counts }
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
        let counts = Arc::new(Counts::default());
        Hub { secret, keys: None, stale: None, clients: Mutex::default(), next: AtomicU64::new(0), said, counts }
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
    pub(super) fn join(&self, key: Key) -> (u64, Waiting) {
        let (queue, rx) = mpsc::channel(QUEUE);
        let queued = Arc::new(AtomicUsize::new(0));
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.clients).insert(key, Client { id, queue, queued: queued.clone() });
        (id, Waiting { rx, queued })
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
        let Some((queue, queued)) = lock(&self.clients).get(&Key(to)).map(|c| (c.queue.clone(), c.queued.clone()))
        else {
            return add(&self.counts.dropped_no_peer, 1);
        };
        let packet = (body.len() - KEY) as u64;
        let frame = framed(kind::RECV_PACKET, &[&from.0[..], &body[KEY..]].concat());
        let size = frame.len();
        if queued.fetch_add(size, Ordering::Relaxed) + size > QUEUE_BYTES {
            queued.fetch_sub(size, Ordering::Relaxed);
            return add(&self.counts.dropped_queue_full, 1);
        }
        match queue.try_send(frame) {
            Ok(()) => {
                add(&self.counts.forwarded, 1);
                add(&self.counts.forwarded_bytes, packet);
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                queued.fetch_sub(size, Ordering::Relaxed);
                add(&self.counts.dropped_queue_full, 1)
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                queued.fetch_sub(size, Ordering::Relaxed);
                add(&self.counts.dropped_no_peer, 1)
            }
        }
    }

    /// The handshake, then the packets of one node until its end; `stream`
    /// holds the bytes that came after the request's head.
    pub(crate) async fn serve<S>(&self, link: Arc<Link<S>>, stream: Vec<u8>, cfg: &Config)
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let mut inbox = Inbox::new(stream);
        let first = [&MAGIC[..], &self.secret.public().0[..]].concat();
        if !link.send(&framed(kind::SERVER_KEY, &first)).await {
            return;
        }
        let info = match tokio::time::timeout(HANDSHAKE, next(&link, &mut inbox)).await {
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
            add(&self.counts.refused, 1);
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
        add(&self.counts.accepted, 1);
        cfg.event(&format!("derp: the node key {} is up", key.short()));
        let mut writer = tokio::spawn(write_queue(link.clone(), waiting, self.counts.clone()));
        loop {
            let frame = tokio::select! {
                frame = next(&link, &mut inbox) => frame,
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

/// The most bytes of frames that one write carries: derper's bufio writer
/// flushes at 4 KiB of its own, and at the end of its queue (T-1151).
pub(super) const BATCH: usize = 64 * 1024;
/// The most bytes of whole frames in one WebSocket message (T-1282).
/// Tailscale's WebSocket client (`derp/derphttp/websocket.go`, coder/websocket
/// v1.8.15) reads each message with that library's default limit of 32768
/// bytes, and ends the link with 1009 above it; a batch of 64 KiB made it dial
/// again and again, and DERP over WebSocket ran at 1 to 2 Mbit/s.
pub(super) const BATCH_WS: usize = 16 * 1024;

/// Fill `batch` with `first` and then each frame that `next` gives, while the
/// batch stays within `most` bytes; a frame that does not fit is given back,
/// for the next batch. `first` goes alone when it is larger than `most`.
/// Returns the frames in the batch and the frame given back.
pub(super) fn fill(
    batch: &mut Vec<u8>,
    first: Vec<u8>,
    most: usize,
    mut next: impl FnMut() -> Option<Vec<u8>>,
) -> (u64, Option<Vec<u8>>) {
    batch.clear();
    batch.extend_from_slice(&first);
    let mut frames = 1u64;
    while batch.len() < most {
        let Some(more) = next() else { return (frames, None) };
        if batch.len() + more.len() > most {
            return (frames, Some(more));
        }
        batch.extend_from_slice(&more);
        frames += 1;
    }
    (frames, None)
}

/// The frames of a client's queue to its link, and a keepalive each
/// [`KEEPALIVE`]; ends when the queue's sender goes, or a write fails. Each
/// write carries each frame that waits, up to [`BATCH`], so that one TLS
/// record and one flush carry many packets, as derper's writer flushes only
/// when its queue is empty (T-1151): a write a packet held the role's DERP
/// to one record, one syscall and one segment a packet.
async fn write_queue<S>(link: Arc<Link<S>>, mut waiting: Waiting, counts: Arc<Counts>)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let mut tick = tokio::time::interval(KEEPALIVE);
    tick.tick().await;
    let most = link.batch_most();
    let mut batch = Vec::with_capacity(most);
    // A frame that did not fit the last batch: the first of the next.
    let mut carried: Option<Vec<u8>> = None;
    loop {
        let frame = match carried.take() {
            Some(frame) => Some(frame),
            None => tokio::select! {
                frame = waiting.recv() => frame,
                _ = tick.tick() => {
                    if !link.send(&framed(kind::KEEP_ALIVE, &[])).await {
                        return;
                    }
                    continue;
                }
            },
        };
        match frame {
            Some(frame) => {
                let (frames, back) = fill(&mut batch, frame, most, || waiting.try_recv().ok());
                carried = back;
                if !link.send(&batch).await {
                    // A keepalive among them is no packet; the count is of the batch.
                    add(&counts.dropped_write, frames + u64::from(carried.is_some()));
                    return;
                }
            }
            None => {
                link.close(1000, "a newer connection of this node key").await;
                return;
            }
        }
    }
}

/// The bytes of a client not yet read as frames: a buffer and where its
/// unread part starts, so that taking a frame moves no byte (T-1151; a
/// `drain` of each frame moved the whole rest of each read, frame by frame).
pub(super) struct Inbox {
    pub(super) buf: Vec<u8>,
    start: usize,
}

impl Inbox {
    pub(super) fn new(pending: Vec<u8>) -> Inbox {
        Inbox { buf: pending, start: 0 }
    }

    /// The unread bytes.
    fn unread(&self) -> &[u8] {
        &self.buf[self.start..]
    }

    /// Before more bytes are read: the read part goes, once there is one.
    fn compact(&mut self) {
        if self.start > 0 {
            self.buf.drain(..self.start);
            self.start = 0;
        }
    }
}

/// The next DERP frame of the client: its kind and its body; `None` at the
/// end of the link, or at a frame longer than DERP's largest. The frames
/// span a WebSocket's messages: their ends mean nothing.
async fn next<S>(link: &Link<S>, inbox: &mut Inbox) -> Option<(u8, Vec<u8>)>
where
    S: AsyncRead + AsyncWrite + Send,
{
    loop {
        let unread = inbox.unread();
        if unread.len() >= HEADER {
            let len = u32::from_be_bytes([unread[1], unread[2], unread[3], unread[4]]) as usize;
            if len > MAX_FRAME {
                return None;
            }
            if unread.len() >= HEADER + len {
                let t = unread[0];
                let body = unread[HEADER..HEADER + len].to_vec();
                inbox.start += HEADER + len;
                return Some((t, body));
            }
        }
        // Once each whole frame of a read is taken: one move of the part of a frame.
        inbox.compact();
        if !link.more(&mut inbox.buf).await {
            return None;
        }
    }
}
