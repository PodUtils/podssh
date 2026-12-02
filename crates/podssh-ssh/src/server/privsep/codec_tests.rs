//! The helper's format (T-1074): what one end writes the other reads back,
//! and each request that breaks a rule is refused with its own words, by
//! one table.

use super::*;

fn request() -> Request {
    Request {
        session: Session::Tty,
        hold: true,
        program: b"/bin/bash".to_vec(),
        arg0: b"-bash".to_vec(),
        cwd: b"/home/me".to_vec(),
        args: vec![b"-c".to_vec(), b"echo hi".to_vec()],
        vars: vec![(b"HOME".to_vec(), b"/home/me".to_vec()), (b"EMPTY".to_vec(), Vec::new())],
    }
}

#[test]
fn a_request_reads_back_as_it_was_written() {
    for (session, hold) in [(Session::Own, false), (Session::Tty, true), (Session::Own, true)] {
        let sent = Request { session, hold, ..request() };
        let bytes = sent.encode().expect("a request within each bound");
        assert_eq!(decode(&bytes), Ok(sent.clone()), "{session:?}, hold {hold}");
        assert_eq!(sent.fds(), if hold { 6 } else { 4 });
    }
}

#[test]
fn each_broken_request_is_refused_with_its_words() {
    let good = request().encode().unwrap();
    let with = |at: usize, byte: u8| {
        let mut bytes = good.clone();
        bytes[at] = byte;
        bytes
    };
    let mut trailing = good.clone();
    trailing.push(0);
    let mut huge_count = good.clone();
    huge_count[4..8].copy_from_slice(&5000u32.to_le_bytes());
    let mut long_string = good.clone();
    long_string[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut more_args = good.clone();
    more_args[4..8].copy_from_slice(&3u32.to_le_bytes());
    #[rustfmt::skip]
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("empty", Vec::new(), "a request shorter than its head"),
        ("head only, cut", good[..11].to_vec(), "a request shorter than its head"),
        ("another version", with(0, 2), "a request of another version"),
        ("unknown session", with(1, 7), "an unknown session"),
        ("unknown hold", with(2, 2), "an unknown hold"),
        ("reserved byte", with(3, 1), "a reserved byte that is not 0"),
        ("a byte after the end", trailing, "bytes after the last string"),
        ("too many arguments", huge_count, "more than 4096 arguments"),
        ("a length past the end", long_string, "a string longer than the request"),
        ("a count past the strings", more_args, "a string whose length is cut"),
        ("a cut length", good[..good.len() - 1].to_vec(), "a string whose length is cut"),
        ("too large", vec![1; MAX_REQUEST + 1], "a request larger than 160 KiB"),
    ];
    for (name, bytes, words) in cases {
        assert_eq!(decode(&bytes), Err(Refused(words)), "{name}");
    }
}

#[test]
fn each_part_that_breaks_a_rule_is_refused_by_both_ends() {
    #[rustfmt::skip]
    let cases: Vec<(&str, Request, &str)> = vec![
        ("no program", Request { program: Vec::new(), ..request() }, "no program"),
        ("no directory", Request { cwd: Vec::new(), ..request() }, "no working directory"),
        ("NUL in an argument", Request { args: vec![b"a\0b".to_vec()], ..request() }, "a NUL byte, which no program takes"),
        ("NUL in a value", Request { vars: vec![(b"A".to_vec(), b"\0".to_vec())], ..request() }, "a NUL byte, which no program takes"),
        ("= in a name", Request { vars: vec![(b"A=B".to_vec(), b"c".to_vec())], ..request() }, "a variable whose name is empty or holds ="),
        ("an empty name", Request { vars: vec![(Vec::new(), b"c".to_vec())], ..request() }, "a variable whose name is empty or holds ="),
        ("4097 arguments", Request { args: vec![b"a".to_vec(); MAX_ARGS + 1], ..request() }, "more than 4096 arguments"),
        ("4097 variables", Request { vars: vec![(b"A".to_vec(), Vec::new()); MAX_VARS + 1], ..request() }, "more than 4096 variables"),
        ("too large", Request { args: vec![vec![b'a'; MAX_REQUEST]], ..request() }, "the program, its arguments and its environment exceed 160 KiB"),
    ];
    for (name, broken, words) in cases {
        assert_eq!(broken.encode(), Err(Refused(words)), "{name}: encode");
        // The same request written with no check is refused when read.
        if words != "the program, its arguments and its environment exceed 160 KiB" {
            let bytes = unchecked(&broken);
            assert_eq!(decode(&bytes).map(|_| ()), Err(Refused(words)), "{name}: decode");
        }
    }
}

/// The bytes of `request` with no rule held, as a writer that breaks them.
fn unchecked(request: &Request) -> Vec<u8> {
    let session = if request.session == Session::Tty { 1 } else { 0 };
    let mut out = vec![VERSION, session, u8::from(request.hold), 0];
    out.extend_from_slice(&(request.args.len() as u32).to_le_bytes());
    out.extend_from_slice(&(request.vars.len() as u32).to_le_bytes());
    let mut put = |s: &[u8]| {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s);
    };
    put(request.program.as_slice());
    put(request.arg0.as_slice());
    put(request.cwd.as_slice());
    request.args.iter().for_each(|a| put(a.as_slice()));
    request.vars.iter().for_each(|(k, v)| {
        put(k.as_slice());
        put(v.as_slice());
    });
    out
}

#[test]
fn a_request_runs_only_with_its_own_count_of_descriptors_and_nothing_cut() {
    let held = request();
    let plain = Request { hold: false, ..request() };
    #[rustfmt::skip]
    let cases = [
        (&held, 6, false, Ok(())),
        (&plain, 4, false, Ok(())),
        (&held, 4, false, Err(Refused("a request with another count of descriptors"))),
        (&plain, 6, false, Err(Refused("a request with another count of descriptors"))),
        (&plain, 0, false, Err(Refused("a request with another count of descriptors"))),
        (&plain, 4, true, Err(Refused("a request whose bytes or descriptors were cut"))),
    ];
    for (request, fds, cut, want) in cases {
        assert_eq!(fits(request, fds, cut), want, "hold {}, {fds} fds, cut {cut}", request.hold);
    }
}

#[test]
fn a_reply_reads_back_and_a_broken_one_is_refused() {
    for reply in [Reply::Started(4242), Reply::Failed(2), Reply::Refused, Reply::Exited(9 << 8), Reply::Exited(15)] {
        assert_eq!(Reply::decode(reply.encode()), Ok(reply));
    }
    assert_eq!(Reply::decode([b'P', 0, 0, 0, 0]), Err(Refused("a pid that is not positive")));
    assert_eq!(Reply::decode([b'P', 0xff, 0xff, 0xff, 0xff]), Err(Refused("a pid that is not positive")));
    assert_eq!(Reply::decode([b'Q', 1, 0, 0, 0]), Err(Refused("an unknown reply")));
}
