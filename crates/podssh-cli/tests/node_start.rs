//! A node starts with the roads that answer and goes on trying the rest
//! (T-1377), on this machine's loopback: the stand-in relay of the reverse
//! road, a stand-in DERP server behind a gate that says nothing until the
//! test opens it, an iroh relay behind another gate, and an SSH server for
//! TARGET. A session begins over the pair, the DERP road comes up later, the
//! pair's relay goes, and the same session goes on. A pair that its relay
//! refuses, or that another node holds, does not end a node that the DERP
//! road carries. With no road, the node ends with 69. The door is the same
//! on a road that came late. A host with neither Python nor openssl says that
//! the test did not run.

mod derp_support;
// A road that came late has the door as it is then (T-1319).
mod late_door;
mod open_cat;
mod ssh_harness;
// The lines starting, serving and ready, and the status beside them.
mod start_lines;
// A reload while the pair's road waits for its next round (T-1076).
#[cfg(unix)]
mod start_reload;
mod throughput_harness;
mod update_support;
#[cfg(unix)]
mod upgrade_support;

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use podssh_relay::derp::{Secret, Server, Ticket};
use podssh_relay::identity::file::{self, Place};
use podssh_relay::session::OsEntropy;
use ssh_harness::GREETING;
use throughput_harness::{lines_of, Cell, Session};
use tokio::net::{TcpListener, TcpStream};

/// How long any one step may take: a first attempt is 30 s at most.
const LIMIT: Duration = Duration::from_secs(60);
const PINS: &str = "relay-a.test=127.0.0.1";

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

/// The node's lines up to the first that holds `word`, that one last.
fn wait(lines: &Receiver<String>, word: &str) -> Vec<String> {
    let (until, mut seen) = (Instant::now() + LIMIT, Vec::new());
    loop {
        match lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(line) => seen.push(line),
            Err(_) => panic!("no line with {word:?} within {} s: {seen:#?}", LIMIT.as_secs()),
        }
        if seen.last().is_some_and(|line| line.contains(word)) {
            return seen;
        }
    }
}

