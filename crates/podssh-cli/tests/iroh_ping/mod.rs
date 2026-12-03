//! `podssh ping` over the iroh road (T-660): `--under-load` and
//! `--connect-runs` reach the node of an `iroh:` ticket through the road that
//! `podssh ssh` takes to it (`node_roads::reach_any`, T-782), so that the
//! matrix of what a user feels (`scripts/feel-matrix.py`, its row iroh) can
//! measure the road. The client's key is let in before the node starts, as
//! the matrix lets in its own; the relay is the test's, on the loopback, and
//! named by the variable, as `ping` has no `--iroh-relay`.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use pod_iroh::keys::{self, Place};

use super::{command, line_with, lines_of, run, scratch, wait_for, Node};

// `--load-apart`: the download on a second stream of one iroh connection (T-666).
mod apart;

/// Room for 40 keys idle, 3 s of warm-up, 40 keys beside the download and
/// two cold connects, each over a relay of this host.
const PING_LIMIT: Duration = Duration::from_secs(120);

/// `cmd` to its end within [`PING_LIMIT`]: (code, stdout, stderr). Each pipe
/// is read on its own thread, so a full pipe does not hold the child.
fn ran(cmd: &mut Command) -> (i32, String, String) {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("it runs");
    let read = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let out = read(Box::new(child.stdout.take().expect("stdout")));
    let err = read(Box::new(child.stderr.take().expect("stderr")));
    let deadline = Instant::now() + PING_LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("podssh ping did not end within {} s: {}", PING_LIMIT.as_secs(), err.join().unwrap_or_default());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    (status.code().unwrap_or(-1), out.join().unwrap_or_default(), err.join().unwrap_or_default())
}

/// The far ends of a run, on this host's loopback: an iroh relay of the
/// test, an SSH server, and a node with no pair in front of it whose
/// allowlist holds the client's key of its cache. The node stops on drop.
struct Lab {
    home: std::path::PathBuf,
    cert: String,
    url: String,
    ticket: String,
    _node: Node,
    // Dropped in this order: the relay, then the runtime whose tasks serve it.
    _relay: pod_iroh::test_relay::TestRelay,
    _runtime: tokio::runtime::Runtime,
}

impl Lab {
    fn start(name: &str) -> Lab {
        let home = scratch(name);
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let relay = runtime.block_on(pod_iroh::test_relay::spawn(&home)).expect("a relay on the loopback");
        let host_key = home.join("host_key").to_string_lossy().into_owned();
        let (rc, _, err) = run(&home, &["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &host_key]);
        assert_eq!(rc, 0, "{err}");
        let port = runtime.block_on(super::ssh_harness::start(Path::new(&host_key)));
        let (cert, url) = (relay.cert.to_string_lossy().into_owned(), relay.url.to_string());

        // The client's key of its cache, where `ping` and `ssh` look, in the
        // node's allowlist before the node starts.
        let key_file = home.join("cache").join("podssh").join("client.key");
        podssh_relay::cache::private_dir(key_file.parent().unwrap()).unwrap();
        let key = podssh_cli::iroh_way::load_key(&Place::File(key_file), &mut podssh_relay::session::OsEntropy)
            .expect("the client's key");
        let allow = home.join("allow");
        std::fs::write(&allow, format!("{} the test's client\n", keys::fingerprint(&key.public()))).unwrap();

        let (allow_text, node_key) = (allow.to_string_lossy().into_owned(), home.join("node.key"));
        let (target, node_key) = (format!("127.0.0.1:{port}"), node_key.to_string_lossy().into_owned());
        let node_args = [
            "node",
            "lab",
            &target,
            "--iroh",
            "--iroh-relay",
            &url,
            "--ca-file",
            &cert,
            "--iroh-allow",
            &allow_text,
            "--iroh-key",
            &node_key,
        ];
        let mut child =
            command(&home, &node_args).stdin(Stdio::null()).stderr(Stdio::piped()).spawn().expect("the node");
        let lines = lines_of(&mut child);
        let node = Node(child);
        let started = wait_for(&lines, "ticket iroh:");
        let ticket_line = line_with(&started, "ticket iroh:");
        let ticket = ticket_line[ticket_line.find("iroh:").unwrap()..].trim().to_string();
        Lab { home, cert, url, ticket, _node: node, _relay: relay, _runtime: runtime }
    }

    /// The option that keeps the node's host key in the lab's own file.
    fn known(&self) -> String {
        format!("UserKnownHostsFile={}", self.home.join("known_hosts").display())
    }
}

#[test]
fn ping_measures_the_echo_beside_a_download_and_cold_connects_over_the_iroh_road() {
    let lab = Lab::start("ping");
    let (home, cert, url, ticket) = (&lab.home, &lab.cert, &lab.url, &lab.ticket);
    let known = lab.known();
    let destination = format!("tester@{ticket}");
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
        &known,
        "--ca-file",
        cert,
        &destination,
    ];
    let (rc, out, err) = ran(command(home, &args).env("PODSSH_IROH_RELAY", url));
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
    assert!(under["apart"].is_null(), "one connection: {under}");
}
