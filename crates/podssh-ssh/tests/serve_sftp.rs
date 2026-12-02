//! The SFTP server of `podssh serve` (T-112) with podssh's own SFTP client
//! over russh's client and a pipe: 5,000,000 bytes up and back with equal
//! SHA-256 digests; a relative path starts at `HOME`; mkdir, rename over a
//! name (posix-rename), a listing, a link, remove and rmdir; each refusal with
//! its code and words; the bound of open handles; a FIFO with no writer fails
//! within the time limit, and the session goes on. The same against OpenSSH's
//! `sftp`: `podssh-cli`'s `tests/serve_sftp_openssh.rs`.
//!
//! The queue of T-1083, over a pipe in packets: 200 writes and 200 reads at
//! once, in a shuffled order, each answered once with its id and its bytes;
//! a client that takes no reply finds the server reading no more than its
//! queue and the pipes hold, and each request is answered once it reads.
//! The rule of the window's growth, a row for each case.

#![cfg(unix)]

mod cleanup;

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;

use podssh_ssh::keygen::{self, KeyKind};
use podssh_ssh::russh::keys::{PrivateKey, PrivateKeyWithHashAlg};
use podssh_ssh::russh::{self, client, ChannelMsg};
use podssh_ssh::server::sftp::{serve, CALL_LIMIT, MAX_HANDLES, MAX_QUEUE};
use podssh_ssh::server::window::{target, CAP, START};
use podssh_ssh::server::{self, Authorized, Settings};
use podssh_ssh::sftp::{FileAttributes, Limits, OpenFlags, Sftp, SftpError};
use russh_sftp::protocol as wire;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// A bound on each wait.
const LIMIT: Duration = Duration::from_secs(30);

fn key() -> PrivateKey {
    keygen::generate(KeyKind::Ed25519, "test").unwrap()
}

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-serve-sftp-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir.canonicalize().unwrap()
}

/// serve's settings with `home` as its HOME.
fn settings(home: &Path) -> Settings {
    let base: Vec<(OsString, OsString)> = vec![("HOME".into(), home.as_os_str().to_os_string())];
    Settings { base_env: Some(base), ..Settings::default() }
}

struct Trusting;

impl client::Handler for Trusting {
    type Error = russh::Error;

