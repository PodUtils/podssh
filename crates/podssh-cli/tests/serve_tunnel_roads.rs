//! `podssh serve NAME` with a named tunnel of Cloudflare's beside its pair's
//! road (T-1075), against a stand-in of the edge and the stand-in relay of
//! the reverse road. The edge is podssh-relay's `quick::stand_in` behind a
//! TLS server of the test's CA for `h2.cftunnel.com`, which
//! `PODSSH_TEST_TUNNEL_EDGE` names, its CA in `PODSSH_TEST_TUNNEL_EDGE_CA`
//! (`edge_harness`); the relay is `scripts/fake-relay.py`.
//!
//! serve NAME `--tunnel-token-file` registers both connections of the tunnel
//! with the token's account and tunnel; `podssh status` shows the roads
//! `tunnel` and `pair` online; a visitor of the tunnel is a session of
//! serve's resumable layer, whose greeting comes first. Then the edge drops
//! each connection and refuses new ones: the tunnel connects again
//! (`connecting`, with the line why), while the pair's road stays online
//! and a login over it runs its command. The edge takes connections again,
//! and the tunnel registers again and is online.
//!
//! A client of `node://NAME` whose net names the tunnel for NAME (T-1113)
//! races it beside the pair's road. Its proxy refuses the relay at first, so
//! the tunnel carries the session: lines go to the node and come back. Then
//! the proxy lets the relay through and the edge drops the tunnel: the
//! session resumes on the pair's road, and each line after the drop comes
//! back once, in its order. No credential of Cloudflare Access reaches the
//! tunnel's name, which the user did not name for them. Unix's; a host with
//! neither Python nor openssl says that the test did not run.

#![cfg(unix)]

mod edge_harness;
mod pair_harness;
mod ssh_harness;
mod throughput_harness;
mod update_support;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use edge_harness::{token_file, Edge, Proxy, LIMIT, TUNNEL, TUNNEL_HOST};
use podssh_relay::identity::file::{self, Place};
use podssh_relay::identity::Identity;
use podssh_relay::quick::stand_in;
use podssh_relay::session::OsEntropy;
use serde_json::Value;
use throughput_harness::{lines_of, wait_for, Cell, Session};

/// The label of serve's node and of its pair.
const LABEL: &str = "lab-tunnel";
const PINS: (&str, &str) = ("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1");
/// A connection again after a loss: the node's waits grow to 30 s.
const AGAIN_LIMIT: Duration = Duration::from_secs(90);
/// The command of the held session: each line that it reads, back.
const ECHO: &str = "while read n; do echo n:$n; done";

/// serve LABEL on the stand-ins, and what a client needs.
struct Node {
    edge: Edge,
    lines: Receiver<String>,
    relay: String,
    relay_ca: String,
    client_key: PathBuf,
    token: String,
    /// The net's document that serve and the client hold, when the test makes one.
    net: Option<PathBuf>,
}

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|s| s.to_string()).collect()
}

/// An end's key in a private file of `dir`, from one byte; and its hex.
fn key_file(dir: &Path, name: &str, seed: u8) -> (String, String) {
    let path = dir.join(name);
    let hex: String = [seed; 32].iter().map(|b| format!("{b:02x}")).collect();
    podssh_relay::cache::create_private(&path, format!("{hex}\n").as_bytes()).unwrap();
    (path.display().to_string(), Identity::from_seed(&[seed; 32]).public().hex())
}

