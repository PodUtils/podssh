//! The link into a box of podvm (T-1085): `inspect`'s answer, the way to a
//! port, podvm's answer line, and the steps against stand-ins: a Unix
//! listener in a scratch directory in podvm's place, and a shell script that
//! answers as `podvm inspect` does.

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

/// A scratch directory, removed at the end of the test.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-podvm-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn link(port: Option<u16>, socket: Option<&str>, port_socket: Option<&str>) -> Link {
    Link { port, socket: socket.map(PathBuf::from), port_socket: port_socket.map(PathBuf::from) }
}

/// One table: each answer of `inspect`, to the link read or the words of
/// its fault.
#[test]
fn each_answer_of_inspect_is_read_or_refused_by_one_table() {
    let full = link(Some(22), Some("/s/link.sock"), Some("/s/link-port.sock"));
    let long = format!("{{\"Socket\":\"/{}\"}}", "a".repeat(MOST_PATH));
    #[rustfmt::skip]
    let table: &[(&[u8], Result<Link, &str>)] = &[
        (br#"{"Port":22,"PortSocket":"/s/link-port.sock","Socket":"/s/link.sock"}"#, Ok(full.clone())),
        (b"{\"Port\":22,\"PortSocket\":\"/s/link-port.sock\",\"Socket\":\"/s/link.sock\"}\n", Ok(full.clone())),
        (br#"{"Port":null,"PortSocket":null,"Socket":null}"#, Ok(Link::default())),
        (b"null\n", Ok(Link::default())),
        (br#"{}"#, Ok(Link::default())),
        (br#"{"Port":2222,"Socket":"/s/l","Later":true}"#, Ok(link(Some(2222), Some("/s/l"), None))),
        (b"", Err("is not JSON")),
        (b"no box", Err("is not JSON")),
        (b"\xff\xfe", Err("is not UTF-8")),
        (b"[1,2]", Err("is an array, not an object")),
        (b"\"/s/l\"", Err("is a string, not an object")),
        (br#"{"Port":0}"#, Err("its Port 0 is not a port")),
        (br#"{"Port":65536}"#, Err("its Port 65536 is not a port")),
        (br#"{"Port":-1}"#, Err("its Port -1 is not a port")),
        (br#"{"Port":"22"}"#, Err("its Port is a string")),
        (br#"{"Socket":"link.sock"}"#, Err("its Socket is no absolute path")),
        (br#"{"PortSocket":"/s/a\u0000b"}"#, Err("its PortSocket holds a NUL byte")),
        (br#"{"PortSocket":7}"#, Err("its PortSocket is a number, not a path")),
        (long.as_bytes(), Err("past the 107 of a Unix socket")),
    ];
    for (answer, want) in table {
        let shown = String::from_utf8_lossy(answer);
        match (parse(answer), want) {
            (Ok(got), Ok(want)) => assert_eq!(&got, want, "{shown}"),
            (Err(why), Err(says)) => assert!(why.contains(says), "{shown}: {why}"),
            (got, _) => panic!("{shown}: {got:?}"),
        }
    }
}

/// One table: each link and port, to the socket that serve connects to,
/// or why none: `PortSocket` for each port, `Socket` for its own alone.
#[test]
fn each_port_takes_its_way_by_one_table() {
    let asked = || Ok(Way::Asked("/s/p".into()));
    #[rustfmt::skip]
    let table: &[(Link, u16, Result<Way, &str>)] = &[
        (link(Some(22), Some("/s/l"), Some("/s/p")), 22, asked()),
        (link(Some(22), Some("/s/l"), Some("/s/p")), 8080, asked()),
        (link(None, None, Some("/s/p")), 22, asked()),
        (link(Some(22), Some("/s/l"), None), 22, Ok(Way::Plain("/s/l".into()))),
        (link(Some(22), Some("/s/l"), None), 8080, Err("links port 22 of this box alone")),
        (link(None, Some("/s/l"), None), 22, Err("names no port")),
        (Link::default(), 22, Err("no running box of the machine tier")),
        (link(Some(22), None, None), 22, Err("no running box of the machine tier")),
    ];
    for (link, port, want) in table {
        match (way(link, *port), want) {
            (Ok(got), Ok(want)) => assert_eq!(&got, want, "{link:?} {port}"),
            (Err(why), Err(says)) => assert!(why.contains(says), "{link:?} {port}: {why}"),
            (got, _) => panic!("{link:?} {port}: {got:?}"),
        }
    }
}

/// One table: each answer line of podvm to a port, to the stream or the
/// words that the client reads.
#[test]
fn each_answer_line_opens_or_refuses_by_one_table() {
    #[rustfmt::skip]
    let table: &[(&[u8], Result<(), &str>)] = &[
        (b"ok", Ok(())),
        (b"ok\r", Ok(())),
        (b"error: the guest refused 127.0.0.1:8080: Connection refused",
            Err("podvm: the guest refused 127.0.0.1:8080: Connection refused")),
        (b"error: bad\x1b[31m", Err("podvm: bad?[31m")),
        (b"podvm: the guest did not answer within 30 s", Err("podvm: the guest did not answer within 30 s")),
        (b"OK", Err("podvm answered \"OK\", neither ok nor error")),
        (b"", Err("podvm answered \"\", neither")),
        (b"ok \xff", Err("not UTF-8")),
    ];
    for (line, want) in table {
        let shown = String::from_utf8_lossy(line);
        match (answer(line), want) {
            (Ok(()), Ok(())) => {}
            (Err(why), Err(says)) => assert!(why.contains(says), "{shown}: {why}"),
            (got, _) => panic!("{shown}: {got:?}"),
        }
    }
}

/// The line is read to its LF and no further, so the stream's first bytes
/// stay; a line past the bound, an end within it and no line are refused.
#[tokio::test]
async fn the_answer_line_is_bounded_and_takes_no_byte_of_the_stream() {
    let mut from: &[u8] = b"ok\nSSH-2.0-OpenSSH_9.6\r\n";
    assert_eq!(read_line(&mut from).await.unwrap(), b"ok");
    assert_eq!(from, b"SSH-2.0-OpenSSH_9.6\r\n");

    let most = vec![b'x'; MOST_ANSWER];
    let mut from: &[u8] = &[most.as_slice(), &b"\n"[..]].concat();
    assert_eq!(read_line(&mut from).await.unwrap(), most);
    let mut from: &[u8] = &[most.as_slice(), &b"x\n"[..]].concat();
    assert!(read_line(&mut from).await.unwrap_err().contains("longer than 256 bytes"));

    let mut from: &[u8] = b"";
    assert_eq!(read_line(&mut from).await.unwrap_err(), "podvm closed the link with no answer");
    let mut from: &[u8] = b"erro";
    assert!(read_line(&mut from).await.unwrap_err().contains("within its answer \"erro\""));
}

/// podvm's `PortSocket` in a stand-in: each connection's line, checked to
/// be the port alone with no byte after it until the answer; then `answer`
/// sent, and where it is `ok`, `echo:` and the client's bytes back.
fn port_socket(path: &Path, answer: &'static [u8]) -> std::thread::JoinHandle<Vec<u8>> {
    let listener = UnixListener::bind(path).unwrap();
    std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        conn.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
        let mut asked = Vec::new();
        let mut byte = [0u8; 1];
        while conn.read(&mut byte).unwrap_or(0) == 1 {
            asked.push(byte[0]);
            if byte[0] == b'\n' {
                break;
            }
        }
        // Nothing more may come before the answer: a read that times out.
        let early = conn.read(&mut byte).is_ok_and(|n| n > 0);
        assert!(!early, "a byte of the stream came before the answer");
        conn.write_all(answer).unwrap();
        if answer.starts_with(b"ok") {
            conn.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut got = vec![0u8; 4];
            conn.read_exact(&mut got).unwrap();
            conn.write_all(b"echo:").unwrap();
            conn.write_all(&got).unwrap();
        }
        asked
    })
}

#[tokio::test]
async fn the_port_is_asked_and_the_stream_starts_after_ok() {
    let dir = scratch("asked");
    let path = dir.0.join("link-port.sock");
    let seen = port_socket(&path, b"ok\n");
    let mut stream = connect(&Way::Asked(path), 8080, DIAL_LIMIT, Duration::from_secs(10)).await.unwrap();
    stream.write_all(b"ping").await.unwrap();
    let mut back = vec![0u8; 9];
    stream.read_exact(&mut back).await.unwrap();
    assert_eq!(back, b"echo:ping");
    assert_eq!(seen.join().unwrap(), b"8080\n");
}

/// One table: each fault of a connect or an answer, to its words.
#[tokio::test]
async fn each_fault_of_the_link_says_what_happened() {
    let dir = scratch("faults");
    let refused = dir.0.join("refused.sock");
    let _refuse = port_socket(&refused, b"error: the guest refused 127.0.0.1:9: Connection refused\n");
    let said = connect(&Way::Asked(refused), 9, DIAL_LIMIT, Duration::from_secs(10)).await.unwrap_err();
    assert_eq!(said, "podvm: the guest refused 127.0.0.1:9: Connection refused");

    let closed = dir.0.join("closed.sock");
    let _close = port_socket(&closed, b"");
    let said = connect(&Way::Asked(closed), 22, DIAL_LIMIT, Duration::from_secs(10)).await.unwrap_err();
    assert_eq!(said, "podvm closed the link with no answer");

    // A podvm that takes the connection and never answers.
    let silent = dir.0.join("silent.sock");
    let listener = UnixListener::bind(&silent).unwrap();
    let said = connect(&Way::Asked(silent), 22, DIAL_LIMIT, Duration::from_millis(200)).await.unwrap_err();
    assert_eq!(said, "podvm did not answer for port 22 within 0 s");
    drop(listener);

    let gone = dir.0.join("gone.sock");
    let said = connect(&Way::Plain(gone.clone()), 22, DIAL_LIMIT, ANSWER_LIMIT).await.unwrap_err();
    assert!(said.starts_with(&format!("podvm's link {} is gone: ", gone.display())), "{said}");
    assert!(said.ends_with(": the box stopped"), "{said}");
}

/// `Socket` is a stream at once: no line is sent, and the guest's first
/// bytes come as they are.
#[tokio::test]
async fn the_plain_socket_is_the_stream_at_once() {
    let dir = scratch("plain");
    let path = dir.0.join("link.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let guest = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        conn.write_all(b"SSH-2.0-guest\r\n").unwrap();
        let mut got = vec![0u8; 4];
        conn.read_exact(&mut got).unwrap();
        got
    });
    let mut stream = connect(&Way::Plain(path), 22, DIAL_LIMIT, ANSWER_LIMIT).await.unwrap();
    let mut banner = vec![0u8; 15];
    stream.read_exact(&mut banner).await.unwrap();
    assert_eq!(banner, b"SSH-2.0-guest\r\n");
    stream.write_all(b"ping").await.unwrap();
    assert_eq!(guest.join().unwrap(), b"ping");
}

/// A stand-in of podvm at `dir/podvm`: a shell script that checks its
/// words and runs `body` for the box `dev`.
fn stand_in(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("podvm");
    let script = format!(
        "#!/bin/sh\n[ \"$1|$2|$3\" = 'inspect|-f|{{{{json .PodLink}}}}' ] || \
         {{ echo \"wrong words: $*\" >&2; exit 9; }}\n\
         [ \"$4\" = dev ] || {{ echo \"Error: no such box: $4\" >&2; exit 1; }}\n{body}\n"
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// One table: each run of `podvm inspect`, to the link or its words: an
/// answer, null, a fault of its JSON, an exit that is not 0 with its
/// stderr, silence, a run past its limit, and output past its bound.
#[tokio::test]
async fn each_run_of_inspect_is_read_or_refused_by_one_table() {
    let dir = scratch("inspect");
    let limit = Duration::from_secs(10);
    let quick = Duration::from_millis(300);
    let big = "i=0; while [ $i -lt 1100 ]; do printf '%063d\\n' 0; i=$((i+1)); done";
    #[rustfmt::skip]
    let table: &[(&str, &str, Duration, Result<Link, &str>)] = &[
        ("dev", r#"echo '{"Port":22,"PortSocket":"/s/p","Socket":"/s/l"}'"#, limit,
            Ok(link(Some(22), Some("/s/l"), Some("/s/p")))),
        ("dev", "echo null", limit, Ok(Link::default())),
        ("dev", "echo 'not json'", limit, Err("podvm inspect dev: its answer is not JSON")),
        ("other", "echo null", limit, Err("podvm inspect other: exit status: 1: Error: no such box: other")),
        ("dev", "exit 3", limit, Err("podvm inspect dev: exit status: 3, and it said nothing")),
        ("dev", "exec sleep 5", quick, Err("podvm inspect dev did not end within 0 s")),
        ("dev", big, limit, Err("podvm inspect dev: its answer is past 64 KiB")),
    ];
    for (i, (name, body, limit, want)) in table.iter().enumerate() {
        let own = dir.0.join(i.to_string());
        std::fs::create_dir_all(&own).unwrap();
        let program = stand_in(&own, body);
        match (inspect(&program, name, *limit).await, want) {
            (Ok(got), Ok(want)) => assert_eq!(&got, want, "{body}"),
            (Err(why), Err(says)) => assert!(why.starts_with(says), "{body}: {why}"),
            (got, _) => panic!("{body}: {got:?}"),
        }
    }
    let said = inspect(&dir.0.join("none"), "dev", limit).await.unwrap_err();
    assert!(said.starts_with("podvm inspect dev: could not run "), "{said}");
}

/// podvm found on a PATH; none on it is said, before anything runs.
#[tokio::test]
async fn podvm_is_found_on_the_path_or_its_absence_is_said() {
    let dir = scratch("path");
    let said = reach(Some(dir.0.as_os_str()), "dev", 22).await.unwrap_err();
    assert!(said.starts_with("podvm is not on serve's PATH"), "{said}");
    let said = reach(None, "dev", 22).await.unwrap_err();
    assert!(said.starts_with("podvm is not on serve's PATH"), "{said}");

    let path = dir.0.join("link-port.sock");
    let seen = port_socket(&path, b"ok\n");
    stand_in(&dir.0, &format!("echo '{{\"Port\":22,\"PortSocket\":\"{}\",\"Socket\":null}}'", path.display()));
    let mut stream = reach(Some(dir.0.as_os_str()), "dev", 22).await.unwrap();
    stream.write_all(b"ping").await.unwrap();
    let mut back = vec![0u8; 9];
    stream.read_exact(&mut back).await.unwrap();
    assert_eq!(back, b"echo:ping");
    assert_eq!(seen.join().unwrap(), b"22\n");
}
