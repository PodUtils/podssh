//! `podssh serve NAME` with a named tunnel of Cloudflare's beside its pair's
//! road (T-1075), against a stand-in of the edge and the stand-in relay of
//! the reverse road. The edge is podssh-relay's `quick::stand_in` behind a
//! TLS server of the test's CA for `h2.cftunnel.com`, which
//! `PODSSH_TEST_TUNNEL_EDGE` names, its CA in `PODSSH_TEST_TUNNEL_EDGE_CA`;
//! the relay is `scripts/fake-relay.py`.
//!
//! serve NAME `--tunnel-token-file` registers both connections of the tunnel
//! with the token's account and tunnel; `podssh status` shows the roads
//! `tunnel` and `pair` online; a visitor of the tunnel is a session of
//! serve's resumable layer, whose greeting comes first. Then the edge drops
//! each connection and refuses new ones: the tunnel connects again
//! (`connecting`, with the line why), while the pair's road stays online
//! and a login over it runs its command. The edge takes connections again,
//! and the tunnel registers again and is online. Unix's; a host with neither
//! Python nor openssl says that the test did not run.
//!
//! Not here: a session made over the tunnel that resumes on the pair's road.
//! No client holds a tunnel of Cloudflare's and the pair's road of one node
//! for one session (`node://`'s race takes a tunnel from a record of pkarr
//! alone), so that waits (T-1075, its Next).

#![cfg(unix)]

mod pair_harness;
mod ssh_harness;
mod throughput_harness;
mod update_support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use podssh_relay::identity::file::{self, Place};
use podssh_relay::quick::stand_in::{self, Connection, Registered};
use podssh_relay::session::OsEntropy;
use serde_json::Value;
use throughput_harness::{lines_of, wait_for, Cell, Session};

/// The label of serve's node and of its pair.
const LABEL: &str = "lab-tunnel";
const PINS: (&str, &str) = ("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1");
/// The token's account and tunnel, which the edge must see registered.
const ACCOUNT: &str = "0123456789abcdef0123456789abcdef";
const TUNNEL: &str = "8e9d2f0c-4b1a-4f6e-9c3d-5a7b2e1f0d4c";
const TUNNEL_ID: [u8; 16] =
    [0x8e, 0x9d, 0x2f, 0x0c, 0x4b, 0x1a, 0x4f, 0x6e, 0x9c, 0x3d, 0x5a, 0x7b, 0x2e, 0x1f, 0x0d, 0x4c];
/// Each step of the edge's side, and each wait of a registration.
const LIMIT: Duration = Duration::from_secs(20);
/// A connection again after a loss: the node's waits grow to 30 s.
const AGAIN_LIMIT: Duration = Duration::from_secs(90);

/// The stand-in edge: a TLS server of the test's CA for the edge's name,
/// each connection registered by `stand_in` and held until dropped; while
/// `refusing`, each new one is closed at once, as a lost edge is.
struct Edge {
    port: u16,
    ca: PathBuf,
    held: Arc<Mutex<Vec<Connection>>>,
    refusing: Arc<AtomicBool>,
    registered: Receiver<Result<Registered, String>>,
}

impl Edge {
    fn start(s: &Session, dir: &Path) -> Edge {
        std::fs::create_dir_all(dir).unwrap();
        let (acceptor, ca) = update_support::acceptor(dir, &["h2.cftunnel.com"]);
        let listener = s.runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (held, refusing) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let (tx, registered) = mpsc::channel();
        let (keep, refuse) = (held.clone(), refusing.clone());
        s.runtime.spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                if refuse.load(Ordering::SeqCst) {
                    drop(tcp);
                    continue;
                }
                let (acceptor, keep, tx) = (acceptor.clone(), keep.clone(), tx.clone());
                tokio::spawn(async move {
                    let Ok(tls) = acceptor.accept(tcp).await else { return };
                    match stand_in::register(tls, LIMIT).await {
                        Ok(connection) => {
                            let _ = tx.send(Ok(connection.registered.clone()));
                            keep.lock().unwrap().push(connection);
                        }
                        Err(why) => {
                            let _ = tx.send(Err(why));
                        }
                    }
                });
            }
        });
        Edge { port, ca, held, refusing, registered }
    }

    /// The next registration, within `limit`; each must name the token's
    /// account and tunnel.
    fn next(&self, limit: Duration) -> Registered {
        let got = self.registered.recv_timeout(limit).unwrap_or_else(|_| panic!("no registration within {limit:?}"));
        let registered = got.unwrap_or_else(|why| panic!("the node's registration: {why}"));
        assert_eq!(registered.account_tag, ACCOUNT, "the token's account");
        assert_eq!(registered.tunnel_id, TUNNEL_ID, "the token's tunnel");
        registered
    }

    /// The payload of the first frame of a visitor on a registered connection.
    fn visitor_greeting(&self, s: &Session) -> Vec<u8> {
        let connection = self.held.lock().unwrap().pop().expect("a registered connection");
        let first = s.runtime.block_on(connection.first_frame(LIMIT));
        self.held.lock().unwrap().push(connection);
        first.unwrap_or_else(|why| panic!("a visitor of the tunnel: {why}"))
    }

    /// Each connection dropped, and each new one refused while `refuse`.
    fn drop_all(&self, refuse: bool) {
        self.refusing.store(refuse, Ordering::SeqCst);
        self.held.lock().unwrap().clear();
    }
}

