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
use tokio::sync::{mpsc, oneshot, Semaphore};

/// The version of the frames.
pub(super) const VERSION: &str = "1";
/// The largest payload.
const MOST: usize = 64 * 1024;
/// The bytes of a stream that may be on their way or wait for their reader.
pub(super) const WINDOW: usize = 2 << 20;
/// The size of each read of a stream's local side.
const PIECE: usize = 32 * 1024;
/// The streams that the other end may have open at once.
const STREAMS_MOST: usize = 1024;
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
    /// The end of its bytes came: none may follow.
    whole: bool,
    /// Its drop tells the stream's task that the other end closed it.
    _here: oneshot::Sender<()>,
}

/// What a stream's own task holds of it.
pub(super) struct Stream {
    pub number: u32,
    queued: mpsc::UnboundedReceiver<Option<Vec<u8>>>,
    credit: Arc<Semaphore>,
    closed: oneshot::Receiver<()>,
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
        let (entry, stream) = made(number);
        self.streams().insert(number, entry);
        stream
    }

    /// Stream `number`, which the other end opened: none where it breaks the
    /// rules, with a number of ours or of a stream that is open.
    pub(super) fn opened(&self, number: u32) -> Option<Stream> {
        let mut streams = self.streams();
        if number.is_multiple_of(2) || streams.contains_key(&number) {
            return None;
        }
        let (entry, stream) = made(number);
        streams.insert(number, entry);
        Some(stream)
    }

    /// Whether the other end has as many streams open as it may.
    pub(super) fn is_full(&self) -> bool {
        self.streams().len() >= STREAMS_MOST
    }

    /// Say that `number` is over, with no wait; false where the wire is so
    /// full that it cannot be said.
    pub(super) fn turns_away(&self, number: u32) -> bool {
        self.out.try_send(frame(kind::CLOSE, number, &[])).is_ok()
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
            // What waits is bounded by the bytes alone, so each piece has some.
            kind::DATA if frame.data.is_empty() || entry.whole => return false,
            kind::DATA => {
                let Some(room) = entry.room.checked_sub(frame.data.len()) else { return false };
                entry.room = room;
                let _ = entry.queue.send(Some(frame.data));
            }
            kind::EOF if entry.whole => return false,
            kind::EOF => {
                entry.whole = true;
                let _ = entry.queue.send(None);
            }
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
        let Stream { number, mut queued, credit, mut closed } = stream;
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
                // Closed by the other end: nobody takes this way's bytes any
                // more. What came before still goes to the local side.
                let n = tokio::select! {
                    n = read.read(&mut buf) => n?,
                    _ = &mut closed => return Ok(()),
                };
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

fn made(number: u32) -> (Entry, Stream) {
    let ((queue, queued), (here, closed)) = (mpsc::unbounded_channel(), oneshot::channel());
    let credit = Arc::new(Semaphore::new(WINDOW));
    let entry = Entry { queue, credit: credit.clone(), room: WINDOW, whole: false, _here: here };
    (entry, Stream { number, queued, credit, closed })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames that would cost memory with no byte of the window, and a stream
    /// that would take the place of another one.
    #[test]
    fn the_other_end_cannot_fill_the_memory_or_take_a_stream() {
        let mux = Mux::new(mpsc::channel(4).0);
        let _stream = mux.opened(7).expect("a stream of the helper");
        assert!(mux.opened(7).is_none() && mux.opened(8).is_none(), "an open one, and a number of the mux");
        let says = |kind, data: &[u8]| mux.arrives(Frame { kind, number: 7, data: data.to_vec() });
        assert!(says(kind::DATA, b"x") && !says(kind::DATA, b""), "a piece with no byte");
        assert!(says(kind::EOF, b"") && !says(kind::EOF, b"") && !says(kind::DATA, b"x"), "after the end");
        let _more: Vec<_> = (0..STREAMS_MOST as u32).filter_map(|n| mux.opened(101 + 2 * n)).collect();
        assert!(mux.is_full());
    }

    /// The other end ends its bytes and then closes the stream: the local side
    /// gets all of them, and its quiet connection is let go.
    #[tokio::test(start_paused = true)]
    async fn a_close_after_the_end_of_the_bytes_ends_a_quiet_stream() {
        let (out, _outs) = mpsc::channel(4);
        let mux = Mux::new(out);
        let stream = mux.opened(1).unwrap();
        let (mut near, far) = tokio::io::duplex(64);
        let (read, write) = tokio::io::split(far);
        let carrying = tokio::spawn({
            let mux = mux.clone();
            async move { mux.carry(stream, read, write).await }
        });
        for (kind, data) in [(kind::DATA, &b"last"[..]), (kind::EOF, b""), (kind::CLOSE, b"")] {
            assert!(mux.arrives(Frame { kind, number: 1, data: data.to_vec() }));
        }
        let mut got = String::new();
        near.read_to_string(&mut got).await.unwrap();
        assert_eq!(got, "last");
        tokio::time::timeout(std::time::Duration::from_secs(5), carrying).await.expect("it ended").unwrap();
    }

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
