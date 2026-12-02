//! The queue's rule of what starts (T-1083), with no loop to end the calls:
//! [`MAX_QUEUE`] calls at most, [`QUEUE_BYTES`] of data at most, a call on
//! bytes that one in flight writes (or that it writes over one in flight)
//! waits, a handle that appends keeps its order, and a call on no open
//! handle is answered at once.

use std::path::PathBuf;

use russh_sftp::protocol::{FileAttributes, Open, OpenFlags, Packet, Read, StatusCode, Write};

use super::*;
use crate::server::sftp::CALL_LIMIT;

/// A directory of this test, removed at its end.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-sftp-queue-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("f"), vec![0u8; 1 << 20]).unwrap();
    Scratch(dir)
}

async fn opened(session: &mut Session, name: &str, pflags: OpenFlags) -> String {
    let open = Open { id: 1, filename: name.into(), pflags, attrs: FileAttributes::empty() };
    match session.answer(Packet::Open(open)).await {
        Packet::Handle(h) => h.handle,
        other => panic!("{other:?}"),
    }
}

fn read(handle: &str, offset: u64, len: u32) -> Io {
    Io::Read(Read { id: 7, handle: handle.into(), offset, len })
}

fn write(handle: &str, offset: u64, len: usize) -> Io {
    Io::Write(Write { id: 7, handle: handle.into(), offset, data: vec![1u8; len] })
}

/// A call of a row, made when the row runs.
type Make = Box<dyn Fn() -> Io>;

fn make(io: impl Fn() -> Io + 'static) -> Make {
    Box::new(io)
}

/// Whether `io` started (true) or waits (false); a reply at once fails.
fn starts(queue: &mut Queue, session: &Session, io: Io) -> bool {
    match queue.start(session, io) {
        Ok(None) => true,
        Ok(Some(reply)) => panic!("a reply at once: {reply:?}"),
        Err(_) => false,
    }
}

#[tokio::test]
async fn the_queue_takes_max_queue_calls_then_waits_until_one_ends() {
    let dir = scratch("full");
    let mut session = Session::new(dir.0.clone(), Worker::new(CALL_LIMIT));
    let h = opened(&mut session, "f", OpenFlags::READ).await;
    let mut queue = Queue::new();
    for n in 0..MAX_QUEUE as u64 {
        assert!(starts(&mut queue, &session, read(&h, n * 4096, 4096)), "call {n}");
    }
    assert!(!starts(&mut queue, &session, read(&h, 0, 10)), "a full queue takes no more");
    let done = queue.running.next().await.expect("a call ends");
    assert!(matches!(queue.finish(&mut session, done), Packet::Data(_)));
    assert!(starts(&mut queue, &session, read(&h, 0, 10)), "an end makes room for one");
    assert!(!starts(&mut queue, &session, read(&h, 0, 10)));
}

#[tokio::test]
async fn the_data_in_flight_is_bounded() {
    let dir = scratch("bytes");
    let mut session = Session::new(dir.0.clone(), Worker::new(CALL_LIMIT));
    let h = opened(&mut session, "f", OpenFlags::READ | OpenFlags::WRITE).await;
    let mut queue = Queue::new();
    let most = (QUEUE_BYTES / u64::from(MAX_READ)) as usize;
    for n in 0..most {
        let offset = n as u64 * u64::from(MAX_READ);
        assert!(starts(&mut queue, &session, write(&h, offset, MAX_READ as usize)), "write {n}");
    }
    let past = most as u64 * u64::from(MAX_READ);
    assert!(!starts(&mut queue, &session, write(&h, past, MAX_READ as usize)), "past {QUEUE_BYTES} bytes");
    // A read is counted by the length that it may give: one that fits starts.
    assert!(starts(&mut queue, &session, read(&h, past, 1024)));
}

/// Each row: the call in flight, the call that comes, and whether it starts.
#[tokio::test]
async fn a_call_waits_for_one_in_flight_on_its_bytes_where_one_of_them_writes() {
    let dir = scratch("clash");
    let mut session = Session::new(dir.0.clone(), Worker::new(CALL_LIMIT));
    let h = opened(&mut session, "f", OpenFlags::READ | OpenFlags::WRITE).await;
    let g = opened(&mut session, "f", OpenFlags::READ | OpenFlags::WRITE).await;
    let a = opened(&mut session, "f", OpenFlags::WRITE | OpenFlags::APPEND).await;
    let (h1, h2, g1, a1, a2) = (h.clone(), h, g, a.clone(), a.clone());
    let w = move |at: u64, len: usize| -> Make {
        let h = h1.clone();
        Box::new(move || write(&h, at, len))
    };
    let r = move |at: u64, len: u32| -> Make {
        let h = h2.clone();
        Box::new(move || read(&h, at, len))
    };
    let rows: Vec<(Make, Make, bool, &str)> = vec![
        (w(0, 1000), r(500, 100), false, "a read of bytes that a write in flight writes"),
        (w(0, 1000), r(1000, 100), true, "a read just past them"),
        (w(0, 1000), w(2000, 100), true, "a write to other bytes of the same handle"),
        (w(0, 1000), w(999, 2), false, "a write over one byte of a write in flight"),
        (r(0, 1000), w(500, 10), false, "a write of bytes that a read in flight reads"),
        (r(0, 1000), r(500, 100), true, "two reads of the same bytes"),
        (w(0, 1000), make(move || read(&g1, 0, 100)), true, "another handle, though the same file"),
        (make(move || write(&a1, 0, 10)), make(move || write(&a2, 5000, 10)), false, "an append, any offset"),
    ];
    for (first, then, expected, row) in rows {
        let mut queue = Queue::new();
        assert!(starts(&mut queue, &session, first()), "{row}: the first");
        assert_eq!(starts(&mut queue, &session, then()), expected, "{row}");
    }
    // With nothing in flight, any call starts.
    let mut queue = Queue::new();
    assert!(starts(&mut queue, &session, write(&a, 0, 10)));
}

