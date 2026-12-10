use super::*;

/// ECH-1: each word is its choice and pod-tls's mode; `auto` and `yes` are
/// both `On`, and another word is refused with the four words.
#[test]
fn each_word_is_its_choice_and_its_mode() {
    let table: [(Option<&str>, Option<Choice>, Option<Mode>); 9] = [
        (None, None, None),
        (Some(" "), None, None),
        (Some("auto"), Some(Choice::Auto), Some(Mode::On)),
        (Some(" AUTO "), Some(Choice::Auto), Some(Mode::On)),
        (Some("yes"), Some(Choice::Yes), Some(Mode::On)),
        (Some("on"), Some(Choice::Yes), Some(Mode::On)),
        (Some("no"), Some(Choice::No), Some(Mode::Off)),
        (Some("0"), Some(Choice::No), Some(Mode::Off)),
        (Some("Strict"), Some(Choice::Strict), Some(Mode::Strict)),
    ];
    for (word, choice, mode) in table {
        let parsed = Choice::parse(word).unwrap();
        assert_eq!(parsed, choice, "{word:?}");
        assert_eq!(parsed.map(Choice::mode), mode, "{word:?}");
        if let Some(choice) = parsed {
            assert_eq!(Choice::parse(Some(choice.word())), Ok(Some(choice)), "the word reads back");
        }
    }
    assert_eq!(Choice::parse(Some("maybe")), Err("give auto, yes, no or strict".to_string()));
    for mode in [Mode::Off, Mode::On, Mode::Strict] {
        assert_eq!(Choice::of(mode).mode(), mode);
    }
}

/// ECH-2: no name of a reserved suffix is read under `auto`; a public name
/// is, and a name that only ends in the letters of a suffix is too.
#[test]
fn a_reserved_name_is_not_read() {
    for name in ["relay.test", "a.b.example", "x.invalid", "localhost", "box.local", "h.home.arpa", "example.org."] {
        assert!(reserved(name), "{name}");
        assert!(not_read(name).is_some_and(|why| why.contains("reserved suffix")), "{name}");
    }
    for name in ["relay.example.dev", "contest.com", "mytest", "podssh-test.trycloudflare.com", "github.com"] {
        assert!(!reserved(name), "{name}");
    }
}

/// ECH-3: under `auto` a read that does not answer ends at [`AUTO_READ`],
/// never at the caller's longer bound; a reserved name is not read at all;
/// outside `auto` the caller's bound holds, and an answer passes as it was.
#[tokio::test(start_paused = true)]
async fn a_read_that_hangs_costs_auto_its_short_bound() {
    let long = Instant::now() + Duration::from_secs(4);
    let start = Instant::now();
    let hung = read_within(true, "relay.example.dev", long, |_| std::future::pending()).await;
    assert_eq!(hung, Err("no resolver answered in time".to_string()));
    assert_eq!(start.elapsed(), AUTO_READ, "auto's bound, not the caller's");

    let start = Instant::now();
    let long = start + Duration::from_secs(4);
    let asked = read_within(false, "relay.example.dev", long, |_| std::future::pending()).await;
    assert!(asked.is_err());
    assert_eq!(start.elapsed(), Duration::from_secs(4), "the caller's bound where ECH was asked for");

    let skipped = read_within(true, "relay.test", long, |_| async { panic!("a reserved name is not read") }).await;
    assert!(skipped.is_err_and(|why| why.starts_with("no read under ECH auto")));

    let published = Published { list: vec![1, 2, 3], ttl: Some(60) };
    let given = published.clone();
    let read = read_within(true, "relay.example.dev", long, move |_| async move { Ok(Some(given)) }).await;
    assert_eq!(read, Ok(Some(published)));
}

/// ECH-4: one rule of the roads over QUIC under each mode (T-1262), as
/// T-1259's table holds the relay's QUIC: under strict, a road whose hello
/// would name a name that was to be sealed sends nothing, the servers of
/// Hysteria and TUIC (the run's trust, a pin's link too) alike; an address,
/// a name of one label and a TLS of its own roots (the quick tunnel's edge,
/// whose HTTP/2 hello is as plain) go as a TCP road's plain hello would;
/// the other modes hold nothing back.
#[test]
fn strict_ech_holds_back_each_quic_hello_that_was_to_be_sealed() {
    let own = crate::tls::client_config(&crate::tls::default_roots()).expect("podssh's roots make a configuration");
    let caller = Trust::caller(own).expect("a configuration of its own roots");
    let file = Trust::File("/etc/own-ca.pem".into());
    // (road, mode, the hello's name, trust, held back)
    type Row<'a> = (&'a str, Mode, &'a str, &'a Trust, bool);
    #[rustfmt::skip]
    let rows: &[Row] = &[
        ("hysteria", Mode::Strict, "h.example.dev",     &Trust::Default, true),
        ("hysteria", Mode::Strict, "h.example.dev",     &file,           true),
        ("hysteria", Mode::Strict, "relay.test",        &Trust::Default, true),
        ("hysteria", Mode::Strict, "192.0.2.7",         &Trust::Default, false),
        ("hysteria", Mode::Strict, "[2001:db8::7]",     &Trust::Default, false),
        ("hysteria", Mode::On,     "h.example.dev",     &Trust::Default, false),
        ("hysteria", Mode::Off,    "h.example.dev",     &Trust::Default, false),
        ("tuic",     Mode::Strict, "t.example.dev.",    &Trust::Default, true),
        ("tuic",     Mode::Strict, "box",               &Trust::Default, false),
        ("tuic",     Mode::On,     "t.example.dev",     &file,           false),
        ("edge",     Mode::Strict, "quic.cftunnel.com", &caller,         false),
        ("edge",     Mode::On,     "quic.cftunnel.com", &caller,         false),
    ];
    for &(road, mode, name, trust, held) in rows {
        let ech = Ech::new();
        ech.set_mode(mode);
        let line = quic_held_by(&ech, name, trust);
        assert_eq!(line.is_some(), held, "{road} {mode:?} {name}: {line:?}");
        // Held back exactly where a TCP road would seal or refuse.
        assert_eq!(held, mode == Mode::Strict && ech.wanted(name, trust), "{road} {mode:?} {name}");
        if let Some(line) = line {
            assert!(line.contains(&format!("would name {name} in the clear")), "{line}");
            assert!(line.ends_with("PODSSH_ECH=strict sends no plain hello"), "{line}");
        }
    }
}
