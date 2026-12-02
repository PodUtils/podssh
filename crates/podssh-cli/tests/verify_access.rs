//! `podssh verify-access` (T-1077) as a process. Its flags as `--help`, the
//! parser and the manual give them are the rows of its one table. The words
//! of `--road`, the bound and a missing TARGET are refused before anything
//! connects (64); a node with no pair stored gives its true line and 78,
//! also as JSON. With `--direct` to the test's SSH server: the road
//! `direct` passes to the exit of `true`, in lines and in JSON whose keys
//! are stable; a login refused is 77 at the step `login`; a road that the
//! target does not have is 64. Through the stand-in relay of the reverse
//! road (Python and openssl), the node of `podssh serve NAME`: the pair's
//! road passes with the node's key, and another key is refused at the login
//! (77). That check says that it did not run when this host has no Python
//! or no openssl for the stand-in.

mod ssh_harness;
mod throughput_harness;

use std::collections::BTreeMap;
use std::net::TcpListener;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_cli::Parsed;
use serde_json::Value;
use throughput_harness::Session;

/// The limit on each run of `podssh verify-access` here.
const LIMIT: Duration = Duration::from_secs(180);

/// `podssh verify-access ARGS` with HOME and the cache in the session's
/// scratch directory, and no proxy: each end here is on the loopback.
fn verify(s: &Session, args: &[String]) -> Command {
    let mut all = vec!["verify-access".to_string()];
    all.extend(args.iter().cloned());
    let mut cmd = s.command(&all);
    for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "PODSSH_RELAY", "PODSSH_RELAY_TOKEN"] {
        cmd.env_remove(name);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd
}

/// Run to the end, within [`LIMIT`]: the output, its code read directly.
fn ran(mut cmd: Command) -> Output {
    let mut child = cmd.spawn().unwrap();
    let deadline = Instant::now() + LIMIT;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("{cmd:?} did not end within {LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| w.to_string()).collect()
}

/// A listener on the loopback that counts its connections: a relay host
/// that must never be reached.
fn counting_listener() -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let count = Arc::new(AtomicUsize::new(0));
    let counted = count.clone();
    std::thread::spawn(move || {
        for _ in listener.incoming() {
            counted.fetch_add(1, Ordering::SeqCst);
        }
    });
    (port, count)
}

/// The flags of a run to the test's server with `--direct`, with `extra`
/// before the destination `user@127.0.0.1`.
fn direct(s: &Session, extra: &[&str], user: &str) -> Vec<String> {
    let mut args = s.common();
    args.extend(["--direct", "-p", &s.port.to_string(), "-o", "IdentitiesOnly=yes"].map(String::from));
    args.extend(["-o", "IdentityAgent=none"].map(String::from));
    args.extend(extra.iter().map(|a| a.to_string()));
    args.push(format!("{user}@127.0.0.1"));
    args
}

/// The run's one JSON document.
fn document(out: &Output) -> Value {
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    let read = serde_json::from_str(&stdout);
    read.unwrap_or_else(|e| panic!("one JSON document: {e}\nstdout: {stdout}\nstderr: {stderr}"))
}

/// Each row of the table is a flag of `--help` with its value name and of
/// the manual's command, and the manual has no other; the usage is the one
/// of `--help`; and the parser reads each value where the command finds it.
#[test]
fn the_help_the_parser_and_the_manual_give_the_rows_of_the_table() {
    let verb = podssh_cli::flags::verb_for("verify-access").expect("the verb");
    let help = Command::new(env!("CARGO_BIN_EXE_podssh")).args(["verify-access", "--help"]).output().unwrap();
    assert_eq!(help.status.code(), Some(0), "{}", text(&help.stderr));
    let help = text(&help.stdout);
    let usage = format!("Usage: podssh verify-access {}", podssh_cli::help::usage_tail(verb));
    assert!(help.contains(&usage), "{help}");
    for row in verb.flags {
        assert!(help.contains(&format!("--{}", row.long)), "--{} is not in --help:\n{help}", row.long);
        if let Some(value) = row.arg {
            assert!(help.contains(&format!("--{} {value}", row.long)), "--{} {value}:\n{help}", row.long);
        }
    }
    let man = Command::new(env!("CARGO_BIN_EXE_podssh")).args(["man", "--json", "verify-access"]).output().unwrap();
    assert_eq!(man.status.code(), Some(0), "{}", text(&man.stderr));
    let doc: Value = serde_json::from_slice(&man.stdout).expect("one JSON object");
    let command = &doc["command"];
    assert_eq!(command["path"][0], "verify-access");
    assert_eq!(command["usage"], podssh_cli::help::usage_tail(verb));
    let in_man: BTreeMap<String, Option<String>> = command["flags"]
        .as_array()
        .expect("the flags")
        .iter()
        .filter_map(|f| Some((f["long"].as_str()?.to_string(), f["value"].as_str().map(String::from))))
        .filter(|(long, _)| long != "help")
        .collect();
    let in_table: BTreeMap<String, Option<String>> =
        verb.flags.iter().map(|row| (row.long.to_string(), row.arg.map(String::from))).collect();
    assert_eq!(in_man, in_table);
    let mut argv = vec!["verify-access", "--road", "pair", "--road", "iroh,derp", "--json", "--timeout", "30s"];
    argv.extend(["-p", "2222", "node://lab"]);
    match podssh_cli::parse(argv) {
        Parsed::VerifyAccess(args) => {
            assert_eq!(args.roads, ["pair", "iroh,derp"]);
            assert!(args.json);
            assert_eq!(args.timeout.as_deref(), Some("30s"));
            assert_eq!(args.ssh.port.as_deref(), Some("2222"));
            assert_eq!(args.ssh.destination.as_deref(), Some("node://lab"));
        }
        other => panic!("{other:?}"),
    }
}