    async fn check_server_key(&mut self, _key: &russh::keys::PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

/// A logged-in connection to a new server with `settings`.
async fn connect(settings: Settings) -> client::Handle<Trusting> {
    // Room for a batch of each end: two russh loops on a pipe of 64 KiB
    // stop each other (T-772).
    let (near, far) = tokio::io::duplex(1 << 22);
    let login = key();
    let mut authorized = Authorized::new();
    authorized.add(login.public_key().key_data().clone());
    tokio::spawn(server::serve_with(far, key(), Arc::new(authorized), Arc::new(settings)));
    let mut handle = client::connect_stream(Arc::new(client::Config::default()), near, Trusting).await.unwrap();
    let login = PrivateKeyWithHashAlg::new(Arc::new(login), None);
    assert!(handle.authenticate_publickey("anyone", login).await.unwrap().success());
    handle
}

/// An SFTP session on a new channel of `handle`, once the server said yes.
async fn sftp(handle: &client::Handle<Trusting>) -> Sftp {
    let mut channel = handle.channel_open_session().await.unwrap();
    channel.request_subsystem(true, "sftp").await.unwrap();
    let granted = tokio::time::timeout(LIMIT, async {
        loop {
            match channel.wait().await {
                Some(ChannelMsg::Success) => return true,
                Some(ChannelMsg::Failure) | None => return false,
                Some(_) => {}
            }
        }
    })
    .await
    .expect("an answer to the subsystem request");
    assert!(granted, "the sftp subsystem must be served");
    tokio::time::timeout(LIMIT, Sftp::over(channel.into_stream(), Limits::default()))
        .await
        .expect("the version exchange in time")
        .unwrap()
}

fn digest(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_goes_up_and_comes_back_whole() {
    let home = scratch("whole");
    let handle = connect(settings(&home)).await;
    let sftp = sftp(&handle).await;
    let sent: Vec<u8> = (0..5_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::TRUNCATE;
    let file = sftp.open_file("up.bin", flags, FileAttributes::empty()).await.unwrap();
    sftp.write(&file, 0, &sent).await.unwrap();
    assert!(sftp.fsync(&file).await.unwrap(), "fsync@openssh.com is served");
    sftp.close(&file).await.unwrap();
    // A relative path is under HOME.
    let landed = std::fs::read(home.join("up.bin")).unwrap();
    assert_eq!(landed.len(), sent.len());
    assert_eq!(digest(&landed), digest(&sent), "the file arrived changed");
    let file =
        sftp.open_file(&home.join("up.bin").to_string_lossy(), OpenFlags::READ, FileAttributes::empty()).await.unwrap();
    let mut back = Vec::new();
    while let Some(part) = sftp.read(&file, back.len() as u64, sftp.read_len()).await.unwrap() {
        back.extend_from_slice(&part);
    }
    sftp.close(&file).await.unwrap();
    assert_eq!(digest(&back), digest(&sent), "the file came back changed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_step_of_a_session_works_on_the_paths_given() {
    let home = scratch("steps");
    std::fs::write(home.join("a.txt"), b"A").unwrap();
    std::fs::write(home.join("b.txt"), b"B").unwrap();
    let handle = connect(settings(&home)).await;
    let sftp = sftp(&handle).await;
    assert_eq!(PathBuf::from(sftp.realpath(".").await.unwrap()), home);
    sftp.mkdir("dir", FileAttributes { permissions: Some(0o750), ..FileAttributes::empty() }).await.unwrap();
    // The mode asked for, under the process's umask.
    let mode = std::fs::metadata(home.join("dir")).unwrap().permissions().mode() & 0o777;
    assert!(mode & !0o750 == 0 && mode & 0o700 == 0o700, "{mode:o}");
    // Over an existing name: posix-rename@openssh.com.
    sftp.rename("a.txt", "b.txt").await.unwrap();
    assert_eq!(std::fs::read(home.join("b.txt")).unwrap(), b"A");
    sftp.rename("b.txt", "dir/c.txt").await.unwrap();
    sftp.symlink("dir/link", "c.txt").await.unwrap();
    assert_eq!(sftp.readlink("dir/link").await.unwrap(), "c.txt");
    assert_eq!(sftp.stat("dir/link").await.unwrap().size, Some(1));
    assert!(sftp.lstat("dir/link").await.unwrap().is_symlink());
    let mut names: Vec<String> = sftp.read_dir("dir").await.unwrap().into_iter().map(|e| e.name).collect();
    names.sort();
    assert_eq!(names, vec![".", "..", "c.txt", "link"]);
    let listed = sftp.read_dir("dir").await.unwrap();
    let line = &listed.iter().find(|e| e.name == "c.txt").unwrap().longname;
    assert!(line.starts_with("-rw") && line.ends_with(" c.txt"), "{line}");
    sftp.setstat(
        "dir/c.txt",
        FileAttributes { mtime: Some(1_000_000_000), atime: Some(1_000_000_000), ..FileAttributes::empty() },
    )
    .await
    .unwrap();
    assert_eq!(sftp.stat("dir/c.txt").await.unwrap().mtime, Some(1_000_000_000));
    sftp.remove("dir/link").await.unwrap();
    sftp.remove("dir/c.txt").await.unwrap();
    sftp.rmdir("dir").await.unwrap();
    assert!(!home.join("dir").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_refusal_has_its_code_and_its_words() {
    let home = scratch("refusals");
    let handle = connect(settings(&home)).await;
    let sftp = sftp(&handle).await;
    let missing = sftp.stat("absent").await.unwrap_err();
    assert!(missing.is_missing(), "{missing:?}");
    let SftpError::Status { message, .. } = &missing else { panic!("{missing:?}") };
    assert!(message.contains("absent") && message.contains("No such file"), "{message}");
    std::fs::write(home.join("x"), b"x").unwrap();
    std::fs::create_dir(home.join("full")).unwrap();
    std::fs::write(home.join("full/f"), b"f").unwrap();
    let busy = sftp.rmdir("full").await.unwrap_err();
    assert!(matches!(busy, SftpError::Status { code: 4, .. }), "{busy:?}");
    // SAFETY: geteuid has no precondition.
    if unsafe { libc::geteuid() } != 0 {
        std::fs::set_permissions(home.join("x"), std::fs::Permissions::from_mode(0o0)).unwrap();
        let denied = sftp.open_file("x", OpenFlags::READ, FileAttributes::empty()).await.unwrap_err();
        assert!(matches!(denied, SftpError::Status { code: 3, .. }), "{denied:?}");
    }
    // An extension that the server does not name.
    let other = sftp.hardlink("x", "y").await.unwrap_err();
    assert!(matches!(other, SftpError::Status { code: 8, .. }), "{other:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_open_handles_are_bounded() {
    let home = scratch("handles");
    std::fs::write(home.join("f"), b"f").unwrap();
    let handle = connect(settings(&home)).await;
    let sftp = sftp(&handle).await;
    let mut open = Vec::new();
    for _ in 0..MAX_HANDLES {
        open.push(sftp.open_file("f", OpenFlags::READ, FileAttributes::empty()).await.unwrap());
    }
    // podssh's client reads the bound of `limits@openssh.com` and refuses
    // the 257th itself; another client gets the server's own refusal
    // (`the_handles_are_bounded_and_a_close_makes_room`, in the server's tests).
    let refused = sftp.open_file("f", OpenFlags::READ, FileAttributes::empty()).await.unwrap_err();
    match &refused {
        SftpError::Status { code: 4, message, .. } => assert!(message.contains("256"), "{message}"),
        other => assert!(format!("{other:?}").contains("handle limit"), "{other:?}"),
    }
    sftp.close(&open.remove(0)).await.unwrap();
    sftp.open_file("f", OpenFlags::READ, FileAttributes::empty()).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fifo_with_no_writer_fails_within_the_limit_and_the_session_goes_on() {
    let home = scratch("fifo");
    let fifo = std::ffi::CString::new(home.join("fifo").as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let limit = Duration::from_secs(1);
    let handle = connect(Settings { sftp_limit: Some(limit), ..settings(&home) }).await;
    let sftp = sftp(&handle).await;
    let started = Instant::now();
    let stuck = sftp.open_file("fifo", OpenFlags::READ, FileAttributes::empty()).await.unwrap_err();
    let waited = started.elapsed();
    let SftpError::Status { code: 4, message, .. } = &stuck else { panic!("{stuck:?}") };
    assert!(message.contains("no answer within"), "{message}");
    assert!(waited < limit + Duration::from_secs(5), "{waited:?}");
    assert_eq!(PathBuf::from(sftp.realpath("").await.unwrap()), home, "the session goes on");
}

/// One packet to the server.
async fn put<W: AsyncWrite + Unpin>(to: &mut W, packet: wire::Packet) {
    to.write_all(&Bytes::try_from(packet).unwrap()).await.unwrap();
}

/// One packet from the server.
async fn take<R: AsyncRead + Unpin>(from: &mut R) -> wire::Packet {
    tokio::time::timeout(LIMIT, async {
        let len = from.read_u32().await.unwrap();
        let mut body = vec![0u8; len as usize];
        from.read_exact(&mut body).await.unwrap();
        wire::Packet::try_from(&mut Bytes::from(body)).unwrap()
    })
    .await
    .expect("a reply in time")
}

/// The version exchange, then a file opened with `pflags`: its handle.
async fn start<W, R>(to: &mut W, from: &mut R, name: &str, pflags: wire::OpenFlags) -> String
where
    W: AsyncWrite + Unpin,
    R: AsyncRead + Unpin,
{
    put(to, wire::Packet::Init(wire::Init { version: 3, extensions: Default::default() })).await;
    assert!(matches!(take(from).await, wire::Packet::Version(_)));
    let open = wire::Open { id: 1, filename: name.into(), pflags, attrs: wire::FileAttributes::empty() };
    put(to, wire::Packet::Open(open)).await;
    match take(from).await {
        wire::Packet::Handle(h) => h.handle,
        other => panic!("{other:?}"),
    }
}

/// The bytes of piece `n`: each piece its own.
fn piece(n: u32) -> Vec<u8> {
    (0..PIECE as u32).map(|i| i.wrapping_add(n.wrapping_mul(97)) as u8).collect()
}

const PIECE: usize = 32 * 1024;

/// The replies of `count` requests, by id, each id once.
async fn replies<R: AsyncRead + Unpin>(from: &mut R, count: u32) -> std::collections::BTreeMap<u32, wire::Packet> {
    let mut got = std::collections::BTreeMap::new();
    for _ in 0..count {
        let reply = take(from).await;
        let id = match &reply {
            wire::Packet::Status(s) => s.id,
            wire::Packet::Data(d) => d.id,
            other => panic!("not a reply of a read or a write: {other:?}"),
        };
        assert!(got.insert(id, reply).is_none(), "the id {id} was answered twice");
    }
    got
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn many_requests_in_flight_are_answered_each_with_its_id_and_its_bytes() {
    const N: u32 = 200;
    let home = scratch("flight");
    let (near, far) = tokio::io::duplex(1 << 22);
    let (input, output) = tokio::io::split(far);
    let server = tokio::spawn(serve(input, output, home.clone(), CALL_LIMIT));
    let (mut from, mut to) = tokio::io::split(near);
    // Read and write: the reads below go to the same handle, and a handle
    // opened to write alone refuses a read (EBADF, as sftp-server's does).
    let flags = wire::OpenFlags::READ | wire::OpenFlags::WRITE | wire::OpenFlags::CREATE | wire::OpenFlags::TRUNCATE;
    let h = start(&mut to, &mut from, "pieces.bin", flags).await;
    // Each piece at its place, in a shuffled order (7919 is prime to 200),
    // all sent before any reply is read.
    let order: Vec<u32> = (0..N).map(|i| (i * 7919) % N).collect();
    let (handle, sent) = (h.clone(), order.clone());
    let sender = tokio::spawn(async move {
        for (n, &p) in sent.iter().enumerate() {
            let offset = u64::from(p) * PIECE as u64;
            let write = wire::Write { id: 1000 + n as u32, handle: handle.clone(), offset, data: piece(p) };
            put(&mut to, wire::Packet::Write(write)).await;
        }
        to
    });
    let got = replies(&mut from, N).await;
    let mut to = sender.await.unwrap();
    assert_eq!(got.keys().copied().collect::<Vec<_>>(), (1000..1000 + N).collect::<Vec<_>>());
    for (id, reply) in &got {
        assert!(matches!(reply, wire::Packet::Status(s) if s.status_code == wire::StatusCode::Ok), "{id}: {reply:?}");
    }
    let whole: Vec<u8> = (0..N).flat_map(piece).collect();
    assert_eq!(digest(&std::fs::read(home.join("pieces.bin")).unwrap()), digest(&whole), "each piece at its place");
    // Reads of each piece, shuffled, all sent before any reply is read.
    let (handle, sent) = (h.clone(), order.clone());
    let sender = tokio::spawn(async move {
        for (n, &p) in sent.iter().enumerate() {
            let offset = u64::from(p) * PIECE as u64;
            let read = wire::Read { id: 5000 + n as u32, handle: handle.clone(), offset, len: PIECE as u32 };
            put(&mut to, wire::Packet::Read(read)).await;
        }
        to
    });
    let got = replies(&mut from, N).await;
    let mut to = sender.await.unwrap();
    for (n, &p) in order.iter().enumerate() {
        match &got[&(5000 + n as u32)] {
            wire::Packet::Data(d) => assert!(d.data == piece(p), "the read {n} gave another piece's bytes"),
            other => panic!("{n}: {other:?}"),
        }
    }
    put(&mut to, wire::Packet::Close(wire::Close { id: 9, handle: h })).await;
    let closed = take(&mut from).await;
    assert!(matches!(&closed, wire::Packet::Status(s) if s.id == 9 && s.status_code == wire::StatusCode::Ok));
    // The end of the input: a half of a split pipe closes nothing when it is
    // dropped while the other half lives, so it shuts its side down.
    to.shutdown().await.unwrap();
    let ended = tokio::time::timeout(LIMIT, server).await.expect("the end in time").unwrap();
    assert_eq!(ended, Ok(()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_that_takes_no_reply_finds_the_server_reading_no_more() {
    const N: u32 = 400;
    let home = scratch("backpressure");
    // Requests on a pipe of two pieces; replies on one of 17 statuses.
    let (mut to, server_in) = tokio::io::duplex(64 * 1024);
    let (server_out, mut from) = tokio::io::duplex(512);
    let server = tokio::spawn(serve(server_in, server_out, home.clone(), CALL_LIMIT));
    let h = start(&mut to, &mut from, "held.bin", wire::OpenFlags::WRITE | wire::OpenFlags::CREATE).await;
    let sent = Arc::new(AtomicUsize::new(0));
    let (handle, count) = (h.clone(), sent.clone());
    let sender = tokio::spawn(async move {
        for n in 0..N {
            let offset = u64::from(n) * PIECE as u64;
            let write = wire::Write { id: n, handle: handle.clone(), offset, data: piece(n) };
            put(&mut to, wire::Packet::Write(write)).await;
            count.fetch_add(1, Ordering::SeqCst);
        }
        to
    });
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let held = sent.load(Ordering::SeqCst);
    assert!(held < N as usize, "the server took each request with no reply read: {held}");
    // The queue, the pipes (2 requests in, 17 replies out), the buffer of
    // the input (3) and one request that waits: 40 past the queue at most.
    assert!(held <= MAX_QUEUE + 40, "{held} requests taken with no reply read: past a queue of {MAX_QUEUE}");
    // Once the replies are read, the rest comes in, and each is answered.
    let got = replies(&mut from, N).await;
    let mut to = sender.await.unwrap();
    assert_eq!(got.keys().copied().collect::<Vec<_>>(), (0..N).collect::<Vec<_>>());
    assert!(got.values().all(|r| matches!(r, wire::Packet::Status(s) if s.status_code == wire::StatusCode::Ok)));
    assert_eq!(std::fs::metadata(home.join("held.bin")).unwrap().len(), u64::from(N) * PIECE as u64);
    put(&mut to, wire::Packet::Close(wire::Close { id: N, handle: h })).await;
    assert!(matches!(take(&mut from).await, wire::Packet::Status(s) if s.id == N));
    drop(to);
    let ended = tokio::time::timeout(LIMIT, server).await.expect("the end in time").unwrap();
    assert_eq!(ended, Ok(()));
}

/// The window that serve's channel grows to (T-1083): twice the bytes of a
/// round trip at the rate, within the start and the cap.
#[test]
fn the_window_is_twice_the_bytes_of_a_round_trip_within_its_bounds() {
    const MIB: u64 = 1 << 20;
    let ms = Duration::from_millis;
    let rows: &[(u64, Duration, u32, u32, &str)] = &[
        (0, ms(100), CAP, START, "nothing came"),
        (MIB, ms(125), CAP, START, "1 MiB/s for 125 ms asks 256 KiB, under the start"),
        (10 * MIB, ms(125), CAP, 2_621_440, "10 MiB/s for 125 ms: 2.5 MiB"),
        (125_000_000, Duration::from_micros(62_500), CAP, 15_625_000, "1 Gbit/s for 62.5 ms"),
        (100 * MIB, ms(125), CAP, CAP, "past the cap: the cap"),
        (u64::MAX, Duration::from_secs(2), CAP, CAP, "the most of each"),
        (10 * MIB, Duration::ZERO, CAP, START, "no round trip"),
        (10 * MIB, ms(125), 1 << 20, 1 << 20, "a smaller cap"),
        (10 * MIB, ms(125), 256 << 10, START, "a cap under the start keeps the start"),
    ];
    for &(rate, rtt, cap, expected, row) in rows {
        assert_eq!(target(rate, rtt, cap), expected, "{row}");
    }
    assert_eq!((START, CAP), (512 << 10, 16 << 20), "the start of podssh's client, and its cap off the relay");
}
