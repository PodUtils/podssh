//! Faults 1 and 2 of T-876 against the DNS road's node, through the binary:
//! `podssh node box TARGET --carrier dns:NODE`, then DNS queries written by
//! hand here and sent over UDP straight to its responder (pod-link's,
//! software that podssh did not write), each answer read.
//!
//! Fault 1: a query of the zone that is no datagram of the road (a partial
//! name of type A, as a resolver that minimises names asks first; a TXT
//! name that does not decode) gets an empty NOERROR with its own id, not
//! silence, which a resolver retries and then keeps as a SERVFAIL; and the
//! node lives on. Fault 2: new session ids whose queries carry no part of a
//! ClientHello, 64 of each kind, kept alive while an operator dials, hold no
//! handshake slot, so the operator's session through the same node passes
//! whole. Nothing leaves the loopback.

mod live_harness;

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use live_harness::{echo_server, scratch};
use podssh_relay::identity::Identity;

/// The road is slow by Q107's bound: 20 queries a second.
const LIMIT: Duration = Duration::from_secs(240);
/// The wait for one answer of the responder on the loopback.
const ANSWER: Duration = Duration::from_secs(3);
const ZONE: &str = "t.example";
const NODE_SEED: [u8; 32] = [1; 32];
const CLIENT_SEED: [u8; 32] = [2; 32];

/// The types of a question and of the EDNS0 record (RFC 1035, RFC 6891).
const A: u16 = 1;
const TXT: u16 = 16;
const OPT: u16 = 41;
const EDNS: Option<u16> = Some(1232);

/// The kinds of datagram of fault 2 that hold no part of a ClientHello.
const KINDS: u32 = 4;
/// The new session ids of fault 2: 64 of each kind. pod-link's listener
/// runs 64 handshakes at once by default (`MAX_HANDSHAKES`), so the ids of
/// any one kind would fill each slot where that kind took one.
const STRANGERS: u32 = 64 * KINDS;

/// Removes the scratch directory, with its keys, however the test ends.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Ends a node that a failed test left running.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn pattern(len: usize) -> Vec<u8> {
    let mut x: u32 = 0x9e37_79b9;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

/// The key file of `seed` in `dir`, private, as podssh writes one; and its
/// public key in hex.
fn key_file(dir: &Path, name: &str, seed: [u8; 32]) -> String {
    let hex: String = seed.iter().map(|b| format!("{b:02x}")).collect();
    pod_core::files::create_private(&dir.join(name), format!("{hex}\n").as_bytes()).expect("a private key file");
    Identity::from_seed(&seed).public().hex()
}

/// FILE at `path`, its owner's alone: podssh refuses one that others can
/// change.
fn write_conf(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// A free UDP port of the loopback, for the node's `listen`.
fn free_port() -> u16 {
    UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The node's file at `listen` and the client's, whose resolver is the
/// node's responder itself, as `--carrier` names them.
fn files(dir: &Path, listen: SocketAddr) -> (String, String) {
    let node_key = key_file(dir, "node.key", NODE_SEED);
    let client_key = key_file(dir, "client.key", CLIENT_SEED);
    let node = dir.join("node.conf");
    write_conf(&node, &format!("zone = {ZONE}\nlisten = {listen}\nkey-file = node.key\npeer = {client_key}\n"));
    let client = dir.join("client.conf");
    write_conf(&client, &format!("zone = {ZONE}\nresolver = {listen}\nkey-file = client.key\npeer = {node_key}\n"));
    (format!("dns:{}", node.display()), format!("dns:{}", client.display()))
}

/// A node of `node_file` in `home` that carries to an echo server.
fn start_node(home: &Path, node_file: &str) -> Running {
    let target = format!("127.0.0.1:{}", echo_server());
    let node = live_harness::command(home, &["node", "box", &target, "--carrier", node_file])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the node runs");
    Running(node)
}

/// A query by hand (RFC 1035, section 4.1): the header with RD and one
/// question, the name, its type, class IN, and an OPT record of `edns`
/// bytes when given; and the end of its question.
fn query(id: u16, name: &str, qtype: u16, edns: Option<u16>) -> (Vec<u8>, usize) {
    let mut q = id.to_be_bytes().to_vec();
    q.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, u8::from(edns.is_some())]);
    for label in name.trim_end_matches('.').split('.') {
        assert!((1..=63).contains(&label.len()), "a label of 1 to 63 bytes: {label:?}");
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.push(0);
    q.extend_from_slice(&qtype.to_be_bytes());
    q.extend_from_slice(&1u16.to_be_bytes());
    let end = q.len();
    if let Some(size) = edns {
        // The root as its owner, its size as its class, no flag, no data.
        q.push(0);
        q.extend_from_slice(&OPT.to_be_bytes());
        q.extend_from_slice(&size.to_be_bytes());
        q.extend_from_slice(&[0; 6]);
    }
    (q, end)
}

/// base32 of RFC 4648, lower case, no padding: the labels of a datagram up
/// as pod-link's `dns::wire` writes them; written here apart from it.
fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut out = String::new();
    let (mut bits, mut have) = (0u32, 0u32);
    for &b in bytes {
        bits = (bits << 8) | u32::from(b);
        have += 8;
        while have >= 5 {
            have -= 5;
            out.push(ALPHABET[((bits >> have) & 31) as usize] as char);
        }
    }
    if have > 0 {
        out.push(ALPHABET[((bits << (5 - have)) & 31) as usize] as char);
    }
    out
}

