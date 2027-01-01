//! The frames of a mux of the engine, on each system: the protocol is plain
//! bytes, so its rules hold the same on a Unix socket, where the tests run in
//! the gate, as on a named pipe of Windows.

use super::*;

/// Each request goes out and comes back as it was.
#[test]
fn each_request_goes_and_comes_back_whole() {
    for op in [
        Op::Check,
        Op::Status,
        Op::Stop,
        Op::Exec(Exec { command: "uname -a; echo 'é'".into(), ..Exec::default() }),
        Op::Exec(Exec {
            command: "top".into(),
            shell: false,
            told: true,
            answers: true,
            pty: Some(Pty { term: "xterm".into(), size: [80, 24, 0, 0], modes: vec![(1, 3), (128, 38400)] }),
            within: Some(5),
            id: Some("build-7".into()),
        }),
        Op::Exec(Exec { shell: true, ..Exec::default() }),
        Op::Forward { add: true, spec: Spec::Local("8080:db:5432".into()) },
        Op::Forward { add: false, spec: Spec::Dynamic("1080".into()) },
        Op::Forward { add: true, spec: Spec::Remote("8022:localhost:22".into()) },
        Op::Tunnel { add: true, spec: Spec::Remote("8022:localhost:22".into()) },
        Op::Tunnel { add: false, spec: Spec::Local("8080:db:5432".into()) },
        Op::Tunnels,
    ] {
        assert_eq!(parse_request(&request(&op)), Ok(op.clone()), "{op:?}");
    }
}

/// The name of a command goes into lines and documents as it is.
#[test]
fn a_command_has_a_plain_name() {
    for (id, good) in [("a", true), ("Build_7.x-1", true), ("", false), ("a b", false), ("a\"", false), ("é", false)] {
        assert_eq!(good_id(id), good, "{id:?}");
    }
    assert!(good_id(&"x".repeat(64)) && !good_id(&"x".repeat(65)));
}

