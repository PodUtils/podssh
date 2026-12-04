//! `podssh ping --under-load --load-apart` over the iroh road (T-666): the
//! download on a second SSH connection to `node://NAME`, which takes a lease
//! of the iroh connection that the keys' connection made, so that the keys
//! and the download go on two QUIC streams of one iroh connection. The node
//! has no pair, and `--iroh-ticket` gives its iroh road, so nothing leaves
//! this host's loopback. The one-connection form runs first, for the figures
//! side by side, and says that it used no second connection.

use super::{command, ran, Lab};

/// The words that the second session's road says with `-v` when it took a
/// new stream of the connection of another session of this process.
const JOINED: &str = "the iroh road: a new stream of this process's connection, for a copy, below a terminal";

#[test]
fn ping_load_apart_puts_the_download_on_a_second_stream_of_one_iroh_connection() {
    let lab = Lab::start("ping-apart");
    let known = lab.known();
    let ticket = format!("--iroh-ticket={}", lab.ticket);
    let ping = |apart: bool| {
        let mut args = vec!["ping", "-v", "--json", "--under-load"];
        if apart {
            args.push("--load-apart");
        }
        args.extend([
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            &known,
            "--ca-file",
            &lab.cert,
            &ticket,
            "node://tester@lab",
        ]);
        let (rc, out, err) = ran(command(&lab.home, &args).env("PODSSH_IROH_RELAY", &lab.url));
        assert_eq!(rc, 0, "--load-apart {apart}: stdout {out}\nstderr {err}");
        let doc: serde_json::Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}\n{err}"));
        let under = doc["destination"]["under_load"].clone();
        assert_eq!(under["idle"]["samples"].as_array().map(Vec::len), Some(40), "{apart}: {under}");
        // On a bare loopback the download can end within its warm-up.
        assert!(under["loaded"]["samples"].as_array().is_some_and(|k| k.len() <= 40), "{apart}: {under}");
        (under, err)
    };

    // One connection: both channels on one SSH stream, no second session.
    let (one, err) = ping(false);
    assert!(one["apart"].is_null(), "{one}");
    assert!(!err.contains(JOINED), "one connection takes no second stream: {err}");

    // Apart: the second connection joined the first's iroh connection, once.
    let (two, err) = ping(true);
    let apart = &two["apart"];
    assert_eq!(apart["shares_iroh"], true, "{two}\n{err}");
    assert!(apart["login_ms"].as_f64().is_some_and(|ms| ms > 0.0), "{apart}");
    assert_eq!(err.matches(JOINED).count(), 1, "one lease joined the connection: {err}");
    // Each run reports its download, so the two figures stand side by side.
    for under in [&one, &two] {
        assert!(under["load"]["bytes"].as_u64().is_some_and(|b| b > 0), "{under}");
    }
}
