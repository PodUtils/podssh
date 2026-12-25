//! What a mux and its helper on the machine say to each other over one
//! session, and the streams in it. A frame is its kind (one byte), a number
//! (four bytes, big-endian), the length of its payload (four bytes) and the
//! payload. Each stream has a window of its own each way: who takes its bytes
//! opens it again, so a slow program holds its own stream only, and no byte
//! is ever dropped for one that does not fit.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, Semaphore};

/// The version of the frames.
pub(super) const VERSION: &str = "1";
/// The largest payload.
const MOST: usize = 64 * 1024;
/// The bytes of a stream that may be on their way or wait for their reader.
pub(super) const WINDOW: usize = 2 << 20;
/// The size of each read of a stream's local side.
const PIECE: usize = 32 * 1024;
const HEAD: usize = 9;

/// The kinds. The mux gives even numbers, the helper odd ones.
pub(super) mod kind {
    /// The helper is there: its version, its mark, its name.
    pub const HELLO: u8 = b'H';
    /// Listen on a loopback port (four bytes), and the answer with the port.
    pub const LISTEN: u8 = b'L';
    pub const LISTENS: u8 = b'l';
    /// End that listener, and the answer once its port is free.
    pub const UNLISTEN: u8 = b'U';
    pub const UNLISTENED: u8 = b'u';
    /// A connection came: its listener, its port there, its address.
    pub const CAME: u8 = b'O';
    /// Connect to a loopback port (four bytes and the host), and the answer.
    pub const CONNECT: u8 = b'C';
    pub const CONNECTED: u8 = b'c';
    /// No: `u` in use, `a` not allowed, `o` other, and why in words.
    pub const NO: u8 = b'N';
    pub const DATA: u8 = b'D';
    pub const EOF: u8 = b'E';
    /// The stream is over, for both ways.
    pub const CLOSE: u8 = b'X';
    /// The reader took that many bytes (four bytes).
    pub const TOOK: u8 = b'W';
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Frame {
    pub kind: u8,
    pub number: u32,
    pub data: Vec<u8>,
}

pub(super) fn frame(kind: u8, number: u32, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEAD + data.len());
    out.push(kind);
    out.extend(number.to_be_bytes());
    out.extend((data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    out
}

/// The number at the start of `data`, and the rest.
pub(super) fn number(data: &[u8]) -> Option<(u32, &[u8])> {
    let (head, rest) = data.split_first_chunk::<4>()?;
    Some((u32::from_be_bytes(*head), rest))
}

/// The first whole frame of `buf`, taken out of it; `None` while it is not
/// whole, and an error for a length that no frame has: the other end speaks
/// something else.
pub(super) fn take(buf: &mut Vec<u8>) -> io::Result<Option<Frame>> {
    let Some(head) = buf.first_chunk::<HEAD>() else { return Ok(None) };
    let word = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let (kind, number, len) = (head[0], word(1), word(5) as usize);
    if len > MOST {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("a frame of {len} bytes")));
    }
    if buf.len() < HEAD + len {
        return Ok(None);
    }
    let data = buf[HEAD..HEAD + len].to_vec();
    buf.drain(..HEAD + len);
    Ok(Some(Frame { kind, number, data }))
}

struct Entry {
    /// Bytes for the local side; `None` is their end.
    queue: mpsc::UnboundedSender<Option<Vec<u8>>>,
    /// What the other end still takes.
    credit: Arc<Semaphore>,
    /// What we still take of it.
    room: usize,
}

/// What a stream's own task holds of it.
pub(super) struct Stream {
    pub number: u32,
    queued: mpsc::UnboundedReceiver<Option<Vec<u8>>>,
    credit: Arc<Semaphore>,
}

/// One end of the wire: what goes out, and the streams that are open.
pub(super) struct Mux {
    pub out: mpsc::Sender<Vec<u8>>,
    streams: Mutex<HashMap<u32, Entry>>,
}

impl Mux {
    pub(super) fn new(out: mpsc::Sender<Vec<u8>>) -> Arc<Mux> {
        Arc::new(Mux { out, streams: Mutex::default() })
    }

    fn streams(&self) -> MutexGuard<'_, HashMap<u32, Entry>> {
        self.streams.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Say `kind`; false once nobody hears it.
    pub(super) async fn say(&self, kind: u8, number: u32, data: &[u8]) -> bool {
        self.out.send(frame(kind, number, data)).await.is_ok()
    }

    /// Stream `number` is open from now on: what comes for it is kept until
    /// [`Mux::carry`] takes it.
    pub(super) fn open(&self, number: u32) -> Stream {
        let (queue, queued) = mpsc::unbounded_channel();
        let credit = Arc::new(Semaphore::new(WINDOW));
        self.streams().insert(number, Entry { queue, credit: credit.clone(), room: WINDOW });
        Stream { number, queued, credit }
    }

    pub(super) fn forget(&self, number: u32) {
        if let Some(entry) = self.streams().remove(&number) {
            entry.credit.close();
        }
    }

    /// Each stream ends: the wire is gone.
    pub(super) fn end(&self) {
        self.streams().drain().for_each(|(_, entry)| entry.credit.close());
    }