/// Each refusal of the command line is 64 with its words, and nothing
/// connects: the relay host named is a listener that counts.
#[test]
fn bad_words_are_refused_before_anything_connects() {
    let s = Session::start("verify-refuse");
    let (port, reached) = counting_listener();
    let relay = format!("127.0.0.1:{port}");
    let cases: [(&[&str], &str); 6] = [
        (&[], "give the target"),
        (&["--road", "nosuch", "host.example"], "--road nosuch: no road has that word"),
        (&["--road", "pair,", "host.example"], "an empty word"),
        (&["--timeout", "0", "host.example"], "--timeout"),
        (&["--timeout", "11m", "host.example"], "at most 600 s"),
        (&["--no-such-flag", "host.example"], "--no-such-flag"),
    ];
    for (extra, said) in cases {
        let mut args = words(&["--relay-host", &relay]);
        args.extend(words(extra));
        let out = ran(verify(&s, &args));
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(64), "{extra:?}: {err}");
        assert!(err.contains(said), "{extra:?}: {err}");
    }
    assert_eq!(reached.load(Ordering::SeqCst), 0, "a refused run connected");
    // A road that the host does not have, once its roads are listed: a
    // host's list connects to nothing.
    let out = ran(verify(&s, &direct(&s, &["--road", "relay"], "tester")));
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(64), "{err}");
    assert!(err.contains("--road relay: not a road of this target; its roads: direct"), "{err}");
    assert_eq!(s.connections.load(Ordering::SeqCst), 0, "the server was reached: {err}");
}

/// A node with no pair stored and no other road has none: its true line
/// and 78, on stderr, and in the JSON with no road.
#[test]
fn a_target_with_no_road_gives_its_line_and_its_code() {
    let s = Session::start("verify-no-road");
    let said = "no pair is stored under \"nopair\"";
    let out = ran(verify(&s, &words(&["node://nopair"])));
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(78), "{err}");
    assert!(err.contains(said), "{err}");
    assert!(err.contains("podssh verify-access: "), "{err}");
    let out = ran(verify(&s, &words(&["--json", "node://nopair"])));
    assert_eq!(out.status.code(), Some(78), "{}", text(&out.stderr));
    let doc = document(&out);
    assert_eq!((doc["schema"].as_u64(), doc["exit"].as_i64()), (Some(1), Some(78)));
    assert_eq!((doc["target"].as_str(), doc["roads"].as_array().map(Vec::len)), (Some("node://nopair"), Some(0)));
    assert!(doc["error"].as_str().is_some_and(|e| e.contains(said)), "{doc}");
}

/// --direct to the test's server: the road `direct` passes each step to
/// the exit of `true`, with no channel and no node's key; in lines, and in
/// JSON with each key of a road.
#[test]
fn the_direct_road_passes_to_the_exit_of_true() {
    let s = Session::start("verify-direct");
    let out = ran(verify(&s, &direct(&s, &["--json"], "tester")));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let doc = document(&out);
    assert_eq!((doc["exit"].as_i64(), &doc["error"]), (Some(0), &Value::Null));
    assert_eq!(doc["target"], "tester@127.0.0.1");
    let roads = doc["roads"].as_array().expect("the roads");
    assert_eq!(roads.len(), 1, "{doc}");
    let road = &roads[0];
    let mut keys: Vec<&str> = road.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    let want = ["checked", "code", "error", "method", "ms", "name", "ok", "peer", "required", "road", "step"];
    assert_eq!(keys, want, "{road}");
    let passed = (road["road"].as_str(), road["ok"].as_bool(), road["step"].as_str());
    assert_eq!(passed, (Some("direct"), Some(true), Some("exec")), "{road}");
    assert_eq!((road["required"].as_bool(), road["code"].as_i64(), &road["peer"]), (Some(true), Some(0), &Value::Null));
    let ms = |step: &str| road["ms"][step].as_f64();
    assert!(ms("reach").is_some() && ms("login").is_some() && ms("exec").is_some(), "{road}");
    assert_eq!(road["ms"]["channel"], Value::Null, "no channel on a direct road: {road}");
    assert!(ms("reach") <= ms("login") && ms("login") <= ms("exec"), "each step from the road's start: {road}");
    let out = ran(verify(&s, &direct(&s, &[], "tester")));
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(lines[0].starts_with("tester@127.0.0.1: direct (the direct road): ok: reach "), "{stdout}");
    assert_eq!(lines.last().copied(), Some("tester@127.0.0.1: each required road passed (1)"), "{stdout}");
}

