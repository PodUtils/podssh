//! The rule of a name, `pod-identity`'s since T-1242: each refusal in the
//! words that podssh's own rule said (T-1123), word for word, for a net, a
//! tag, a role, a member in a document read, and a new member; but a new
//! member's upper-case letter names what a member's name takes, whole, in
//! the form of a label's refusal (T-1251): before, it was said as "takes
//! lower-case letters alone", though digits, '-' and '_' are taken.

use super::doc::{check_member_name, check_name, MEMBER_TAKES, NAME_MOST};

/// The cause after a character that a name does not take.
const NOT_ALLOWED: &str = "is not allowed: letters, digits, '-' and '_' alone, and no dot";

/// One row: a name, the refusal of `check_name`, and that of
/// `check_member_name` (`None`: taken).
type Row = (String, Option<String>, Option<String>);

fn rows() -> Vec<Row> {
    let both = |name: &str, why: String| (name.to_string(), Some(why.clone()), Some(why));
    let fits = |name: &str| (name.to_string(), None, None);
    let x = |n: usize| "x".repeat(n);
    let accent = "é".repeat(40);
    let dash_long = format!("-{}", x(70));
    vec![
        fits("lab"),
        fits("web-01"),
        fits("a_b"),
        fits("a1_b"),
        fits(&x(NAME_MOST)),
        ("X".into(), None, Some(format!("\"X\" is not a name: 'X' is upper case: {MEMBER_TAKES}"))),
        ("Lab".into(), None, Some(format!("\"Lab\" is not a name: 'L' is upper case: {MEMBER_TAKES}"))),
        both("", "\"\" is not a name: it is empty".into()),
        both("-lab", "\"-lab\" is not a name: it begins with '-'".into()),
        both("lab.example", format!("\"lab.example\" is not a name: '.' {NOT_ALLOWED}")),
        both("a b", format!("\"a b\" is not a name: ' ' {NOT_ALLOWED}")),
        both("a/b", format!("\"a/b\" is not a name: '/' {NOT_ALLOWED}")),
        both("\u{fc}ber", format!("\"\u{fc}ber\" is not a name: '\u{fc}' {NOT_ALLOWED}")),
        // Longer than a name: quoted, cut after 32 characters.
        both(&x(64), format!("\"{}\"... is not a name: it has 64 characters, 63 at most", x(32))),
        // The length goes before the first '-' of a long name.
        both(&dash_long, format!("\"-{}\"... is not a name: it has 71 characters, 63 at most", x(31))),
        // A long name beyond ASCII is said by its first such character.
        both(&accent, format!("\"{}\"... is not a name: 'é' {NOT_ALLOWED}", "é".repeat(32))),
    ]
}

#[test]
fn each_refusal_of_a_name_is_said_as_before_the_take() {
    for (name, net, member) in rows() {
        assert_eq!(check_name(&name).err(), net, "{name:?}");
        assert_eq!(check_member_name(&name).err(), member, "{name:?} as a new member");
    }
    assert_eq!(NAME_MOST, 63);
    // What a member's name takes is said whole: no rule that leaves out its
    // digits, '-' and '_', or lets upper case in.
    assert!(MEMBER_TAKES.contains("lower-case letters, digits, '-' and '_' alone"));
}