/// A token of a named tunnel, as Cloudflare's dashboard gives one, in a
/// private file: the test's account, tunnel and a secret of no account.
fn token_file(dir: &Path) -> String {
    let secret = base64::engine::general_purpose::STANDARD.encode([5u8; 32]);
    let json = format!(r#"{{"a":"{ACCOUNT}","t":"{TUNNEL}","s":"{secret}"}}"#);
    let path = dir.join("tunnel.token");
    std::fs::write(&path, base64::engine::general_purpose::STANDARD.encode(json)).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    path.display().to_string()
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

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|s| s.to_string()).collect()
}

#[test]
fn serve_name_keeps_a_tunnel_beside_the_pair_s_road_and_each_goes_on_while_the_other_connects_again() {
    let s = Session::start("serve-tunnel-roads");
    let cell = match Cell::fake_relay_mode(&s, "normal", "the stand-in relay") {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return;
        }
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (relay, relay_ca) = (at("--relay-host"), at("--ca-file"));
    let mut pair = s.stand_in(&words(&["relay", "pair", LABEL, "--relay-host", &relay]), &relay_ca);
    let out = pair.env(PINS.0, PINS.1).output().unwrap();
    assert!(out.status.success(), "podssh relay pair: {}", String::from_utf8_lossy(&out.stderr));
    s.revoke_later(LABEL);

    // The edge, of a CA of its own, which the relay's trust does not take.
    let edge = Edge::start(&s, &s.home.join("edge"));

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
    let mut cmd = s.stand_in(&serve, &relay_ca);
    cmd.env(PINS.0, PINS.1).env("PODSSH_TEST_TUNNEL_EDGE", format!("127.0.0.1:{}", edge.port));
    cmd.env("PODSSH_TEST_TUNNEL_EDGE_CA", &edge.ca);
    let mut node = cmd.stdin(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let lines = lines_of(&mut node);
    s.keep(node);
    // The first line names both roads; the tunnel's keeper then says the stand-in.
    let first = wait_for(&lines, "serving").expect("serve's node starts");
    assert!(first.contains("the pair's road through relay-a.test"), "{first}");
    let named = format!("a named tunnel of Cloudflare's, at the names that its account routes to the tunnel {TUNNEL}");
    assert!(first.contains(&named), "{first}");
    assert!(!holds_token(&first, &token), "{first}");
    let said = wait_for(&lines, "of PODSSH_TEST_TUNNEL_EDGE (for tests only)").expect("the node says the stand-in");
    assert!(said.contains(&format!("127.0.0.1:{}", edge.port)), "{said}");

    // Both connections of the tunnel register with the token's credentials.
    let mut indexes = [edge.next(LIMIT).conn_index, edge.next(LIMIT).conn_index];
    indexes.sort_unstable();
    assert_eq!(indexes, [0, 1], "the node keeps two connections");
    wait_for(&lines, &format!("registered at Cloudflare's {}", stand_in::LOCATION)).expect("the tunnel's line");
    let (tunnel, pair, _) = roads_until(&s, LIMIT, |t, p| t == "online" && p == "online");
    assert_eq!((tunnel.as_str(), pair.as_str()), ("online", "online"));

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
    let login = login(&s, &relay_ca, &client_key);
    done_within(login, AGAIN_LIMIT).expect("a login over the pair's road while the tunnel is down");

    // The edge takes connections again: the tunnel registers again.
    edge.drop_all(false);
    edge.next(AGAIN_LIMIT);
    let (tunnel, pair, _) = roads_until(&s, AGAIN_LIMIT, |t, _| t == "online");
    assert_eq!((tunnel.as_str(), pair.as_str()), ("online", "online"));
}

/// Whether a line holds the token file's text: no line may.
fn holds_token(line: &str, token_path: &str) -> bool {
    let token = std::fs::read_to_string(token_path).unwrap();
    line.contains(token.trim())
}

/// `podssh ssh node://user@LABEL echo DONE` with the session's login key and
/// the client's key, over the pair's road.
fn login(s: &Session, relay_ca: &str, client_key: &Path) -> Command {
    let user = std::env::var("USER").unwrap_or_else(|_| "tester".into());
    let key = s.home.join("host_key").display().to_string();
    let client_key = client_key.display().to_string();
    let mut args = words(&["ssh", "-i", &key, "-o", "IdentitiesOnly=yes", "--client-key", &client_key]);
    args.extend(s.common());
    args.extend([format!("node://{user}@{LABEL}"), "echo DONE".into()]);
    let mut cmd = s.stand_in(&args, relay_ca);
    cmd.env(PINS.0, PINS.1).stdin(Stdio::null());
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
