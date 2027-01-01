//! The end of a session through the role, as `pipe`'s `relay:` and `proxy`
//! read it, on each road (T-1250): a target that sends `hello` and closes
//! ends each with 0; one that sends `hello` and resets ends each with the
//! relay's line, the word of its cause and 74, as bytes moved: never 0, as a
//! cut transfer is no success. `proxy`
//! takes the contract's road with `PODSSH_RELAY_LAYER=no` and the resumable
//! layer with `yes`, where the role's far end must give the reset's cause
//! in its `CLOSE` (pod-session, podcrates). Unix alone: a close with bytes
//! unread is a reset there, which the target of a reset needs.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::throughput_harness::Session;
use crate::{relay_flags, role, LIMIT};

/// What the client sends: a target that resets leaves it unread, so that
/// its close is a reset (RST) and not TCP's end.
const SENT: &[u8] = b"ping\n";

/// How a target of the test ends, after its `hello`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ends {
    /// It reads what the client sent, then closes.
    Closes,
    /// It leaves what the client sent unread, and closes: a reset.
    Resets,
}

/// The road of a run: a command, and `PODSSH_RELAY_LAYER` for `proxy`.
#[derive(Debug, Clone, Copy)]
enum Road {
    Pipe,
    ProxyContract,
    ProxyLayer,
}

/// A target on the loopback that greets each connection with `hello`, then
/// ends as `ends` says: its port.
fn target(ends: Ends) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = stream.write_all(b"hello\n");
                match ends {
                    Ends::Closes => {
                        let mut got = [0u8; SENT.len()];
                        let _ = stream.read_exact(&mut got);
                    }
                    Ends::Resets => {
                        // The client's bytes came, and stay unread; the
                        // relay's half-close may come after them.
                        let mut peeked = [0u8; 1];
                        let _ = stream.peek(&mut peeked);
                        std::thread::sleep(Duration::from_millis(300));
                    }
                }
            });
        }
    });
    port
}

/// The run of `road` to `127.0.0.1:port` through `flags`, with [`SENT`] on
/// its stdin, then its end: (exit code, stdout, stderr).
fn run(s: &Session, flags: &[String], road: Road, port: u16) -> (Option<i32>, String, String) {
    let to = ["127.0.0.1".to_string(), port.to_string()];
    let mut args = match road {
        Road::Pipe => vec!["pipe".to_string()],
        Road::ProxyContract | Road::ProxyLayer => vec!["proxy".to_string()],
    };
    args.extend(flags.iter().cloned());
    match road {
        Road::Pipe => args.extend(["stdio".to_string(), format!("relay:{}:{}", to[0], to[1])]),
        Road::ProxyContract | Road::ProxyLayer => args.extend(to),
    }
    let mut cmd: Command = s.command(&args);
    for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "PODSSH_RELAY", "PODSSH_RELAY_TOKEN"] {
        cmd.env_remove(name);
    }
    let layer = match road {
        Road::ProxyLayer => "yes",
        Road::Pipe | Road::ProxyContract => "no",
    };
    cmd.env("PODSSH_RELAY_LAYER", layer);
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(SENT);
    drop(stdin);
    let deadline = Instant::now() + LIMIT;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("{road:?} did not end within {LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

/// One row: `road` to a target that `ends` so gives `hello`, then 0 for a
/// close and 74 with the relay's line for a reset.
fn check(s: &Session, flags: &[String], road: Road, ends: Ends) {
    let (code, out, err) = run(s, flags, road, target(ends));
    let events = std::fs::read_to_string(s.home.join("fake-relay-normal-events.log")).unwrap_or_default();
    assert_eq!(out, "hello\n", "{road:?} {ends:?}: the target's bytes came first: {err}; the role: {events}");
    match ends {
        Ends::Closes => assert_eq!(code, Some(0), "{road:?}: the target's close is a success: {err}"),
        Ends::Resets => {
            assert_eq!(code, Some(74), "{road:?}: a reset is no success: {err}; the role: {events}");
            let line = err.lines().find(|l| l.contains("target read failed"));
            assert!(line.is_some_and(|l| l.ends_with("[cause: unavailable]")), "{road:?}: the relay's line: {err}");
            assert_eq!(err.lines().filter(|l| l.contains("target read failed")).count(), 1, "one line: {err}");
        }
    }
}

#[test]
fn a_reset_ends_pipe_and_proxy_with_the_relay_s_line_and_74_and_a_close_with_0() {
    let s = Session::start("serve-layer-abnormal");
    let Some(cell) = role(&s, &["--allow-private"]) else { return };
    let flags = relay_flags(&cell);
    #[rustfmt::skip]
    let rows = [
        (Road::Pipe, Ends::Closes),
        (Road::Pipe, Ends::Resets),
        (Road::ProxyContract, Ends::Closes),
        (Road::ProxyContract, Ends::Resets),
        (Road::ProxyLayer, Ends::Closes),
    ];
    for (road, ends) in rows {
        check(&s, &flags, road, ends);
    }
}

/// The testers' case: `proxy` to a role that offers the layer. Its far end
/// sends the same `CLOSE` with no reason after a target's reset as after its
/// close (pod-session at podcrates v0.92.0), so this row waits for the take
/// of the tag whose `CLOSE` names the cause.
#[test]
#[ignore = "waits for pod-session's reason in the CLOSE after a target's failed read (T-1250's COORD to podcrates)"]
fn a_reset_in_the_layer_ends_proxy_with_the_relay_s_line_and_74() {
    let s = Session::start("serve-layer-abnormal-layer");
    let Some(cell) = role(&s, &["--allow-private"]) else { return };
    check(&s, &relay_flags(&cell), Road::ProxyLayer, Ends::Resets);
}
