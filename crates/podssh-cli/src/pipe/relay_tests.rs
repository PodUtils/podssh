//! The relay's Close of a session, as `pipe`'s `relay:` and `proxy` read it:
//! one table of the codes for both commands (T-1250), as both carry their
//! session with [`super::carried`] and judge its end with [`super::closed`].

use super::closed;

/// A Close's code and reason, and the exit code and first line it gives.
type Case<'a> = (Option<u16>, &'a str, Option<(i32, &'a str)>);

/// Each code of a Close, with its reason: the exit code, and the first line
/// that says it. 1000 and a Close with no code are a normal end (0, no line);
/// each other code is the relay's abnormal end (69), its `CODE REASON` as
/// the relay wrote it, after the hop.
#[test]
fn only_a_normal_close_is_a_success_and_each_other_code_says_the_relay_s_line() {
    let target = "127.0.0.1:2222";
    let cases: &[Case] = &[
        (None, "", None),
        (Some(1000), "", None),
        (Some(1000), "target closed", None),
        // The testers' case: a target that sent bytes, then reset.
        (
            Some(1011),
            "target read failed: Connection reset by peer",
            Some((69, "the relay closed the session: 1011 target read failed: Connection reset by peer")),
        ),
        (
            Some(1011),
            "connect failed: Connection refused",
            Some((69, "the relay lost its connection to 127.0.0.1:2222: 1011 connect failed: Connection refused")),
        ),
        (Some(1001), "idle timeout", Some((69, "the relay ended the session at one of its limits: 1001 idle timeout"))),
        (
            Some(1013),
            "client receive backlog",
            Some((69, "the connection between podssh and the relay broke: 1013 client receive backlog")),
        ),
        (Some(1008), "policy", Some((69, "the relay closed the session: 1008 policy"))),
        (Some(4000), "something new", Some((69, "the relay closed the session: 4000 something new"))),
    ];
    for (code, reason, want) in cases {
        let verdict = closed(*code, reason, target, false);
        match (want, &verdict) {
            (None, None) => {}
            (Some((exit, first)), Some((got, lines))) => {
                assert_eq!(got, exit, "{code:?} {reason}: {lines:?}");
                assert_eq!(lines.first().map(String::as_str), Some(*first), "{code:?} {reason}");
            }
            _ => panic!("{code:?} {reason}: want {want:?}, got {verdict:?}"),
        }
    }
}
