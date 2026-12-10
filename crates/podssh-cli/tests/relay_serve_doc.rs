//! What `podssh relay serve` says of itself (T-1125): its `/llms-full.txt`
//! is the document of its own deployment, which names its host and none of
//! the default relay's, and which `podssh relay spec --document` reads as it
//! reads the default relay's; its lines of a refusal read `refused STATUS`
//! and the words that the client got, with the role's cause after them; a
//! node that starts as it should makes no refusal. On the loopback with a
//! certificate of a test CA; it says that it did not run where this host
//! has no openssl.

mod ssh_harness;
mod throughput_harness;

use std::process::{Output, Stdio};
use std::time::{Duration, Instant};

use throughput_harness::{lines_of, wait_for, without_proxy, Cell, Session};

const LIMIT: Duration = Duration::from_secs(120);

/// The role with `extra` flags, its host (`relay-a.test:PORT`) and its CA;
/// `None` when this host cannot make its certificate.
fn role(s: &Session, extra: &[&str]) -> Option<(Cell, String, String)> {
    let cell = match Cell::podssh_relay(s, "podssh's relay role", extra) {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return None;
        }
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (host, ca) = (at("--relay-host"), at("--ca-file"));
    Some((cell, host, ca))
}

/// `podssh ARGS` against the role, with its CA and its name pinned to the
/// loopback, within `LIMIT`.
fn podssh(s: &Session, ca: &str, args: &[&str]) -> Output {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let mut cmd = without_proxy(s.command(&args));
    cmd.env("SSL_CERT_FILE", ca).env("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1");
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let deadline = Instant::now() + LIMIT;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("podssh {args:?} did not end within {LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

/// The role's event lines so far.
fn events(s: &Session) -> String {
    std::fs::read_to_string(s.home.join("fake-relay-normal-events.log")).unwrap_or_default()
}

#[test]
fn the_roles_document_is_its_own_and_relay_spec_reads_it() {
    let s = Session::start("serve-doc");
    let Some((_, host, ca)) = role(&s, &[]) else { return };
    let (name, port) = host.rsplit_once(':').map(|(h, p)| (h.to_string(), p.parse::<u16>().unwrap())).unwrap();
    podssh_ws::resolve::set_pins(podssh_ws::resolve::parse_pins("relay-a.test=127.0.0.1").unwrap());
    let trust = podssh_ws::Trust::File(ca.clone().into());
    let direct = podssh_ws::ProxyChoice::Direct;
    let asked = podssh_ws::https_get(&name, port, "/llms-full.txt", 1 << 20, &trust, &direct, LIMIT);
    let got = s.runtime.block_on(asked).expect("the role answers");
    assert_eq!(got.status, 200, "{}", got.body_text(200));
    let doc = String::from_utf8_lossy(&got.body).into_owned();
    assert!(doc.starts_with(&format!("# {host} ")), "the role's own host first: {doc}");
    assert!(doc.contains(&format!("wss://{host}/v1/node/<name>")), "{doc}");
    assert!(doc.contains("a `podssh relay serve` role"), "{doc}");
    for word in ["ajam.dev", "This deployment: **default**", "Workers", "colo", "VPC"] {
        assert!(!doc.contains(word), "the default relay's {word:?}: {doc}");
    }
    // The check of the relay's structure reads the role's document whole.
    let file = s.home.join("role-llms-full.txt");
    std::fs::write(&file, &doc).unwrap();
    let path = file.display().to_string();
    let out = podssh(&s, &ca, &["relay", "spec", "--document", path.as_str()]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("ok "), "{}", said(&out));
}

/// The role's lines of a refusal, one table: (the target, the line's
/// beginning, the cause that the role keeps). Each starts `refused 403
/// forward:` with the words that the client got.
#[test]
fn each_refusal_line_reads_its_status_and_the_clients_words() {
    let s = Session::start("serve-doc-lines");
    let Some((_, host, ca)) = role(&s, &[]) else { return };
    let rows: [(&str, &str, &str, Option<&str>); 3] = [
        (
            "nohost.invalid",
            "22",
            "refused 403 forward: nohost.invalid:22 not in the ALLOW list: this relay dials no address of it (",
            Some("no address"),
        ),
        (
            "127.0.0.1",
            "22",
            "refused 403 forward: 127.0.0.1:22 not in the ALLOW list: this relay dials no address of it (",
            Some("not a public address"),
        ),
        // A blocked port by its form, 400 on each road of the role (T-1252); `proxy` takes the layer here.
        ("140.82.112.3", "25", "refused 400 layer: port 25 is blocked", None),
    ];
    for (target, port, line, cause) in rows {
        let out = podssh(&s, &ca, &["proxy", "--relay-host", host.as_str(), "--ca-file", ca.as_str(), target, port]);
        assert!(!out.status.success(), "{target}:{port}: {}", said(&out));
        let log = events(&s);
        let found = log.lines().find(|l| l.starts_with(line)).unwrap_or_else(|| panic!("{line:?} in {log}"));
        if let Some(cause) = cause {
            assert!(found.contains(cause), "{found}");
        }
        assert!(found.contains("client=127.0.0.1"), "{found}");
    }
}

/// A node that starts as it should, on a pair of the role's, leaves no
/// line of a refusal: each request that it makes is one that the role
/// takes.
#[test]
fn a_healthy_node_start_makes_no_refusal() {
    let s = Session::start("serve-doc-node");
    let Some((_, host, ca)) = role(&s, &["--allow-private"]) else { return };
    let out = podssh(&s, &ca, &["relay", "pair", "lab", "--relay-host", host.as_str()]);
    assert!(out.status.success(), "{}", said(&out));
    let target = format!("127.0.0.1:{}", s.port);
    let args = vec!["node".to_string(), "lab".to_string(), target];
    let mut node = without_proxy(s.command(&args))
        .env("SSL_CERT_FILE", &ca)
        .env("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = lines_of(&mut node);
    s.keep(node);
    wait_for(&lines, "online").expect("the node is online on the role");
    // The rotation of its stop token comes within seconds of its socket.
    let deadline = Instant::now() + Duration::from_secs(20);
    while !events(&s).contains("reverse rotate") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    let log = events(&s);
    let refused: Vec<&str> = log.lines().filter(|l| l.starts_with("refused")).collect();
    assert!(refused.is_empty(), "a healthy node start: {refused:?}\n{log}");
}