/// The exit code of `child` within the limit.
fn code(child: &mut Child) -> Option<i32> {
    let until = Instant::now() + LIMIT;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code();
        }
        if Instant::now() > until {
            let _ = child.kill();
            panic!("no exit within {} s", LIMIT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One test's place: the relay and its pair `lab`, the DERP server and the
/// gate before it, and the keys of the node and of its client.
struct Lab {
    relay: String,
    ca: String,
    front: derp_support::Front,
    gate: Option<TcpListener>,
    server: String,
    key: PathBuf,
    client: PathBuf,
    allow: PathBuf,
    ticket: String,
    s: Session,
}

impl Lab {
    /// None where the stand-in relay cannot run here. `pair`: the relay
    /// knows the pair that is stored; else it refuses it (403).
    fn new(tag: &str, pair: bool) -> Option<Lab> {
        let s = Session::start(tag);
        let cell = match Cell::fake_relay_mode(&s, "normal", "the stand-in relay") {
            Ok(cell) => cell,
            Err((_, why)) => {
                eprintln!("did not run: {why}");
                return None;
            }
        };
        let at = |flag| cell.args[cell.args.iter().position(|a| a == flag).unwrap() + 1].clone();
        let (relay, relay_ca) = (at("--relay-host"), at("--ca-file"));
        if pair {
            let args = words(&["relay", "pair", "lab", "--relay-host", &relay]);
            assert!(s.stand_in(&args, &relay_ca).env("PODSSH_RELAY_ADDR", PINS).output().unwrap().status.success());
        } else {
            store_an_unknown_pair(&s, &relay);
        }
        let dir = s.home.join("private");
        podssh_relay::cache::private_dir(&dir).unwrap();
        let (acceptor, root) = update_support::acceptor(&dir, &["127.0.0.1"]);
        let front = s.runtime.block_on(derp_support::Front::start(acceptor));
        let ca = dir.join("bundle.pem");
        let roots = [PathBuf::from(relay_ca), root].map(|p| std::fs::read_to_string(p).unwrap());
        std::fs::write(&ca, roots.join("\n")).unwrap();
        // The gate's backlog takes a connection, and nothing answers it.
        let gate = s.runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let server = gate.local_addr().unwrap().to_string();
        let (key, client) = (dir.join("node.key"), dir.join("client.key"));
        let load = |file: &PathBuf| file::load(&Place::File(file.clone()), &mut OsEntropy).unwrap().identity;
        let node = load(&key);
        // A group-writable allowlist is refused, even in a private directory.
        let body = format!("{}\n", load(&client).public().fingerprint());
        let allow = podssh_relay::cache::store_file_in_first(&[dir], "allow", body.as_bytes()).unwrap();
        let derp = Secret::of_node(&node).public();
        let ticket = Ticket { node: node.public(), derp, server: Server::parse(&server).unwrap() }.to_string();
        let ca = ca.to_string_lossy().into_owned();
        Some(Lab { relay, ca, front, gate: Some(gate), server, key, client, allow, ticket, s })
    }

    /// From here on the DERP server answers behind its gate.
    fn open_the_gate(&mut self) {
        let (gate, to) = (self.gate.take().expect("a gate"), self.front.server());
        self.forward(gate, to);
    }

    fn forward(&self, gate: TcpListener, to: String) {
        self.s.runtime.spawn(async move {
            while let Ok((mut stream, _)) = gate.accept().await {
                let to = to.clone();
                tokio::spawn(async move {
                    let Ok(mut out) = TcpStream::connect(to).await else { return };
                    let _ = tokio::io::copy_bidirectional(&mut stream, &mut out).await;
                });
            }
        });
    }

    fn command(&self, args: &[String]) -> Command {
        let mut cmd = self.s.stand_in(args, &self.ca);
        cmd.env("PODSSH_RELAY_ADDR", PINS)
            .env("PODSSH_IROH_PKARR", "off")
            .env("PODSSH_LAST_RESORT", "no")
            .env("PODSSH_PIPING", "no")
            .stdin(Stdio::null())
            .stderr(Stdio::piped());
        cmd
    }

    /// `podssh node lab TARGET --derp` with `extra`.
    fn node(&self, extra: &[&str]) -> Command {
        let target = format!("127.0.0.1:{}", self.s.port);
        let mut cmd = self.command(&words(&["node", "lab", &target, "--derp", "--derp-server", &self.server]));
        cmd.arg("--key").arg(&self.key).arg("--allow").arg(&self.allow).args(extra);
        cmd
    }

    fn ssh(&self, key: &PathBuf, rest: &[&str]) -> Command {
        let mut args = words(&["ssh", "-v", "--derp-server", &self.server]);
        args.extend(self.s.common());
        let mut cmd = self.command(&args);
        cmd.arg("--client-key").arg(key).args(rest);
        cmd
    }

    /// A login over the DERP road alone, with the client's key.
    fn logs_in_over_derp(&self) {
        let out = self.ssh(&self.client, &[&format!("tester@{}", self.ticket), "greet"]).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stdout).as_ref()), (Some(0), GREETING), "{err}");
    }

    /// The road `name` of the node in `podssh status`, once `is` takes it.
    fn status(&self, name: &str, is: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        let until = Instant::now() + LIMIT;
        loop {
            let out = self.s.command(&words(&["status"])).output().unwrap();
            let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            let roads = json["roads"][0]["roads"].as_array().cloned().unwrap_or_default();
            if let Some(road) = roads.iter().find(|r| r["road"] == name && is(r)) {
                assert!(road["since_ms"].is_i64(), "{road}");
                return road.clone();
            }
            assert!(Instant::now() < until, "{name} is not so within {} s: {roads:?}", LIMIT.as_secs());
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

/// A pair of `relay` that the relay does not know, stored under `lab`.
fn store_an_unknown_pair(s: &Session, relay: &str) -> String {
    let (host, port) = relay.rsplit_once(':').expect("HOST:PORT");
    let relay = podssh_relay::relay::Relay { host: host.into(), port: port.parse().unwrap() };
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
    podssh_relay::pair::store_in_first(&[s.home.join("cache").join("podssh")], "lab", &pair).expect("it is stored");
    pair.name
}

fn failed_once(road: &serde_json::Value) -> bool {
    road["state"] == "connecting" && road["last_failure"].is_string()
}

#[test]
fn a_session_of_the_pair_goes_on_over_a_derp_road_that_came_up_later() {
    late_derp("late-derp", false);
}

/// The same beside an iroh relay that takes connections and says nothing:
/// its first attempt runs out while the other two roads serve.
#[cfg(feature = "iroh-test")]
#[test]
fn a_silent_iroh_relay_leaves_the_pair_and_derp_serving() {
    late_derp("silent-iroh", true);
}

fn late_derp(tag: &str, iroh: bool) {
    let Some(mut lab) = Lab::new(tag, true) else { return };
    #[cfg(feature = "iroh-test")]
    let mut extra: Vec<&str> = Vec::new();
    #[cfg(not(feature = "iroh-test"))]
    let extra = Vec::new();
    #[cfg(feature = "iroh-test")]
    let delayed = iroh.then(|| {
        let relay = lab.s.runtime.block_on(pod_iroh::test_relay::spawn(&lab.s.home)).unwrap();
        let mut bundle = std::fs::OpenOptions::new().append(true).open(&lab.ca).unwrap();
        writeln!(bundle, "\n{}", std::fs::read_to_string(&relay.cert).unwrap()).unwrap();
        let gate = lab.s.runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        (gate, relay)
    });
    #[cfg(feature = "iroh-test")]
    let url;
    #[cfg(feature = "iroh-test")]
    if let Some((gate, _)) = &delayed {
        url = format!("https://localhost:{},https://fallback.invalid", gate.local_addr().unwrap().port());
        extra.extend(["-v", "--iroh", "--iroh-relay", &url]);
    }

    #[cfg(feature = "iroh-test")]
    let began = Instant::now();
    let mut command = lab.node(&extra);
    if iroh {
        // The unused relay would require a proxy that an iroh endpoint cannot take.
        command.env("NO_PROXY", "localhost,127.0.0.1,relay-a.test").env("HTTPS_PROXY", "http+unix:/unused.sock");
    }
    let mut node = command.env("PODSSH_IROH_UDP", "off").spawn().unwrap();
    let lines = lines_of(&mut node);
    lab.s.keep(node);
    let seen = wait(&lines, "ready: ");
    let ready = seen.last().unwrap();
    assert!(ready.contains("pair online") && ready.contains("derp connecting ("), "{ready}");
    assert_eq!(ready.contains("iroh connecting ("), iroh, "{ready}");

    let mut ssh = lab
        .ssh(&lab.client, &["--derp-ticket", &lab.ticket, "node://tester@lab", "cat"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut input, output, report) = (ssh.stdin.take().unwrap(), ssh.stdout.take().unwrap(), lines_of(&mut ssh));
    lab.s.keep(ssh);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut echo = |word: &str| {
        writeln!(input, "{word}").unwrap();
        assert_eq!(rx.recv_timeout(LIMIT).unwrap(), word);
    };
    wait(&report, "the pair's road answered first");
    echo("first");

    // The first attempt of the DERP road runs out, and a later one stands.
    lab.status("derp", failed_once);
    lab.open_the_gate();
    wait(&lines, "online at the DERP server");
    lab.status("derp", |road| road["state"] == "online" && road["last_failure"].is_string());
    #[cfg(feature = "iroh-test")]
    if let Some((gate, relay)) = delayed {
        lab.status("iroh", failed_once);
        echo("both still serve");
        std::thread::sleep(Duration::from_secs(60).saturating_sub(began.elapsed()));
        lab.forward(gate, format!("127.0.0.1:{}", relay.url.port().unwrap()));
        wait(&lines, "online at the iroh relay");
        lab.status("iroh", |r| r["state"] == "online" && r["last_failure"].is_string());
        echo("all three serve");
    }

    // The door is the same on the road that came late.
    let stranger = lab.client.with_file_name("stranger.key");
    let out = lab.ssh(&stranger, &[&format!("tester@{}", lab.ticket), "greet"]).output().unwrap();
    assert_eq!(out.status.code(), Some(255));
    assert!(String::from_utf8_lossy(&out.stderr).contains("refused this client's key"));
    lab.logs_in_over_derp();

    // The pair's relay goes, and the session does not.
    lab.s.cut_child(0);
    wait(&report, "the DERP road answered first");
    echo("second");
    let lost = wait(&lines, "pair lost: ");
    assert!(!lost.iter().any(|line| line.contains("derp lost")), "{lost:#?}");
}

/// The pair's relay answers 403: that road ended for good, with one line,
/// and the node is reached over DERP.
#[test]
fn a_pair_that_its_relay_refuses_does_not_end_a_node_with_derp() {
    let Some(mut lab) = Lab::new("refused-pair", false) else { return };
    lab.open_the_gate();
    let mut node = lab.node(&[]).spawn().unwrap();
    let lines = lines_of(&mut node);
    lab.s.keep(node);
    let seen = wait(&lines, "online at the DERP server");
    let ended = lab.status("pair", |road| road["state"] == "ended");
    assert!(ended["last_failure"].as_str().unwrap().contains("the relay refused the pair (403)"), "{ended}");
    lab.logs_in_over_derp();
    let all: Vec<String> = seen.into_iter().chain(lines.try_iter()).collect();
    let said = all.iter().filter(|l| l.contains("the pair's road ended: ") && l.contains("the other roads go on"));
    assert_eq!(said.count(), 1, "{all:#?}");
}

/// Another node holds the pair (409) for longer than a first attempt; it
/// goes, and the pair's road stands without a new start.
#[test]
fn a_pair_that_another_node_holds_is_taken_once_that_node_goes() {
    let Some(mut lab) = Lab::new("held-pair", true) else { return };
    lab.open_the_gate();
    let target = format!("127.0.0.1:{}", lab.s.port);
    let mut holder = lab.command(&words(&["node", "lab", &target, "--ephemeral-key"])).spawn().unwrap();
    let holder_lines = lines_of(&mut holder);
    lab.s.keep(holder);
    wait(&holder_lines, "online: ");
    let mut node = lab.node(&[]).spawn().unwrap();
    let lines = lines_of(&mut node);
    lab.s.keep(node);
    wait(&lines, "online at the DERP server");
    // The reason at the end of the conflict window can change again
    // between two writes of the file. The first 409 persists until online.
    let held = lab.status("pair", |road| road["reconnect"]["409_since_ms"].is_i64());
    std::thread::sleep(podssh_relay::reverse::FIRST_CONFLICT + Duration::from_secs(3));
    let waiting = lab.status("pair", failed_once);
    assert_eq!(waiting["reconnect"], held["reconnect"]);
    assert_eq!(waiting["since_ms"], held["since_ms"]);
    lab.s.cut_child(1);
    let seen = wait(&lines, "online: the relay takes this pair's sessions");
    assert!(!seen.iter().any(|line| line.contains("the pair's road ended")), "{seen:#?}");
}

/// No road: DERP alone ends as its sweep does; beside a pair whose relay is
/// gone, only once the pair had its whole first attempt.
#[test]
fn a_node_that_no_road_carries_ends_with_69_and_each_reason() {
    let Some(lab) = Lab::new("nothing", true) else { return };
    lab.s.cut_child(0);
    let started = Instant::now();
    let mut node = lab.node(&[]).spawn().unwrap();
    let lines = lines_of(&mut node);
    assert_eq!(code(&mut node), Some(69));
    assert!(started.elapsed() >= Duration::from_secs(29), "{:?}", started.elapsed());
    let last = wait(&lines, "no road came online: derp: no DERP server answered").pop().unwrap();
    assert!(last.contains("; pair: the node could not connect to the relay"), "{last}");

    std::fs::remove_dir_all(lab.s.home.join("cache")).unwrap();
    let started = Instant::now();
    let mut node = lab.node(&[]).spawn().unwrap();
    let lines = lines_of(&mut node);
    assert_eq!(code(&mut node), Some(69));
    assert!(started.elapsed() < Duration::from_secs(25), "{:?}", started.elapsed());
    wait(&lines, "no road came online: derp: no DERP server answered");
    drop(lab.relay);
}

/// Count real connections, including the initial probe, at the gate.
#[test]
fn ten_derp_cuts_each_have_one_loss_one_return_and_one_dial() {
    let Some(mut lab) = Lab::new("flaps", true) else { return };
    lab.open_the_gate();
    let mut node = lab.node(&[]).spawn().unwrap();
    let lines = lines_of(&mut node);
    lab.s.keep(node);
    let online = "online at the DERP server";
    wait(&lines, online);
    let initial = lab.front.dials();
    assert_eq!(initial, 2);
    for _ in 0..10 {
        lab.front.disconnect();
        let seen = wait(&lines, online);
        assert_eq!(seen.iter().filter(|l| l.contains("derp lost:")).count(), 1);
        assert_eq!(lab.front.dials(), 1);
    }
}

/// A CA file that is not there, as on a disk not mounted yet: a supervisor
/// starts a node of 69 again, and leaves one of 78 down.
#[test]
fn a_ca_file_that_is_not_there_ends_a_derp_node_with_the_code_that_is_tried_again() {
    let Some(lab) = Lab::new("bad-ca", true) else { return };
    let mut node = lab.node(&["--ca-file", "absent-ca.pem"]).spawn().unwrap();
    let lines = lines_of(&mut node);
    assert_eq!(code(&mut node), Some(69));
    let last = wait(&lines, "no road came online: ").pop().unwrap();
    assert!(last.contains("absent-ca.pem"), "{last}");
}

/// A detached child still owes its parent the ready line while the first
/// DERP probe waits. A replacement assumes that line has already gone.
#[cfg(unix)]
#[test]
fn an_upgrade_during_the_first_probe_leaves_the_starter_its_ready_line() {
    let Some(mut lab) = Lab::new("start-upgrade", false) else { return };
    let target = format!("127.0.0.1:{}", lab.s.port);
    let args = words(&["--detach-child", "node", "early", &target, "--derp", "--derp-server", &lab.server]);
    let mut child = lab
        .command(&args)
        .arg("--key")
        .arg(&lab.key)
        .arg("--allow")
        .arg(&lab.allow)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let lines = lines_of(&mut child);
    let stdout = child.stdout.take().unwrap();
    lab.s.keep(child);
    // Wait until the signal handler is installed, as podssh update does.
    let mark = lab.s.home.join(format!("cache/podssh/detached/node-{pid}.upgrade"));
    let until = Instant::now() + LIMIT;
    while !mark.exists() {
        assert!(Instant::now() < until, "no upgrade mark");
        std::thread::sleep(Duration::from_millis(10));
    }
    upgrade_support::ask(pid);
    wait(&lines, "an upgrade was asked");
    lab.open_the_gate();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let ready =
            BufReader::new(stdout).lines().map_while(Result::ok).any(|l| l.starts_with("podssh-detached ready "));
        let _ = tx.send(ready);
    });
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(true));
}
