//! The frames of a mux on a named pipe (T-1082), on each system: the
//! protocol is plain bytes, so its rules hold the same on Unix, where the
//! tests run in the gate, as on Windows, where the daemon speaks it.

use super::*;

/// Each request goes out and comes back as it was.
#[test]
fn each_request_goes_and_comes_back_whole() {
    for op in [
        Op::Check,
        Op::Stop,
        Op::Exec { command: "uname -a; echo 'é'".into() },
        Op::Forward { add: true, spec: Spec::Local("8080:db:5432".into()) },
        Op::Forward { add: false, spec: Spec::Dynamic("1080".into()) },
    ] {
        assert_eq!(parse_request(&request(&op)), Ok(op.clone()), "{op:?}");
    }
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
        (br#"{"schema":1,"op":"forward-add","flag":"R","spec":"80:x:80"}"#, "neither -L nor -D"),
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
    assert_eq!(status(&3i32.to_be_bytes()), Some(3));
    assert_eq!(status(&[0, 0, 1]), None);
    let mut unknown = vec![9, 0, 0, 0, 0];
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
