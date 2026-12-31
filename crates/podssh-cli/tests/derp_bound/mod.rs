//! `ConnectTimeout` and the DERP road (T-1278): a node that is stopped never
//! answers, and the road waits for it. The bound is the smaller of the road's
//! own 15 s and `ConnectTimeout`, and the line says which ended the wait. A
//! ticket pasted after `derp:` again reads as the ticket. The stand-in DERP
//! server drops each packet to a key that is not there, as a derper does.

use std::time::{Duration, Instant};

use super::ssh_harness::GREETING;
use super::{run_within, ticket_in, Lab, LIMIT};

#[test]
fn a_stopped_node_ends_the_derp_road_at_connect_timeout_with_the_line_that_says_so() {
    let lab = Lab::new("bound-stopped");
    lab.let_in();
    let (node, _lines, started) = lab.node(&["--derp", "--derp-server", &lab.a.server()]);
    let ticket = ticket_in(&started, "ticket derp:");
    // The node stops: the ticket stays good, and nobody answers at its key.
    drop(node);
    let (destination, server) = (format!("tester@{ticket}"), lab.a.server());
    let began = Instant::now();
    let (rc, out, err) =
        run_within(&mut lab.ssh(&["-o", "ConnectTimeout=2", "--derp-server", &server, &destination, "greet"]), LIMIT);
    let took = began.elapsed();
    assert_eq!(rc, 255, "stdout {out:?}, stderr {err}");
    assert!(err.contains("in 2 s: it may be offline") && err.contains("(ConnectTimeout)"), "{err}");
    assert!(took < Duration::from_secs(6), "the bound of 2 s, not the road's 6 s per server, ended it: {took:?}");
    let (rc, _, error) = run_within(
        &mut lab.ssh(&[
            "-o",
            "ConnectTimeout=2",
            "--derp-server",
            &server,
            "--derp-ticket",
            &ticket,
            "node://tester@lab",
            "greet",
        ]),
        LIMIT,
    );
    assert_eq!(rc, 255);
    // The server's own wait can end at the same moment, and is then named too.
    let last = error.lines().last().unwrap();
    assert!(last.contains("in 2 s: it may be offline") && last.ends_with("(ConnectTimeout)"), "{error}");
    drop(lab.runtime);
}

#[test]
fn a_ticket_pasted_after_the_scheme_again_is_the_same_destination() {
    let lab = Lab::new("bound-twice");
    lab.let_in();
    let (_node, _lines, started) = lab.node(&["--derp", "--derp-server", &lab.servers()]);
    let ticket = ticket_in(&started, "ticket derp:");
    let (destination, servers) = (format!("tester@derp:{ticket}"), lab.servers());
    let (rc, out, err) = run_within(&mut lab.ssh(&["--derp-server", &servers, &destination, "greet"]), LIMIT);
    assert_eq!(rc, 0, "stdout {out:?}, stderr {err}");
    assert_eq!(out, GREETING);
    drop(lab.runtime);
}

/// A single CLI invocation starts while the node is down. Wait for its
/// notice before restarting the node so machine speed cannot mask a missed retry.
#[test]
fn a_cold_login_runs_its_command_when_the_node_returns() {
    use super::{lines_of, wait_for, Node};
    use std::io::Read;
    use std::process::Stdio;

    let lab = Lab::new("cold-login");
    lab.let_in();
    let server = lab.servers();
    let flags = ["--derp", "--derp-server", &server];
    let (node, _, started) = lab.node(&flags);
    let ticket = ticket_in(&started, "ticket derp:");
    drop(node);
    let cmd = lab.ssh(&["--derp-server", &server, "--derp-ticket", &ticket, "node://tester@lab", "greet"]);
    let mut client = Node({
        let mut cmd = cmd;
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
    });
    let lines = lines_of(&mut client.0);
    wait_for(&lines, "waiting up to");
    let (_node, _lines, _started) = lab.node(&flags);
    let deadline = Instant::now() + LIMIT;
    let status = loop {
        if let Some(status) = client.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "login did not finish");
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut out = String::new();
    client.0.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    assert_eq!((status.code(), out.as_str()), (Some(0), GREETING));
    assert!(!lines.iter().any(|line| line.contains("waiting up to")));
}