/// A request that is not one of this protocol is refused with its reason,
/// never taken for another.
#[test]
fn a_request_that_is_not_one_is_refused_by_name() {
    let rows: &[(&[u8], &str)] = &[
        (b"not json", "no JSON"),
        (br#"{"schema":2,"op":"check"}"#, "version"),
        (br#"{"schema":1}"#, "no op"),
        (br#"{"schema":1,"op":"exec"}"#, "no command"),
        (br#"{"schema":1,"op":"exec","command":""}"#, "no command"),
        (br#"{"schema":1,"op":"exec","command":"ls","shell":true}"#, "no command"),
        (br#"{"schema":1,"op":"forward-add","flag":"X","spec":"80:x:80"}"#, "neither -R, -L nor -D"),
        (br#"{"schema":1,"op":"forward-rm","flag":"L"}"#, "no spec"),
        (br#"{"schema":1,"op":"shell"}"#, "no op \"shell\""),
    ];
    for (bytes, said) in rows {
        let why = parse_request(bytes).expect_err(said);
        assert!(why.contains(said), "{why}");
    }
}

/// A reply says yes with its fields, or no with the code and why; a reply
/// that says neither is the protocol broken (255).
#[test]
fn a_reply_is_yes_or_no_with_its_code() {
    let mut fields = Map::new();
    fields.insert("pid".into(), json!(42));
    let yes = parse_reply(&ok(fields)).expect("yes");
    assert_eq!(yes.get("pid").and_then(Value::as_u64), Some(42));
    assert_eq!(parse_reply(&failed(69, "no such forward")), Err((69, "no such forward".to_string())));
    let broken: [&[u8]; 3] = [b"[]", br#"{"pid":1}"#, b"nope"];
    for bytes in broken {
        let (code, _) = parse_reply(bytes).expect_err("broken");
        assert_eq!(code, podssh_ssh::EXIT_FAILURE);
    }
}

/// Frames are taken whole, one at a time, from bytes that come in any
/// pieces; a frame that is not whole waits; an unknown kind and a length
/// past the bound are errors at once.
#[test]
fn frames_are_taken_whole_from_any_pieces() {
    let mut wire = encode(Kind::Stdout, b"hello");
    wire.extend(encode(Kind::StdinEof, b""));
    wire.extend(encode(Kind::Exit, &3i32.to_be_bytes()));
    for cut in 0..=wire.len() {
        let mut buf = wire[..cut].to_vec();
        let mut got = Vec::new();
        while let Some(frame) = take(&mut buf).unwrap() {
            got.push(frame);
        }
        buf.extend_from_slice(&wire[cut..]);
        while let Some(frame) = take(&mut buf).unwrap() {
            got.push(frame);
        }
        assert!(buf.is_empty(), "cut at {cut}: {buf:?}");
        let exit = 3i32.to_be_bytes().to_vec();
        let want = vec![(Kind::Stdout, b"hello".to_vec()), (Kind::StdinEof, vec![]), (Kind::Exit, exit)];
        assert_eq!(got, want, "cut at {cut}");
    }
    let mut unknown = vec![b'S', 0, 0, 0, 0];
    assert!(take(&mut unknown).is_err());
    let mut huge = vec![Kind::Stdin as u8];
    huge.extend_from_slice(&((MAX + 1) as u32).to_be_bytes());
    assert!(take(&mut huge).is_err());
}

/// A payload past the bound goes as several frames of its kind, and the
/// reader gives each; a peer that leaves inside a frame is an error, and one
/// that leaves between two is the end.
#[tokio::test]
async fn a_large_payload_goes_in_pieces_and_an_end_inside_a_frame_is_an_error() {
    let big = vec![7u8; MAX + 10];
    let mut wire = Vec::new();
    write(&mut wire, Kind::Stdin, &big).await.unwrap();
    write(&mut wire, Kind::StdinEof, &[]).await.unwrap();
    let mut frames = Frames::default();
    let mut reader = &wire[..];
    let mut sent = Vec::new();
    loop {
        match frames.next(&mut reader).await.unwrap() {
            Some((Kind::Stdin, piece)) => {
                assert!(piece.len() <= MAX);
                sent.extend(piece);
            }
            Some((Kind::StdinEof, _)) => break,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(sent, big);
    assert!(frames.next(&mut reader).await.unwrap().is_none(), "the end between two frames");
    let cut = encode(Kind::Stdout, b"abcdef");
    let mut frames = Frames::default();
    let mut reader = &cut[..cut.len() - 2];
    let e = frames.next(&mut reader).await.expect_err("an end inside a frame");
    assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof);
}

/// The end of a command as each client reads it: the status alone for one
/// of an older podssh, which reads four bytes, and the rest for one that is
/// told.
#[test]
fn the_end_of_a_command_says_what_the_client_can_read() {
    let lost = Why::new("the connection was lost", "connection_lost", "retry");
    let rows = [
        Ended { code: 3, ..Ended::default() },
        Ended { code: 143, signal: Some("TERM".into()), ..Ended::default() },
        Ended { code: 255, lost: true, why: Some(lost), ..Ended::default() },
    ];
    for ended in rows {
        assert_eq!(Ended::parse(&ended.encode(true)), Some(ended.clone()));
        assert_eq!(ended.encode(false), ended.code.to_be_bytes());
        assert_eq!(Ended::parse(&ended.encode(false)), Some(Ended { code: ended.code, ..Ended::default() }));
    }
    assert_eq!(Ended::parse(&[0, 0, 1]), None);
    assert_eq!(Ended::parse(&[0, 0, 0, 1, b'{']), None);
}

/// A refusal says why in the words of the contract; one of an older daemon
/// has none. Both are a reply that says no.
#[test]
fn a_refusal_keeps_the_words_of_the_contract() {
    let why = Why::new("no session", "session_refused", "refused");
    assert_eq!(refusal(&refused(255, &why)), Some(why));
    assert_eq!(parse_reply(&refused(255, &Why::new("no", "x", "retry"))), Err((255, "no".to_string())));
    assert_eq!(refusal(&failed(255, "no")), None);
}

/// A window's size goes and comes back; another length is none.
#[test]
fn a_window_goes_and_comes_back_whole() {
    assert_eq!(parse_winch(&winch([132, 43, 1056, 688])), Some([132, 43, 1056, 688]));
    assert_eq!(parse_winch(&[0; 15]), None);
}

/// The first byte says who speaks, and is lost to nobody.
#[tokio::test]
async fn the_first_byte_is_read_and_kept() {
    let mut frames = Frames::default();
    let mut reader = &b"SSH-2.0-OpenSSH_9.6\r\n"[..];
    assert_eq!(frames.first(&mut reader).await.unwrap(), Some(b'S'));
    assert_eq!(frames.into_rest(), b"SSH-2.0-OpenSSH_9.6\r\n");
    let mut frames = Frames::default();
    assert_eq!(frames.first(&mut &b""[..]).await.unwrap(), None);
    let wire = encode(Kind::StdinEof, b"");
    let mut reader = &wire[..];
    assert_eq!(frames.first(&mut reader).await.unwrap(), Some(Kind::StdinEof as u8));
    assert_eq!(frames.next(&mut reader).await.unwrap(), Some((Kind::StdinEof, vec![])));
}
