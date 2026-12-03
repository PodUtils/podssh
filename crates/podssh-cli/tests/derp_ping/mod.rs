//! `podssh ping` over the DERP road (T-660): `--under-load` and
//! `--connect-runs` reach the node of a `derp:` ticket through the road that
//! `podssh ssh` takes to it (`node_roads::reach_any`, T-782), so that the
//! matrix of what a user feels (`scripts/feel-matrix.py`, its row derp) can
//! measure the road. The client's key is let in before the node starts, as
//! the matrix lets in its own; `ping` has no `--derp-server`, so the
//! variable names the test's servers.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use podssh_relay::identity::file::{self, Place};
use podssh_relay::session::OsEntropy;

use super::{run_within, ticket_in, Lab};

/// Room for 40 keys idle, 3 s of warm-up, 40 keys beside the download and
/// two cold connects, each over a stand-in DERP server of this host.
const PING_LIMIT: Duration = Duration::from_secs(120);

#[test]
fn ping_measures_the_echo_beside_a_download_and_cold_connects_over_the_derp_road() {
    let lab = Lab::new("ping");
    // The client's key of its cache, where `ping` and `ssh` look.
    let key = PathBuf::from(&lab.client_home).join("cache").join("podssh").join("client.key");
    podssh_relay::cache::private_dir(key.parent().unwrap()).unwrap();
    let made = file::load(&Place::File(key), &mut OsEntropy).expect("the client's key");
    let mut list = std::fs::OpenOptions::new().append(true).open(&lab.allow).unwrap();
    writeln!(list, "{} the client of ping", made.identity.public().fingerprint()).unwrap();
    drop(list);
    let (_node, _lines, started) = lab.node(&["--derp", "--derp-server", &lab.servers()]);
    let ticket = ticket_in(&started, "ticket derp:");
    let (servers, destination) = (lab.servers(), format!("tester@{ticket}"));
    let known = format!("UserKnownHostsFile={}", lab.known);
    let args = [
        "ping",
        "--json",
        "--under-load",
        "--connect-runs",
        "2",
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=accept-new",
        "-o",
        known.as_str(),
        "--ca-file",
        lab.ca.as_str(),
        destination.as_str(),
    ];
    let mut cmd = super::command(&lab.client_home, &args);
    let (rc, out, err) = run_within(cmd.env("PODSSH_DERP_SERVER", &servers), PING_LIMIT);
    assert_eq!(rc, 0, "stdout {out}\nstderr {err}");
    let doc: serde_json::Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}\n{err}"));
    let far = &doc["destination"];
    assert!(far["error"].is_null(), "{far}");
    let under = &far["under_load"];
    assert_eq!(under["keys"].as_u64(), Some(40), "{under}");
    assert_eq!(under["idle"]["samples"].as_array().map(Vec::len), Some(40), "each idle key came back: {under}");
    // On a bare loopback the download can end within its warm-up: then no
    // key is beside it, and the record says so with no figure.
    assert!(under["loaded"]["samples"].as_array().is_some_and(|k| k.len() <= 40), "{under}");
    let connect = &far["connect"];
    assert_eq!(connect["samples_ms"].as_array().map(Vec::len), Some(2), "two cold connects: {connect}");
    // The plain measures do not run beside it.
    assert!(far["echo"].is_null() && far["down"].is_null() && far["up"].is_null(), "{far}");
    drop(lab.runtime);
}