#[tokio::test]
async fn a_call_on_no_open_handle_is_answered_at_once() {
    let dir = scratch("none");
    let session = Session::new(dir.0.clone(), Worker::new(CALL_LIMIT));
    let mut queue = Queue::new();
    match queue.start(&session, read("9", 0, 10)) {
        Ok(Some(Packet::Status(s))) => {
            assert_eq!((s.id, s.status_code), (7, StatusCode::Failure));
            assert!(s.error_message.contains("no open file"), "{}", s.error_message);
        }
        Ok(other) => panic!("{other:?}"),
        Err(_) => panic!("it waits"),
    }
    assert!(queue.is_empty());
}

/// One packet to the loop.
async fn put(to: &mut (impl AsyncWrite + Unpin), packet: Packet) {
    use tokio::io::AsyncWriteExt as _;
    to.write_all(&Bytes::try_from(packet).unwrap()).await.unwrap();
}

/// One packet from the loop.
async fn take(from: &mut (impl AsyncRead + Unpin)) -> Packet {
    use tokio::io::AsyncReadExt as _;
    tokio::time::timeout(Duration::from_secs(10), async {
        let len = from.read_u32().await.unwrap();
        let mut body = vec![0u8; len as usize];
        from.read_exact(&mut body).await.unwrap();
        Packet::try_from(&mut Bytes::from(body)).unwrap()
    })
    .await
    .expect("a reply in time")
}

/// The loop over a pipe, after its version exchange, and `name` opened with
/// `pflags`: the client's ends and the handle.
async fn session_with(
    dir: &Scratch,
    name: &str,
    pflags: OpenFlags,
) -> (impl AsyncRead + Unpin, impl AsyncWrite + Unpin, String) {
    let (near, far) = tokio::io::duplex(1 << 20);
    let (input, output) = tokio::io::split(far);
    tokio::spawn(serve(input, output, dir.0.clone(), CALL_LIMIT));
    let (mut from, mut to) = tokio::io::split(near);
    let init = russh_sftp::protocol::Init { version: 3, extensions: Default::default() };
    put(&mut to, Packet::Init(init)).await;
    assert!(matches!(take(&mut from).await, Packet::Version(_)));
    let open = Open { id: 1, filename: name.into(), pflags, attrs: FileAttributes::empty() };
    put(&mut to, Packet::Open(open)).await;
    match take(&mut from).await {
        Packet::Handle(h) => (from, to, h.handle),
        other => panic!("{other:?}"),
    }
}

/// A write and then a read of the same bytes, 32 times, each sent before
/// any reply is read: each read gives the bytes of the write just before
/// it, never an older or a later one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_read_sent_behind_a_write_of_its_bytes_sees_that_write() {
    let dir = scratch("order");
    let (mut from, mut to, h) = session_with(&dir, "f", OpenFlags::READ | OpenFlags::WRITE).await;
    for k in 0..32u32 {
        let write = Write { id: 2 * k, handle: h.clone(), offset: 0, data: vec![k as u8; 4096] };
        put(&mut to, Packet::Write(write)).await;
        put(&mut to, Packet::Read(Read { id: 2 * k + 1, handle: h.clone(), offset: 0, len: 4096 })).await;
    }
    for _ in 0..64 {
        match take(&mut from).await {
            Packet::Status(s) => assert_eq!(s.status_code, StatusCode::Ok, "write {}: {s:?}", s.id),
            Packet::Data(d) => {
                let k = (d.id - 1) / 2;
                assert!(d.data == vec![k as u8; 4096], "the read {} gave another write's bytes", d.id);
            }
            other => panic!("{other:?}"),
        }
    }
}

/// A handle opened to write alone has no read: its read is refused with
/// EBADF's status (no such file), as sftp-server's, and the order of the
/// queue has no part in it (the first run of `serve_sftp`'s test of many
/// requests met this, from a handle that the test opened to write alone).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_read_of_a_handle_opened_to_write_alone_is_refused() {
    let dir = scratch("wronly");
    let (mut from, mut to, h) = session_with(&dir, "f", OpenFlags::WRITE).await;
    put(&mut to, Packet::Read(Read { id: 2, handle: h, offset: 0, len: 10 })).await;
    match take(&mut from).await {
        Packet::Status(s) => assert_eq!((s.id, s.status_code), (2, StatusCode::NoSuchFile), "{s:?}"),
        other => panic!("{other:?}"),
    }
}