/// A login that the server refuses is 77 at the step `login`, after the
/// road was reached, in one line of the cause.
#[test]
fn a_refused_login_is_77_at_the_login() {
    let s = Session::start("verify-refused");
    // A user named key-... needs a key, and the run has none.
    let out = ran(verify(&s, &direct(&s, &["--json"], "key-nobody")));
    assert_eq!(out.status.code(), Some(77), "{}", text(&out.stderr));
    let doc = document(&out);
    let road = &doc["roads"][0];
    let refused = (road["ok"].as_bool(), road["step"].as_str(), road["code"].as_i64());
    assert_eq!(refused, (Some(false), Some("login"), Some(77)), "{road}");
    assert!(road["ms"]["reach"].as_f64().is_some() && road["ms"]["login"].is_null(), "{road}");
    assert!(road["error"].as_str().is_some_and(|e| !e.is_empty() && !e.contains('\n')), "{road}");
    assert_eq!(doc["exit"].as_i64(), Some(77));
}

/// Through the stand-in relay, the node of `podssh serve NAME`: the pair's
/// road passes each step, with the node's key that the channel checked;
/// another key passes the channel and is refused at the login (77).
#[cfg(unix)]
#[test]
fn the_node_of_serve_passes_on_the_pair_s_road_and_another_key_is_refused() {
    use throughput_harness::{lines_of, wait_for, Cell};
    let s = Session::start("verify-node");
    let cell = match Cell::fake_relay_mode(&s, "normal", "the stand-in relay") {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return;
        }
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (relay, ca) = (at("--relay-host"), at("--ca-file"));
    let pins = ("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1");
    let out = s.stand_in(&words(&["relay", "pair", "lab", "--relay-host", &relay]), &ca).env(pins.0, pins.1).output();
    let out = out.unwrap();
    assert!(out.status.success(), "podssh relay pair: {}", text(&out.stderr));
    s.revoke_later("lab");
    let key = s.home.join("host_key");
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    let serve = words(&["serve", "lab", "--authorized-key", public.trim(), "--shell", "/bin/sh"]);
    let mut node =
        s.stand_in(&serve, &ca).env(pins.0, pins.1).stdin(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let lines = lines_of(&mut node);
    s.keep(node);
    wait_for(&lines, "online").expect("the node is online");
    let user = std::env::var("USER").unwrap_or_else(|_| "tester".into());
    let check = |identity: &std::path::Path| {
        let mut args = words(&["verify-access", "--json", "--timeout", "60s", "-o", "IdentitiesOnly=yes", "-i"]);
        args.push(identity.display().to_string());
        args.extend(s.common());
        args.push(format!("node://{user}@lab"));
        let mut cmd = s.stand_in(&args, &ca);
        cmd.env(pins.0, pins.1).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        ran(cmd)
    };
    let out = check(&key);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let doc = document(&out);
    let roads = doc["roads"].as_array().expect("the roads");
    let pair = roads.iter().find(|road| road["road"] == "pair").unwrap_or_else(|| panic!("no pair's road: {doc}"));
    assert_eq!((pair["ok"].as_bool(), pair["step"].as_str()), (Some(true), Some("exec")), "{pair}");
    assert!(pair["peer"].as_str().is_some_and(|key| key.starts_with("SHA256:")), "the node's key: {pair}");
    assert!(pair["ms"]["channel"].as_f64().is_some() && pair["ms"]["exec"].as_f64().is_some(), "{pair}");
    assert_eq!(pair["method"], "publickey", "{pair}");
    for road in roads.iter().filter(|road| road["required"] == true) {
        assert_eq!(road["ok"], true, "{road}");
    }
    // Another key: the channel takes the node's key, and serve refuses the login.
    let other = s.home.join("other_key");
    let keygen = words(&["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &other.display().to_string()]);
    assert!(s.command(&keygen).stdin(Stdio::null()).output().unwrap().status.success());
    let out = check(&other);
    assert_eq!(out.status.code(), Some(77), "{}", text(&out.stderr));
    let doc = document(&out);
    let pair = doc["roads"].as_array().and_then(|roads| roads.iter().find(|road| road["road"] == "pair").cloned());
    let pair = pair.unwrap_or_else(|| panic!("no pair's road: {doc}"));
    assert_eq!((pair["step"].as_str(), pair["code"].as_i64()), (Some("login"), Some(77)), "{pair}");
    assert!(pair["peer"].as_str().is_some_and(|key| key.starts_with("SHA256:")), "{pair}");
    assert_eq!(s.connections.load(Ordering::SeqCst), 0, "serve's node dials no TARGET");
}