/// The name of one datagram up: `session(4) || counter(4) || payload` in
/// base32 labels of at most 63 characters under the zone.
fn datagram_name(session: u32, counter: u32, payload: &[u8]) -> String {
    let blob = [&session.to_be_bytes()[..], &counter.to_be_bytes(), payload].concat();
    let text = base32(&blob);
    let labels: Vec<&str> = text.as_bytes().chunks(63).map(|l| std::str::from_utf8(l).unwrap()).collect();
    format!("{}.{ZONE}", labels.join("."))
}

/// What the header of an answer says.
#[derive(Debug)]
struct Head {
    id: u16,
    qr: bool,
    aa: bool,
    ra: bool,
    rcode: u8,
    answers: u16,
}

fn head(a: &[u8]) -> Head {
    assert!(a.len() >= 12, "an answer shorter than its header: {a:?}");
    Head {
        id: u16::from_be_bytes([a[0], a[1]]),
        qr: a[2] & 0x80 != 0,
        aa: a[2] & 0x04 != 0,
        ra: a[3] & 0x80 != 0,
        rcode: a[3] & 0x0f,
        answers: u16::from_be_bytes([a[6], a[7]]),
    }
}

/// The answer of `id` that `socket` reads from `from` within `wait`; None on
/// silence. An answer of another id (a late one) is passed over.
fn answer_of(socket: &UdpSocket, from: SocketAddr, id: u16, wait: Duration) -> Option<Vec<u8>> {
    let deadline = Instant::now() + wait;
    let mut buffer = [0u8; 4096];
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        socket.set_read_timeout(Some(left.max(Duration::from_millis(1)))).unwrap();
        match socket.recv_from(&mut buffer) {
            Ok((n, source)) if source == from && n >= 2 && buffer[..2] == id.to_be_bytes() => {
                return Some(buffer[..n].to_vec());
            }
            Ok(_) => {}
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return None,
            // An ICMP error of an earlier send (Windows says it on the next
            // read): the deadline still holds.
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

/// Once the node's responder answers at `listen`: a query of the zone's A,
/// sent again each 200 ms, within 10 s.
fn wait_ready(socket: &UdpSocket, listen: SocketAddr) {
    for n in 0..50u16 {
        let (q, _) = query(0x7000 + n, ZONE, A, None);
        socket.send_to(&q, listen).unwrap();
        if answer_of(socket, listen, 0x7000 + n, Duration::from_millis(200)).is_some() {
            return;
        }
    }
    panic!("the node's responder did not answer on {listen} within 10 s");
}

/// `cmd` with `input` on stdin, within `limit`: its code, stdout, stderr.
fn run_with(mut cmd: Command, input: Vec<u8>, limit: Duration) -> (Option<i32>, Vec<u8>, String) {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("it runs");
    let mut stdin = child.stdin.take().expect("stdin");
    std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let reader = |mut pipe: Box<dyn Read + Send>| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            let _ = tx.send(bytes);
        });
        rx
    };
    let out = reader(Box::new(child.stdout.take().expect("stdout")));
    let err = reader(Box::new(child.stderr.take().expect("stderr")));
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{cmd:?} did not end within {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let (out, err) = (out.recv_timeout(LIMIT).unwrap_or_default(), err.recv_timeout(LIMIT).unwrap_or_default());
    (status.code(), out, String::from_utf8_lossy(&err).into_owned())
}

