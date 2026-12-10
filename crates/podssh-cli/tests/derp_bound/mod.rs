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