    /// A frame of a stream; false where it is none, or breaks the rules.
    pub(super) fn arrives(&self, frame: Frame) -> bool {
        let mut streams = self.streams();
        if !matches!(frame.kind, kind::DATA | kind::EOF | kind::CLOSE | kind::TOOK) {
            return false;
        }
        // One that ended here meanwhile.
        let Some(entry) = streams.get_mut(&frame.number) else { return true };
        match frame.kind {
            kind::DATA => {
                let Some(room) = entry.room.checked_sub(frame.data.len()) else { return false };
                entry.room = room;
                let _ = entry.queue.send(Some(frame.data));
            }
            kind::EOF => drop(entry.queue.send(None)),
            kind::TOOK => {
                let took = number(&frame.data).map_or(0, |(took, _)| took as usize);
                if took > WINDOW || entry.credit.available_permits() + took > WINDOW {
                    return false;
                }
                entry.credit.add_permits(took);
            }
            _ => {
                if let Some(entry) = streams.remove(&frame.number) {
                    entry.credit.close();
                }
            }
        }
        true
    }

    /// Carry `stream` to and from its local side until both ways ended or one
    /// side is gone.
    pub(super) async fn carry<R, W>(&self, stream: Stream, mut read: R, mut write: W)
    where
        R: AsyncRead + Unpin,
        W: AsyncWrite + Unpin,
    {
        let Stream { number, mut queued, credit } = stream;
        let down = async {
            let mut took = 0;
            while let Some(piece) = queued.recv().await {
                let Some(piece) = piece else {
                    return write.shutdown().await;
                };
                write.write_all(&piece).await?;
                took += piece.len();
                if took >= WINDOW / 4 {
                    if let Some(entry) = self.streams().get_mut(&number) {
                        entry.room += took;
                    }
                    self.say(kind::TOOK, number, &(took as u32).to_be_bytes()).await;
                    took = 0;
                }
            }
            Err(io::ErrorKind::ConnectionReset.into())
        };
        let up = async {
            let mut buf = vec![0; PIECE];
            loop {
                let n = read.read(&mut buf).await?;
                if n == 0 {
                    self.say(kind::EOF, number, &[]).await;
                    return Ok(());
                }
                let permit = credit.acquire_many(n as u32).await.map_err(|_| io::ErrorKind::ConnectionReset)?;
                permit.forget();
                self.say(kind::DATA, number, &buf[..n]).await;
            }
        };
        let _: io::Result<((), ())> = tokio::try_join!(down, up);
        self.forget(number);
        self.say(kind::CLOSE, number, &[]).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_comes_back_whole_and_a_wrong_one_is_an_error() {
        let frames = [(kind::DATA, 7, vec![1; 300]), (kind::EOF, 0, vec![]), (kind::TOOK, u32::MAX, vec![0, 0, 1, 0])];
        let mut bytes: Vec<u8> = frames.iter().flat_map(|(k, n, d)| frame(*k, *n, d)).collect();
        let mut buf = Vec::new();
        let mut got = Vec::new();
        for byte in bytes.drain(..) {
            buf.push(byte);
            got.extend(take(&mut buf).unwrap());
        }
        let want: Vec<Frame> = frames.map(|(kind, number, data)| Frame { kind, number, data }).into();
        assert!(got == want && buf.is_empty());
        assert!(take(&mut b"Welcome to box".to_vec()).is_err(), "the words of a login shell");
    }

    /// A program that takes nothing stops its own stream at the window; the
    /// other stream of the wire goes on, and no byte of either is lost.
    #[tokio::test(start_paused = true)]
    async fn a_slow_stream_holds_no_other_and_loses_nothing() {
        let (left_out, mut to_right) = mpsc::channel(4);
        let (right_out, mut to_left) = mpsc::channel(4);
        let (left, right) = (Mux::new(left_out), Mux::new(right_out));
        for (mux, mut rx) in [(right.clone(), &mut to_right), (left.clone(), &mut to_left)].map(|(m, r)| {
            let (_, empty) = mpsc::channel(1);
            (m, std::mem::replace(r, empty))
        }) {
            tokio::spawn(async move {
                while let Some(mut bytes) = rx.recv().await {
                    assert!(mux.arrives(take(&mut bytes).unwrap().unwrap()));
                }
            });
        }
        let mut ends = Vec::new();
        for number in [2, 4] {
            let (near, theirs) = tokio::io::duplex(1 << 10);
            let (far, ours) = tokio::io::duplex(1 << 10);
            for (mux, side) in [(left.clone(), theirs), (right.clone(), ours)] {
                let stream = mux.open(number);
                let (read, write) = tokio::io::split(side);
                tokio::spawn(async move { mux.carry(stream, read, write).await });
            }
            ends.push((near, far));
        }
        let (mut fast, mut slow) = (ends.pop().unwrap(), ends.pop().unwrap());
        let data: Vec<u8> = (0..WINDOW * 3).map(|n| (n % 251) as u8).collect();
        let sent = data.clone();
        let stuck = tokio::spawn(async move {
            slow.0.write_all(&sent).await.unwrap();
            slow.0.shutdown().await.unwrap();
            slow.0
        });
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        assert!(!stuck.is_finished(), "a window holds it back");
        fast.0.write_all(b"beside").await.unwrap();
        fast.0.shutdown().await.unwrap();
        let mut got = String::new();
        fast.1.read_to_string(&mut got).await.unwrap();
        assert_eq!(got, "beside");
        let mut got = Vec::new();
        slow.1.read_to_end(&mut got).await.unwrap();
        assert!(got == data, "{} of {} bytes", got.len(), data.len());
        stuck.await.unwrap();
    }
}
