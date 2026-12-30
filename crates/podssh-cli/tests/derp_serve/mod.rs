//! `podssh serve NAME --derp` (T-1075), a module of `tests/derp_road.rs`:
//! serve's own sessions over the DERP road of the stand-in servers, while
//! the pair's road, whose relay refuses each connection, connects again by
//! itself beside it. The node is reachable on the DERP road all the while,
//! with a login by serve's authorized key and the command's exit back;
//! `podssh status` shows the DERP road online and the pair's road not;
//! when the node's home goes away, the DERP road moves to the next server by
//! its own loop, and a login over the old ticket finds it there. Unix's, as
//! serve is.

use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::{command, lines_of, run, ticket_in, wait_for, Lab, Node};

/// A pair of the node whose relay is a port of the loopback that refuses
/// each connection, stored under `lab` in the node's cache.
fn store_a_refused_pair(lab: &Lab, port: u16) {
    let relay = podssh_relay::relay::Relay { host: "127.0.0.1".into(), port };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    // The repository's fixture form of a token, which names no credential.
    let token = |kind: &str| format!("testonly{kind}{}", "0".repeat(56 - kind.len()));
    let body = serde_json::json!({
        "name": "p-00112233445566778899aabbccddeeff",
        "node_token": token("node"),
        "connect_token": token("connect"),
        "stop_token": token("stop"),
        "expires": now + 72 * 3600 * 1000,
    });
    let pair = podssh_relay::pair::parse(&relay, body.to_string().as_bytes(), now).expect("a test pair");
    let cache = lab.node_home.join("cache").join("podssh");
    podssh_relay::pair::store_in_first(&[cache], "lab", &pair).expect("the pair stored");
}

/// The roads of the node `lab` in `podssh status`, once the DERP road is
/// online there, within 20 s: (the DERP road's state, the pair's).
fn roads_in_status(lab: &Lab) -> (String, String) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (rc, out, err) = run(&mut command(&lab.node_home, &["status"]));
        assert_eq!(rc, 0, "{err}");
        let line: Value = serde_json::from_str(out.trim()).expect("one line of JSON");
        let node = line["roads"].as_array().and_then(|nodes| nodes.iter().find(|n| n["label"] == "lab").cloned());
        let state = |node: &Value, road: &str| {
            let each = node["roads"].as_array().cloned().unwrap_or_default();
            each.iter().find(|r| r["road"] == road).and_then(|r| r["state"].as_str().map(String::from))
        };
        if let Some(node) = node {
            assert_eq!(node["stale"], false, "{node}");
            if let (Some(derp), Some(pair)) = (state(&node, "derp"), state(&node, "pair")) {
                if derp == "online"
                    && node["roads"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|r| r["road"] == "pair" && r["last_failure"].is_string() && r["since_ms"].is_i64())
                {
                    return (derp, pair);
                }
            }
        }
        assert!(Instant::now() < deadline, "no DERP road online in status within 20 s: {line}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(unix)]
#[test]
fn serve_name_is_reachable_over_the_derp_road_while_the_pair_s_road_connects_again() {
    let lab = Lab::new("serve");
    lab.let_in();
    let (closed, _held) = crate::held_port::refusing();
    store_a_refused_pair(&lab, closed);
    // The session's login key: the lab's host key, made by keygen, and its public half.
    let login = lab.node_home.parent().expect("the lab's home").join("host_key");
    let public = std::fs::read_to_string(login.with_extension("pub")).expect("the public half");
    let (key, allow) = (lab.node_home.join("node.key"), lab.allow.to_string_lossy().into_owned());
    let (key, servers) = (key.to_string_lossy().into_owned(), lab.servers());
    let args: [&str; 15] = [
        "serve",
        "lab",
        "--authorized-key",
        public.trim(),
        "--shell",
        "/bin/sh",
        "--allow",
        &allow,
        "--key",
        &key,
        "--ca-file",
        &lab.ca,
        "--derp",
        "--derp-server",
        &servers,
    ];
    let mut child = command(&lab.node_home, &args).stdin(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let lines = lines_of(&mut child);
    let _node = Node(child);
    let started = wait_for(&lines, "ticket derp:");
    let first = started.iter().find(|l| l.contains("serving")).unwrap_or_else(|| panic!("{started:#?}"));
    assert!(first.contains("podssh serve, in this process"), "{first}");
    assert!(first.contains("the DERP road and the pair's road"), "{first}");
    let ticket = ticket_in(&started, "ticket derp:");

    // A login over the DERP road: serve answers, and the exit comes back.
    let identity = login.to_string_lossy().into_owned();
    let destination = format!("tester@{ticket}");
    let command_line = "echo SERVED-$((40+2)); exit 3";
    let ssh = |servers: &str| {
        let words: [&str; 8] =
            ["-i", &identity, "-o", "IdentitiesOnly=yes", "--derp-server", servers, &destination, command_line];
        run(&mut lab.ssh(&words))
    };
    let (rc, out, err) = ssh(&servers);
    assert_eq!(rc, 3, "stdout {out:?}, stderr {err}");
    assert_eq!(out, "SERVED-42\n", "{err}");

    // Each road's health: the DERP road online, the pair's road not.
    let (derp, pair) = roads_in_status(&lab);
    assert_eq!(derp, "online");
    assert_ne!(pair, "online", "the pair's relay refuses each connection");

    // The DERP road's own loop: its home goes, and it moves to B; the old
    // ticket finds it there, while the pair's road still connects again.
    lab.a.stop();
    let moved = wait_for(&lines, "the ticket is now derp:");
    assert!(moved.last().unwrap().contains(&lab.b.server()), "{moved:#?}");
    let (rc, out, err) = ssh(&servers);
    assert_eq!(rc, 3, "stdout {out:?}, stderr {err}");
    assert_eq!(out, "SERVED-42\n", "{err}");
    drop(lab.runtime);
}
