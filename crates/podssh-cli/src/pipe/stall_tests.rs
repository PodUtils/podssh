//! Both ways at full speed with readers that are slower than the way, through
//! each of the three places where podssh copies a relay session: SSH's stream,
//! `relay:` with `proxy`, and `ws:`. The far end is one of before T-4595 of
//! PodUtils/podcrates: its reader answers a Ping behind its own full writer. An
//! end of podssh that did the same stood still with it for the bound of a write,
//! and then lost the session (T-1371). On a paused clock.

use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::notice::idle::Crossed;
use podssh_ws::frame::{decode, encode, Frame, Role, OPCODE_BINARY, OPCODE_CLOSE, OPCODE_PING, OPCODE_PONG};
use podssh_ws::url::Stream;
use podssh_ws::RelaySession;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::sync::Mutex;
use tokio::time::{sleep, timeout, Instant};

/// The bytes each way.
const TOTAL: usize = 8 << 20;
/// What the way between the two ends holds, each way.
const HOLDS: usize = 64 << 10;
const CHUNK: usize = 32 << 10;
/// A reader takes one chunk each so often: a run is 51 s, with five Pings of
/// podssh's own.
const PACE: Duration = Duration::from_millis(200);
/// No reader waits so long for its next bytes (T-1371).
const STILL: Duration = Duration::from_secs(5);
/// The far end's Pings, so close that one is on its way as each of podssh's
/// arrives: a stall needs the two to cross.
const PINGS: Duration = Duration::from_millis(100);
const WRITE: Duration = podssh_ws::client::WRITE_TIMEOUT;

/// The bytes of each stream.
fn sent() -> Arc<Vec<u8>> {
    Arc::new((0..TOTAL).map(|at| (at % 251) as u8).collect())
}

/// What a reader saw: its bytes, and the longest wait for the next ones.
#[derive(Debug, Default)]
struct Seen {
    bytes: usize,
    still: Duration,
}

/// Read to [`TOTAL`] or the end at [`PACE`], with one pause of `pause` after the
/// first MiB, whose time is no wait.
struct Slow {
    seen: Seen,
    sent: Arc<Vec<u8>>,
    pause: Option<Duration>,
    since: Instant,
}

impl Slow {
    fn new(sent: Arc<Vec<u8>>, pause: Option<Duration>) -> Slow {
        Slow { seen: Seen::default(), sent, pause, since: Instant::now() }
    }

    async fn took(&mut self, bytes: &[u8]) {
        self.seen.still = self.seen.still.max(self.since.elapsed());
        let (from, to) = (self.seen.bytes, self.seen.bytes + bytes.len());
        assert!(self.sent.get(from..to) == Some(bytes), "the bytes {from} to {to} are those that were sent");
        self.seen.bytes = to;
        match self.pause.take_if(|_| self.seen.bytes > 1 << 20) {
            Some(pause) => sleep(pause).await,
            None => sleep(PACE).await,
        }
        self.since = Instant::now();
    }
}

/// The far end: all goes through one lock of its writer, its reader's Pong too.
struct Far(Mutex<WriteHalf<DuplexStream>>);

impl Far {
    async fn write(&self, opcode: u8, payload: Vec<u8>) -> bool {
        let bytes = encode(&Frame { fin: true, opcode, payload }, Role::Server, [0; 4]);
        self.0.lock().await.write_all(&bytes).await.is_ok()
    }

    /// Read to the end of the link; `slow` has what came.
    async fn read(self: Arc<Self>, mut read: ReadHalf<DuplexStream>, slow: Arc<Mutex<Slow>>) {
        let (mut wire, mut buf) = (Vec::new(), vec![0u8; CHUNK]);
        loop {
            while let Some((frame, used)) = decode(&wire, Role::Client).expect("a client's frame") {
                wire.drain(..used);
                match frame.opcode {
                    OPCODE_PING => {
                        if !self.write(OPCODE_PONG, frame.payload).await {
                            return;
                        }
                    }
                    OPCODE_BINARY => slow.lock().await.took(&frame.payload).await,
                    OPCODE_CLOSE => return,
                    _ => {}
                }
            }
            match read.read(&mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(n) => wire.extend_from_slice(&buf[..n]),
            }
        }
    }
}

type Near = (Box<dyn AsyncRead + Send + Unpin>, Box<dyn AsyncWrite + Send + Unpin>);

