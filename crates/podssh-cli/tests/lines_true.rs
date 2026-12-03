//! The lines of the black-box pass of 2026-12-03 (T-1108), as a process,
//! offline: each case gives its code and a line that says what happened.
//! The other lines of the entry have tests of their own where they are made
//! (the secret files, the token, serve's keys, the unit's user, doctor's
//! proxy, the certificate beside a key, the vsock hint).

mod pair_harness;

use pair_harness::{podssh, scratch};

/// One row: the words, the code (`None`: any code but 0, where the run
/// stops at the offline mark), a part of the line on stderr, and a part
/// that must not be there.
type Row<'a> = (Vec<&'a str>, Option<i32>, &'a str, &'a str);

#[test]
fn each_line_says_what_happened() {
    let home = scratch("t1108-lines");
    let missing = home.join("no-such-key").display().to_string();
    let said_missing = format!("-i {missing}: there is no file at");
    #[rustfmt::skip]
    let rows: Vec<Row> = vec![
        // F3: a key file of -i that is not there, said before the connection.
        (vec!["ssh", "-i", &missing, "host.example", "true"], None, &said_missing, "panicked"),
        // F14: a scheme in another case, or with one slash, is said with the form meant.
        (vec!["ssh", "vsock:/3", "true"], Some(64), "\"vsock://3\"", "is not a port"),
        (vec!["ssh", "VSOCK://3", "true"], Some(64), "\"vsock://3\"", "is not a port"),
        (vec!["ssh", "-J", "SSH://hop.example", "host.example", "true"], Some(64), "\"ssh://hop.example\"", "is not a port"),
    ];
    for (args, code, says, absent) in rows {
        let (rc, _out, err) = podssh(&home, &args, &[]);
        match code {
            Some(code) => assert_eq!(rc, code, "{args:?}: {err}"),
            None => assert_ne!(rc, 0, "{args:?}: {err}"),
        }
        assert!(err.contains(says), "{args:?}: {err}");
        assert!(!err.contains(absent), "{args:?}: {err}");
    }
    // -q hides the line of a missing key, as OpenSSH's -q hides its warning.
    let (_, _, err) = podssh(&home, &["ssh", "-q", "-i", &missing, "host.example", "true"], &[]);
    assert!(!err.contains(&said_missing), "{err}");
}
