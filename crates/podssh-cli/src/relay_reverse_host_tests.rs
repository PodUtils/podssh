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