/// A place by its name, and the near end that it makes of a session.
type Place = (&'static str, fn(RelaySession) -> Near);

/// The three places that copy a session, by name.
const PLACES: [Place; 3] = [
    ("ssh", |session| {
        let (read, write) = tokio::io::split(podssh_ssh::relay_stream::spawn(session).0);
        (Box::new(read), Box::new(write))
    }),
    ("relay:", |session| {
        let end = super::carried(session, None, "t:22".into(), (false, false, false), Crossed::default());
        (end.read, end.write)
    }),
    ("ws:", |session| {
        let end = crate::pipe::ws::carry(session, "ws://t".into());
        (end.read, end.write)
    }),
];

/// [`TOTAL`] bytes each way through one place: what the near reader saw, and
/// the far one.
async fn both_ways(place: fn(RelaySession) -> Near, near: Option<Duration>, far: Option<Duration>) -> (Seen, Seen) {
    let (ours, theirs) = tokio::io::duplex(HOLDS);
    let session = RelaySession::new(Stream::Plain(Box::new(ours)), Vec::new(), None, WRITE);
    let (mut read, mut write) = place(session);
    let (far_read, far_write) = tokio::io::split(theirs);
    let end = Arc::new(Far(Mutex::new(far_write)));
    let sent = sent();
    let (mut slow, far_slow) = (Slow::new(sent.clone(), near), Slow::new(sent.clone(), far));

    let (sender, bytes) = (end.clone(), sent.clone());
    let down = tokio::spawn(async move {
        for part in bytes.chunks(CHUNK) {
            if !sender.write(OPCODE_BINARY, part.to_vec()).await {
                return;
            }
        }
    });
    let pinger = end.clone();
    let pings = tokio::spawn(async move {
        while pinger.write(OPCODE_PING, b"far".to_vec()).await {
            sleep(PINGS).await;
        }
    });
    let up = tokio::spawn(async move {
        let _ = write.write_all(&sent).await;
        write
    });
    let far_slow = Arc::new(Mutex::new(far_slow));
    let far_reader = tokio::spawn(end.read(far_read, far_slow.clone()));
    let near_seen = async {
        let mut buf = vec![0u8; CHUNK];
        while slow.seen.bytes < TOTAL {
            match read.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => slow.took(&buf[..n]).await,
            }
        }
        slow.seen
    };
    let near_seen = timeout(Duration::from_secs(600), near_seen).await.expect("the near reader ends");
    // All of this side's bytes went, and the far reader has the time for the last ones.
    let write = timeout(Duration::from_secs(600), up).await.expect("the near writer ends").expect("the near writer");
    sleep(Duration::from_secs(20)).await;
    for task in [down, pings, far_reader] {
        task.abort();
    }
    drop((read, write));
    let far_seen = std::mem::take(&mut far_slow.lock().await.seen);
    (near_seen, far_seen)
}

#[tokio::test(start_paused = true)]
async fn slow_readers_on_two_full_ways_stop_no_place() {
    let mut wrong = Vec::new();
    for (name, place) in PLACES {
        let (near, far) = both_ways(place, None, None).await;
        println!("{name}: near {near:?}, far {far:?}");
        if (near.bytes, far.bytes) != (TOTAL, TOTAL) || near.still.max(far.still) > STILL {
            wrong.push(format!("{name}: near {near:?}, far {far:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A reader that takes nothing for 45 s, under the bound of a write, costs no
/// byte and no session, whichever end it is at.
#[tokio::test(start_paused = true)]
async fn a_reader_that_pauses_for_45_s_costs_no_session() {
    let pause = Some(Duration::from_secs(45));
    let mut wrong = Vec::new();
    for (name, place) in PLACES {
        for (at, near, far) in [("near", pause, None), ("far", None, pause)] {
            let (near, far) = both_ways(place, near, far).await;
            println!("{name}, a pause at the {at} end: near {near:?}, far {far:?}");
            if (near.bytes, far.bytes) != (TOTAL, TOTAL) {
                wrong.push(format!("{name}, a pause at the {at} end: near {near:?}, far {far:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// An idle application can still exchange bytes after several keepalives.
/// Leave both readers running so that the far end can answer control frames.
#[tokio::test(start_paused = true)]
async fn both_ways_work_after_45_s_without_payload() {
    for (name, place) in PLACES {
        let (ours, theirs) = tokio::io::duplex(HOLDS);
        let session = RelaySession::new(Stream::Plain(Box::new(ours)), Vec::new(), None, WRITE);
        let (mut read, mut write) = place(session);
        let (far_read, far_write) = tokio::io::split(theirs);
        let end = Arc::new(Far(Mutex::new(far_write)));
        let far = Arc::new(Mutex::new(Slow::new(Arc::new(vec![1, 2]), None)));
        let reader = tokio::spawn(end.clone().read(far_read, far.clone()));
        for byte in [1, 2] {
            timeout(STILL, async {
                write.write_all(&[byte]).await.unwrap();
                while far.lock().await.seen.bytes < usize::from(byte) {
                    assert!(!reader.is_finished(), "{name}: far reader stopped");
                    sleep(PACE).await;
                }
                assert!(end.write(OPCODE_BINARY, vec![byte]).await, "{name}");
                assert_eq!(read.read_u8().await.unwrap(), byte, "{name}");
            })
            .await
            .unwrap_or_else(|_| panic!("{name}: no round trip for byte {byte}"));
            if byte == 1 {
                assert!(timeout(Duration::from_secs(45), read.read_u8()).await.is_err(), "{name}: expected silence");
                assert_eq!(far.lock().await.seen.bytes, 1, "{name}");
            }
        }
        reader.abort();
        let _ = reader.await;
    }
}
