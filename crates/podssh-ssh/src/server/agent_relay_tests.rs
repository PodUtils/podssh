use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::Path;

use super::{listening, with_agent, Relay, VARIABLE};

fn os(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    pairs.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))).collect()
}

/// One rule for the environment: serve's own `SSH_AUTH_SOCK` never reaches
/// the child, and the socket's path is the only one.
#[test]
fn the_child_gets_the_relays_socket_and_no_other() {
    let cases: &[(&[(&str, &str)], usize)] = &[
        (&[], 1),
        (&[("PATH", "/bin")], 2),
        (&[("SSH_AUTH_SOCK", "/host/agent"), ("PATH", "/bin")], 2),
        (&[("SSH_AUTH_SOCK", "/a"), ("SSH_AUTH_SOCK", "/b")], 1),
    ];
    for (given, want) in cases {
        let env = with_agent(os(given), Path::new("/run/relay.sock"));
        let socks: Vec<_> = env.iter().filter(|(k, _)| k == VARIABLE).collect();
        assert_eq!(env.len(), *want, "{given:?}");
        assert_eq!(socks.len(), 1, "{given:?}");
        assert_eq!(socks[0].1, "/run/relay.sock", "{given:?}");
    }
}

/// The socket is private (0600 in a directory of 0700), answers each request
/// with the agent's refusal while no client is the operator, and goes with
/// the relay.
#[tokio::test]
async fn a_relay_with_no_operator_refuses_at_once_and_cleans_up() {
    let tmp = std::env::temp_dir();
    let relay = Relay::bind(Some(tmp.as_os_str())).expect("a socket");
    relay.start();
    let path = relay.path().to_path_buf();
    let dir = path.parent().unwrap().to_path_buf();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    let seen = tokio::task::spawn_blocking({
        let path = path.clone();
        move || {
            let mut stream = UnixStream::connect(&path).expect("connect");
            stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            // SSH_AGENTC_REQUEST_IDENTITIES, twice: a program may ask again.
            let mut answers = Vec::new();
            for _ in 0..2 {
                stream.write_all(&[0, 0, 0, 1, 11]).unwrap();
                let mut answer = [0u8; 5];
                stream.read_exact(&mut answer).expect("an answer, not a hang");
                answers.push(answer);
            }
            answers
        }
    })
    .await
    .unwrap();
    assert_eq!(seen, vec![[0, 0, 0, 1, 5]; 2]);
    drop(relay);
    assert!(!path.exists() && !dir.exists(), "the socket and its directory go with the relay");
}

/// `PODSSH_LISTEN` turns the socket off as it does each listener; a value
/// that is neither yes nor no turns it off too, and the line names it.
#[test]
fn podssh_listen_decides_the_socket() {
    for (value, bound) in [
        (None, true),
        (Some(""), true),
        (Some("yes"), true),
        (Some(" On "), true),
        (Some("1"), true),
        (Some("no"), false),
        (Some("OFF"), false),
        (Some("0"), false),
        (Some("maybe"), false),
    ] {
        let got = listening(value);
        assert_eq!(got.is_ok(), bound, "{value:?}");
        if let (Err(line), Some(value)) = (got, value) {
            assert!(line.contains(value), "{line}");
        }
    }
}
