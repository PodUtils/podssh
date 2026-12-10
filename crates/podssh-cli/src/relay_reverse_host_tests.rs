//! The tests of `relay_reverse_host`: the relay's `503` of a host with no
//! reverse road becomes the one line, and other answers keep their words.

use super::*;

/// One table: each pairing answer, whether it is the missing road, and the
/// exit code that the refusal carries.
#[test]
fn a_503_that_names_the_reverse_road_is_one_line_and_exit_69() {
    let cases = [
        (": reverse: unavailable", true),
        (": 503 reverse: unavailable (this relay has no pairs)", true),
        (": relay: stopping", false),
        ("", false),
    ];
    for (detail, named) in cases {
        let e = PairError::NotIssued { detail: detail.to_string() };
        assert_eq!(not_served(&e), named, "{detail}");
        let refusal = refusal_at(&e, "pool.example");
        assert_eq!(refusal.code, 69, "{detail}");
        assert_eq!(refusal.message.starts_with("pool.example does not serve the reverse road"), named, "{detail}");
    }
    let other = PairError::Failed { status: 500, detail: String::new() };
    assert!(!not_served(&other));
    let said = refusal_at(&PairError::Forbidden { detail: String::new(), once: false }, "h").code;
    assert_eq!(said, Fault::Auth.code(), "another answer keeps its own code");
    assert!(line("h").contains("reverse.enabled") && line("h").contains("relay status"));
}

#[test]
fn status_says_whether_pairs_are_made() {
    assert_eq!(status_words(Some(true)), "; reverse road on, pairs: yes");
    assert_eq!(status_words(Some(false)), "; pairs: no");
    assert_eq!(status_words(None), "");
}

/// One table: what the hosts said, and doctor's line `reverse road`.
#[test]
fn doctor_names_the_hosts_that_serve_the_reverse_road() {
    type Case<'a> = (&'a [(&'a str, Option<bool>)], Option<Result<&'a str, ()>>);
    let cases: [Case; 5] = [
        (&[], None),
        (&[("a", Some(true)), ("b", Some(false))], Some(Ok("served by a"))),
        (&[("a", Some(true)), ("b", Some(true))], Some(Ok("served by a, b"))),
        (&[("a", Some(false)), ("b", None)], Some(Ok("no host of this run's list serves it"))),
        (&[("a", None)], Some(Err(()))),
    ];
    for (said, want) in cases {
        let got = doctor_words(said);
        match (&got, want) {
            (None, None) | (Some(Err(_)), Some(Err(()))) => {}
            (Some(Ok(words)), Some(Ok(part))) => assert!(words.contains(part), "{said:?}: {words}"),
            _ => panic!("{said:?}: {got:?}"),
        }
    }
}

/// Only the host with no reverse road gets podssh's line; each other end
/// keeps the words that it has.
#[test]
fn the_end_words_are_podssh_s_for_a_host_with_no_road_only() {
    assert_eq!(end_words(true, "the crate's".into(), "h.test"), line("h.test"));
    assert_eq!(end_words(false, "the pair expired".into(), "h.test"), "the pair expired");
}
