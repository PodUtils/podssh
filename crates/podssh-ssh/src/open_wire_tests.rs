use super::*;

fn ask(url: &str) -> Ask {
    Ask::Url(url.to_string())
}

/// One rule for each way the bytes can come: whole, cut at each place, with text around.
#[test]
fn a_request_is_taken_out_whole_or_cut_anywhere() {
    let wire = encode(&ask("http://localhost:8080/cb?x=1"));
    let around = [b"before ".as_slice(), &wire, b" after"].concat();
    for cut in 0..=around.len() {
        let mut scanner = Scanner::default();
        let (mut shown, mut asks) = scanner.feed(&around[..cut]);
        let (more, again) = scanner.feed(&around[cut..]);
        shown.extend(more);
        asks.extend(again);
        // A cut inside `ESC ]` lets those bytes go at once; the terminal then gets the rest of
        // an empty OSC, which it ignores, and nothing of the request.
        let lone = (8..=9).contains(&cut);
        let want: &[u8] = if lone { b"before \x1b]\x07 after" } else { b"before  after" };
        assert_eq!(String::from_utf8_lossy(&shown), String::from_utf8_lossy(want), "cut at {cut}");
        assert_eq!(asks, [ask("http://localhost:8080/cb?x=1")], "cut at {cut}");
    }
}

/// What is no request goes to the terminal as it came.
#[test]
fn what_is_no_request_passes_unchanged() {
    let long = [INTRO, &vec![b'a'; MAX_BODY + 5]].concat();
    let cases: Vec<Vec<u8>> = vec![
        b"plain text".to_vec(),
        b"\x1b[31mred\x1b[0m".to_vec(),
        b"\x1b]0;a title\x07".to_vec(),
        b"\x1b]7;file:///home\x07".to_vec(),
        b"\x1b]7501;state=blocked\x07".to_vec(),
        b"\x1b]7502x".to_vec(),
        b"\x1b\x1b]0;t\x07".to_vec(),
        long,
    ];
    for case in cases {
        let (mut scanner, mut shown) = (Scanner::default(), Vec::new());
        for piece in case.chunks(7) {
            let (out, asks) = scanner.feed(piece);
            assert!(asks.is_empty());
            shown.extend(out);
        }
        // A held start of 3 bytes or more waits; the rest has passed.
        let held = scanner.held.len();
        assert_eq!(shown.len() + held, case.len(), "{:?}", String::from_utf8_lossy(&case));
        assert_eq!(&shown[..], &case[..shown.len()]);
    }
}

/// A body that is ours in no way is dropped, and the text after it shows.
#[test]
fn a_bad_body_is_dropped_and_the_text_after_it_shows() {
    let bad = [
        b"\x1b]7502;open;url;!!!\x07".to_vec(),
        b"\x1b]7502;run;url;eA==\x07".to_vec(),
        b"\x1b]7502;open;exec;eA==\x07".to_vec(),
        encode(&ask("http://a/\u{1b}[31m")),
    ];
    for body in bad {
        let (shown, asks) = Scanner::default().feed(&[body.as_slice(), b"ok"].concat());
        assert!(asks.is_empty() && shown == b"ok", "{:?}", String::from_utf8_lossy(&body));
    }
}

/// The URL table: http and https only, no user information to hide a host, a port for loopback.
#[test]
fn the_url_table() {
    let rows: &[(&str, Result<Target, ()>)] = &[
        ("http://localhost:8080/cb", Ok(Target::Local(8080))),
        ("HTTPS://LocalHost:443", Ok(Target::Local(443))),
        ("http://127.0.0.1:3000/?a=b", Ok(Target::Local(3000))),
        ("http://[::1]:9000/x", Ok(Target::Local(9000))),
        ("http://localhost/", Err(())),
        ("http://localhost:0/", Err(())),
        ("http://localhost:99999/", Err(())),
        ("http://example.org/a", Ok(Target::Plain)),
        ("https://example.org:8443/a", Ok(Target::Plain)),
        ("http://localhost:80@example.org/", Ok(Target::Plain)),
        ("http://localhost.example.org:80/", Ok(Target::Plain)),
        ("file:///etc/passwd", Err(())),
        ("javascript:alert(1)", Err(())),
        ("ftp://example.org/", Err(())),
        ("http://", Err(())),
        ("http://[::1", Err(())),
    ];
    for (url, want) in rows {
        assert_eq!(target(url).map_err(|_| ()), *want, "{url}");
    }
}