/// The net `home`, whose owner names LABEL by `node_hex` with the tunnel's
/// name, taken into a file of `dir` that each end then reads.
fn net_of(s: &Session, dir: &Path, node_hex: &str) -> PathBuf {
    let owner = dir.join("owner");
    let keygen = words(&["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &owner.display().to_string()]);
    let out = s.command(&keygen).stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "podssh keygen: {}", String::from_utf8_lossy(&out.stderr));
    let (owner_doc, doc) = (dir.join("owner.doc"), dir.join("net.doc"));
    for args in [vec!["net", "init", "home"], vec!["net", "add", LABEL, node_hex, "--tunnel-host", TUNNEL_HOST]] {
        let mut args = words(&args);
        args.extend(["--owner-key".to_string(), owner.display().to_string()]);
        let out = s.command(&args).env("PODSSH_NET", &owner_doc).stdin(Stdio::null()).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
    let take = words(&["net", "take", &owner_doc.display().to_string()]);
    let out = s.command(&take).env("PODSSH_NET", &doc).stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "podssh net take: {}", String::from_utf8_lossy(&out.stderr));
    doc
}

/// The stand-in relay, LABEL's pair, the edge, and serve LABEL with the
/// pair's road and the tunnel, both registered and online; with `net`, the
/// node's key is one that a net names for LABEL with the tunnel's name. None
/// where the stand-ins cannot run here.
fn start(s: &Session, net: bool) -> Option<Node> {
    let (mut cmd, mut node) = prepared(s, net)?;
    let mut run = cmd.spawn().unwrap();
    node.lines = lines_of(&mut run);
    s.keep(run);
    // Both connections of the tunnel register with the token's credentials.
    let mut indexes = [node.edge.next(LIMIT).conn_index, node.edge.next(LIMIT).conn_index];
    indexes.sort_unstable();
    assert_eq!(indexes, [0, 1], "the node keeps two connections");
    let (tunnel, pair, _) = roads_until(s, LIMIT, |t, p| t == "online" && p == "online");
    assert_eq!((tunnel.as_str(), pair.as_str()), ("online", "online"));
    Some(node)
}

/// The command of [`start`]'s serve, not started, with no lines yet.
fn prepared(s: &Session, net: bool) -> Option<(Command, Node)> {
    let cell = match Cell::fake_relay_mode(s, "normal", "the stand-in relay") {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return None;
        }
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (relay, relay_ca) = (at("--relay-host"), at("--ca-file"));
    let mut pair = s.stand_in(&words(&["relay", "pair", LABEL, "--relay-host", &relay]), &relay_ca);
    let out = pair.env(PINS.0, PINS.1).output().unwrap();
    assert!(out.status.success(), "podssh relay pair: {}", String::from_utf8_lossy(&out.stderr));
    s.revoke_later(LABEL);

    // The edge, of a CA of its own, which the relay's trust does not take.
    let edge = Edge::start(s, &s.home.join("edge"));

    // The door of a tunnel: --allow with the client's key, in a private directory.
    let door = s.home.join("door");
    podssh_relay::cache::private_dir(&door).unwrap();
    let client_key = door.join("client.key");
    let client = file::load(&Place::File(client_key.clone()), &mut OsEntropy).expect("the client's key");
    let allow = door.join("allow");
    std::fs::write(&allow, format!("{} the test's client\n", client.identity.public().fingerprint())).unwrap();
    let token = token_file(&door);

    let keys = s.home.join("authorized_keys");
    std::fs::copy(s.home.join("host_key.pub"), &keys).unwrap();
    let (keys, allow) = (keys.display().to_string(), allow.display().to_string());
    let serve = ["serve", LABEL, "--authorized-keys", &keys, "--shell", "/bin/sh", "--allow", &allow];
    let mut serve = words(&serve);
    serve.extend(words(&["--tunnel-token-file", &token]));
    let net = net.then(|| {
        let (node_key, node_hex) = key_file(&door, "node.key", 0x33);
        serve.extend(["--key".to_string(), node_key]);
        net_of(s, &door, &node_hex)
    });
    let mut cmd = s.stand_in(&serve, &relay_ca);
    cmd.env(PINS.0, PINS.1).env("PODSSH_TEST_TUNNEL_EDGE", format!("127.0.0.1:{}", edge.port));
    cmd.env("PODSSH_TEST_TUNNEL_EDGE_CA", &edge.ca);
    if let Some(doc) = &net {
        cmd.env("PODSSH_NET", doc);
    }
    cmd.stdin(Stdio::null()).stderr(Stdio::piped());
    let lines = std::sync::mpsc::channel().1;
    Some((cmd, Node { edge, lines, relay, relay_ca, client_key, token, net }))
}

/// The states of the roads `tunnel` and `pair` of LABEL in `podssh status`,
/// once `wanted` holds of them, within `limit`; the tunnel's why with them.
fn roads_until(s: &Session, limit: Duration, wanted: impl Fn(&str, &str) -> bool) -> (String, String, Value) {
    let deadline = Instant::now() + limit;
    loop {
        let out = s.command(&["status".to_string()]).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "status: {}", String::from_utf8_lossy(&out.stderr));
        let line: Value = serde_json::from_slice(&out.stdout).expect("one line of JSON");
        let node = line["roads"].as_array().and_then(|nodes| nodes.iter().find(|n| n["label"] == LABEL).cloned());
        let road = |node: &Value, name: &str| {
            let each = node["roads"].as_array().cloned().unwrap_or_default();
            each.into_iter().find(|r| r["road"] == name)
        };
        if let Some(node) = &node {
            assert_eq!(node["stale"], false, "{node}");
            if let (Some(tunnel), Some(pair)) = (road(node, "tunnel"), road(node, "pair")) {
                let (t, p) = (tunnel["state"].as_str().unwrap_or(""), pair["state"].as_str().unwrap_or(""));
                if wanted(t, p) {
                    return (t.to_string(), p.to_string(), tunnel["why"].clone());
                }
            }
        }
        assert!(Instant::now() < deadline, "the roads did not come to the state wanted within {limit:?}: {line}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[test]
fn serve_name_keeps_a_tunnel_beside_the_pair_s_road_and_each_goes_on_while_the_other_connects_again() {
    let s = Session::start("serve-tunnel-roads");
    let Some(node) = start(&s, false) else { return };
    let (edge, lines) = (&node.edge, &node.lines);
    // The first line names both roads, and so does the one of the first road
    // that stands; the tunnel's keeper says the stand-in meanwhile.
    let first = wait_for(lines, "starting podssh serve").expect("serve's node starts");
    assert!(first.contains("the pair's road through relay-a.test"), "{first}");
    let named = format!("a named tunnel of Cloudflare's, at the names that its account routes to the tunnel {TUNNEL}");
    assert!(first.contains(&named), "{first}");
    assert!(!holds_token(&first, &node.token), "{first}");
    let said = wait_for(lines, "of PODSSH_TEST_TUNNEL_EDGE (for tests only)").expect("the node says the stand-in");
    assert!(said.contains(&format!("127.0.0.1:{}", edge.port)), "{said}");
    let registered = format!("registered at Cloudflare's {}", stand_in::LOCATION);
    let (mut serving, mut tunnel) = (None, false);
    while serving.is_none() || !tunnel {
        let line = wait_for(lines, "").expect("the line serving, and the tunnel's");
        tunnel |= line.contains(&registered);
        serving = serving.or(line.contains("serving podssh serve").then_some(line));
    }
    let serving = serving.expect("seen above");
    assert!(serving.contains(&named) && serving.contains("the pair's road through relay-a.test"), "{serving}");

    // A visitor of the tunnel is a session of serve's layer: it greets first.
    let greeting = edge.visitor_greeting(&s);
    assert!(greeting.len() > 19, "{greeting:?}");
    assert_eq!(greeting[0], podssh_relay::session::record::kind::GREETING, "{greeting:?}");
    assert_eq!(&greeting[5..19], podssh_relay::session::record::MAGIC, "{greeting:?}");

    // The edge drops each connection and refuses new ones: the tunnel
    // connects again, while the pair's road stays online and carries a login.
    edge.drop_all(true);
    let (_, pair, why) = roads_until(&s, LIMIT, |t, _| t == "connecting");
    assert_eq!(pair, "online", "the pair's road goes on while the tunnel connects again");
    assert!(why.as_str().is_some_and(|why| !why.is_empty()), "the tunnel's state says why: {why}");
    let login = login(&s, &node, &["echo DONE"]);
    done_within(login, AGAIN_LIMIT).expect("a login over the pair's road while the tunnel is down");

    // The edge takes connections again: the tunnel registers again.
    edge.drop_all(false);
    edge.next(AGAIN_LIMIT);
    let (tunnel, pair, _) = roads_until(&s, AGAIN_LIMIT, |t, _| t == "online");
    assert_eq!((tunnel.as_str(), pair.as_str()), ("online", "online"));
}

/// The pair was stopped and the tunnel's token taken back before serve NAME
/// starts: no road ever stands, and a supervisor must start it again, so its
/// code is the 69 of no road, not the 0 of a stop.
#[test]
fn serve_name_whose_pair_and_tunnel_are_both_refused_ends_with_69() {
    let s = Session::start("serve-tunnel-refused");
    let Some((mut cmd, node)) = prepared(&s, false) else { return };
    let dirs = [s.home.join("cache").join("podssh")];
    let pair = podssh_relay::pair::load_from(&dirs, LABEL).unwrap().expect("the pair");
    let mut revoke = s.stand_in(&words(&["relay", "revoke", LABEL]), &node.relay_ca);
    let out = revoke.env(PINS.0, PINS.1).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    podssh_relay::pair::store_in_first(&dirs, LABEL, &pair).unwrap();
    node.edge.unknown.store(true, std::sync::atomic::Ordering::SeqCst);
    let out = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("the tunnel's road ended: "), "{err}");
    assert_eq!(out.status.code(), Some(69), "{err}");
    assert!(err.contains("no road came online: pair: ") && err.contains("; tunnel: "), "{err}");
}

#[test]
fn a_session_over_the_net_s_tunnel_resumes_on_the_pair_s_road_with_its_bytes_whole() {
    let s = Session::start("serve-tunnel-resume");
    let Some(node) = start(&s, true) else { return };
    // The client's proxy: the tunnel's name at once, the relay once let.
    let relay_name = node.relay.split(':').next().unwrap_or(&node.relay).to_string();
    let proxy = Proxy::start(&s, &node.edge, &relay_name);
    // The client's trust: the relay's CA and the edge's, in one file.
    let bundle = s.home.join("bundle.pem");
    let cas = [std::fs::read_to_string(&node.relay_ca).unwrap(), std::fs::read_to_string(&node.edge.ca).unwrap()];
    std::fs::write(&bundle, cas.join("\n")).unwrap();
    let node = Node { relay_ca: bundle.display().to_string(), ..node };

    let mut held = login(&s, &node, &["-v", ECHO]);
    // Each road through the proxy, by its name: no pin to the loopback.
    held.env("HTTPS_PROXY", format!("http://127.0.0.1:{}", proxy.port)).env_remove(PINS.0);
    // Credentials that Access would take: none may go to a name that the user did not name for them.
    held.env("PODSSH_CF_ACCESS_CLIENT_ID", "id.of-no-account").env("PODSSH_CF_ACCESS_CLIENT_SECRET", "of-no-account");
    let child = held.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut child = Reaped(child);
    let (lines, out) = (lines_of(&mut child.0), stdout_of(&mut child.0));
    let mut input = child.0.stdin.take().expect("stdin");

    // The relay refused, the tunnel carries the session.
    let first = wait_for(&lines, "answered first").expect("a road reaches the node");
    assert!(first.contains("the net's tunnel road answered first"), "{first}");
    echoed(&mut input, &out, 1..=50);

    // The relay let through, the tunnel dropped: the session resumes on the
    // pair's road, and each line after the drop comes back once, in order.
    proxy.open_relay();
    node.edge.drop_all(true);
    let resumed = wait_for(&lines, "the pair's road answered first").expect("the session resumes on the pair's road");
    assert!(resumed.contains(&format!("node://{LABEL}")), "{resumed}");
    echoed(&mut input, &out, 51..=100);
    // The end of input ends the command, and the session with 0.
    drop(input);
    let code = exit_within(&mut child.0, AGAIN_LIMIT);
    assert_eq!(code, Some(0), "the session ends with its command");
    let extra: Vec<String> = out.recv_timeout(LIMIT).into_iter().collect();
    assert!(extra.is_empty(), "no line twice and none more: {extra:?}");

    // The front saw the tunnel's name, and no credential of Access.
    let heads = node.edge.heads.lock().unwrap().clone();
    assert!(!heads.is_empty(), "the client reached the tunnel's front");
    for head in &heads {
        let host = edge_harness::header(head, "host").unwrap_or_default();
        assert!(host.eq_ignore_ascii_case(TUNNEL_HOST), "{head}");
        assert!(!head.to_ascii_lowercase().contains("cf-access"), "a credential went to the tunnel: {head}");
        assert!(!head.contains("of-no-account"), "a credential went to the tunnel");
    }
}

/// Write each number of `range` as a line, and read each back as `n:N`, in order.
fn echoed(input: &mut impl Write, out: &Receiver<String>, range: std::ops::RangeInclusive<u32>) {
    for n in range.clone() {
        writeln!(input, "{n}").unwrap();
    }
    input.flush().unwrap();
    for n in range {
        let got = out.recv_timeout(AGAIN_LIMIT).unwrap_or_else(|_| panic!("no line n:{n} within {AGAIN_LIMIT:?}"));
        assert_eq!(got, format!("n:{n}"), "each line once, in its order");
    }
}

/// A child that is killed and reaped when the test leaves, at each end.
struct Reaped(Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The exit code of `child` within `limit`; killed and reaped past it (None).
fn exit_within(child: &mut Child, limit: Duration) -> Option<i32> {
    let deadline = Instant::now() + limit;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return status.code();
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The lines of a child's stdout, as they come.
fn stdout_of(child: &mut Child) -> Receiver<String> {
    let stdout = child.stdout.take().expect("stdout");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    rx
}

/// Whether a line holds the token file's text: no line may.
fn holds_token(line: &str, token_path: &str) -> bool {
    let token = std::fs::read_to_string(token_path).unwrap();
    line.contains(token.trim())
}

/// `podssh ssh [EXTRA...] node://user@LABEL COMMAND` with the session's
/// login key and the client's key; the last word of `extra` is the command.
/// The roads that the test does not run are off.
fn login(s: &Session, node: &Node, extra: &[&str]) -> Command {
    let user = std::env::var("USER").unwrap_or_else(|_| "tester".into());
    let key = s.home.join("host_key").display().to_string();
    let client_key = node.client_key.display().to_string();
    let (flags, command) = extra.split_at(extra.len() - 1);
    let mut args = words(&["ssh", "-i", &key, "-o", "IdentitiesOnly=yes", "--client-key", &client_key]);
    args.extend(words(flags));
    args.extend(s.common());
    args.extend([format!("node://{user}@{LABEL}"), command[0].to_string()]);
    let mut cmd = s.stand_in(&args, &node.relay_ca);
    cmd.env(PINS.0, PINS.1).stdin(Stdio::null());
    let off = ["PODSSH_PIPING", "PODSSH_DERP", "PODSSH_OPENTUNNEL", "PODSSH_PINGGY", "PODSSH_SERVEO", "PODSSH_SSH_J"];
    for name in off {
        cmd.env(name, "no");
    }
    cmd.env("PODSSH_LAST_RESORT", "no").env("PODSSH_IROH_PKARR", "off");
    match &node.net {
        Some(doc) => cmd.env("PODSSH_NET", doc),
        None => cmd.env("PODSSH_NET", "no"),
    };
    cmd
}

/// A run of `login` that prints `DONE` and exits 0, within `limit`.
fn done_within(mut login: Command, limit: Duration) -> Result<(), String> {
    let deadline = Instant::now() + limit;
    loop {
        let out = login.output().unwrap();
        if out.status.code() == Some(0) && String::from_utf8_lossy(&out.stdout) == "DONE\n" {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!("{:?}: {}", out.status.code(), String::from_utf8_lossy(&out.stderr)));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}