/// The node's exit code within `limit`, and its stderr.
fn node_end(mut node: Running, limit: Duration) -> (Option<i32>, String) {
    let deadline = Instant::now() + limit;
    let code = loop {
        if let Some(status) = node.0.try_wait().expect("wait") {
            break status.code();
        }
        if Instant::now() > deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut err = String::new();
    if let Some(mut pipe) = node.0.stderr.take() {
        if code.is_some() {
            let _ = pipe.read_to_string(&mut err);
        }
    }
    (code, err)
}

/// A case of fault 1: its words, the name, the type, EDNS0, the RCODE and
/// the AA bit of its answer.
type Case = (&'static str, String, u16, Option<u16>, u8, bool);

/// Fault 1: each query of the zone that is no datagram gets NOERROR with no
/// record, AA set, its own id and the bytes of its own question (0x20);
/// a name out of the zone gets REFUSED, AA clear, which shows that the
/// RCODE is read. RA is clear in each: the node does no recursion.
#[test]
fn a_query_that_is_no_datagram_gets_an_empty_noerror_and_the_node_lives_on() {
    let home = scratch("dns-fault-1");
    let _scratch = Scratch(home.clone());
    let listen: SocketAddr = format!("127.0.0.1:{}", free_port()).parse().unwrap();
    let (node_file, _) = files(&home, listen);
    let mut node = start_node(&home, &node_file);
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    wait_ready(&socket, listen);
    let cases: [Case; 8] = [
        ("a partial name of type A", format!("gezdgnbv.{ZONE}"), A, EDNS, 0, true),
        ("the zone itself, type A", ZONE.into(), A, None, 0, true),
        ("a datagram's own name, type A", datagram_name(0x0102_0304, 1, &[]), A, EDNS, 0, true),
        ("a TXT name with a byte out of base32", format!("x-y.{ZONE}"), TXT, EDNS, 0, true),
        ("a TXT name under the 8 bytes of a header", format!("aa.{ZONE}"), TXT, None, 0, true),
        ("a TXT name of digits out of base32", format!("0189.{ZONE}"), TXT, EDNS, 0, true),
        ("the zone itself, TXT, in mixed case", "T.eXample".into(), TXT, EDNS, 0, true),
        ("a name out of the zone (REFUSED)", format!("{ZONE}.org"), A, None, 5, false),
    ];
    for (n, (says, name, qtype, edns, rcode, aa)) in cases.into_iter().enumerate() {
        let id = 0x4000 + n as u16;
        let (q, end) = query(id, &name, qtype, edns);
        socket.send_to(&q, listen).unwrap();
        let Some(a) = answer_of(&socket, listen, id, ANSWER) else {
            panic!("{says} ({name}): no answer within {ANSWER:?}, which a resolver retries and keeps as SERVFAIL");
        };
        let h = head(&a);
        assert!(h.id == id && h.qr, "{says}: an answer of its own id: {h:?}");
        assert_eq!(h.rcode, rcode, "{says} ({name}): {h:?}");
        assert_eq!(h.answers, 0, "{says}: no record: {h:?}");
        assert_eq!(h.aa, aa, "{says}: the AA bit: {h:?}");
        assert!(!h.ra, "{says}: no recursion: {h:?}");
        assert!(a.len() >= end && a[12..end] == q[12..end], "{says}: its own question, byte for byte: {a:?}");
    }
    assert!(node.0.try_wait().expect("wait").is_none(), "the node ended at a query that is no datagram");
    // And it answers still.
    let (q, _) = query(0x4100, ZONE, A, None);
    socket.send_to(&q, listen).unwrap();
    assert!(answer_of(&socket, listen, 0x4100, ANSWER).is_some(), "the responder answers after the faults");
    assert!(node.0.try_wait().expect("wait").is_none(), "the node lives on");
}

/// The query of stranger `i` in `round` (the counter, so each name is new,
/// as a dialer's are): TXT, of the new session id `0xd0d0_0000 + i`, whose
/// datagram holds no part of a ClientHello. In turn a poll (no byte), a
/// PROBE of the ARQ, a DATA at the first sequence whose bytes open no TLS
/// record, and junk of no type of the ARQ (pod-link's `dns::hello::part`
/// gives none of these a part).
fn stranger(i: u32, round: u32, id: u16) -> Vec<u8> {
    let payload: Vec<u8> = match i % KINDS {
        0 => Vec::new(),
        1 => vec![4],
        // DATA (1), sequence 0, index 0 of 1, then bytes that are no record.
        2 => [&[1u8, 0, 0, 0, 0, 0, 0, 0, 1][..], b"no hello"].concat(),
        _ => vec![0xff; 12],
    };
    query(id, &datagram_name(0xd0d0_0000 + i, round, &payload), TXT, EDNS).0
}

/// Fault 2: new session ids with no ClientHello, 64 of each kind, each get
/// an empty NOERROR; sent again each second while an operator dials (so a
/// slot that one of them took would stay taken: the listener frees one
/// after 5 s of silence), they keep no operator out: its bytes come back
/// whole and both ends give 0.
#[test]
fn sixty_four_new_session_ids_of_each_kind_with_no_client_hello_keep_no_operator_out() {
    let home = scratch("dns-fault-2");
    let _scratch = Scratch(home.clone());
    let listen: SocketAddr = format!("127.0.0.1:{}", free_port()).parse().unwrap();
    let (node_file, client_file) = files(&home, listen);
    let node = start_node(&home, &node_file);
    let socket = Arc::new(UdpSocket::bind("127.0.0.1:0").unwrap());
    wait_ready(&socket, listen);
    for i in 0..STRANGERS {
        let id = 0x5000 + i as u16;
        socket.send_to(&stranger(i, 1, id), listen).unwrap();
        let Some(a) = answer_of(&socket, listen, id, ANSWER) else {
            panic!("stranger {i}: no answer within {ANSWER:?}: a slot taken, or the query dropped");
        };
        let h = head(&a);
        assert!(h.qr && h.rcode == 0 && h.answers == 0 && h.aa, "stranger {i}: an empty NOERROR: {h:?}");
    }
    let stop = Arc::new(AtomicBool::new(false));
    let keeper = {
        let (stop, socket) = (stop.clone(), socket.clone());
        std::thread::spawn(move || {
            let mut round = 1;
            while !stop.load(Ordering::Relaxed) {
                round += 1;
                for i in 0..STRANGERS {
                    let _ = socket.send_to(&stranger(i, round, 0x6000 + i as u16), listen);
                }
                for _ in 0..10 {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        })
    };
    let sent = pattern(4 * 1024);
    let operator = live_harness::command(&home, &["operator", "--carrier", &client_file, "box"]);
    let (code, out, err) = run_with(operator, sent.clone(), LIMIT);
    stop.store(true, Ordering::Relaxed);
    let _ = keeper.join();
    let (node_code, node_err) = node_end(node, Duration::from_secs(60));
    let both = format!("{err}\nthe node: {node_err}");
    assert_eq!(code, Some(0), "the operator beside {STRANGERS} strangers: {both}");
    assert!(out == sent, "{} bytes came back, changed or short: {both}", out.len());
    assert_eq!(node_code, Some(0), "the client's Close ends the node: {both}");
    assert!(node_err.contains("took the stream"), "{both}");
}
