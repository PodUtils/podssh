//! `podssh doctor` through a proxy that is not there (T-1108): a CONNECT
//! probe that the proxy itself failed is FAIL, not a fact of the way out.
//! The proxy is a port of the loopback that nobody listens on, so each dial
//! through it is refused at once, and no probe leaves this host.

mod cleanup;

use std::process::{Command, Stdio};

/// Every variable that could steer the doctor somewhere this test did not
/// choose.
const STEERING: &[&str] = &[
    "https_proxy",
    "HTTPS_PROXY",
    "all_proxy",
    "ALL_PROXY",
    "http_proxy",
    "HTTP_PROXY",
    "no_proxy",
    "NO_PROXY",
    "PODSSH_OFFLINE",
    "PODSSH_RELAY",
    "PODSSH_RELAY_ADDR",
    "PODSSH_RELAY_TOKEN",
    "SSL_CERT_FILE",
    "SSH_AUTH_SOCK",
];

/// The bound on the run: each dial is refused on the loopback at once.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(120);

#[test]
fn a_connect_probe_through_a_proxy_that_is_not_there_is_fail() {
    let home = std::env::temp_dir().join(format!("podssh-doctor-proxy-down-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    cleanup::at_test_end(&home);
    // A port that was free a moment ago, and that nobody listens on now.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.args(["doctor", "--relay-host", "relay.example", "--jobs", "1"]);
    cmd.env("HOME", &home).env("USERPROFILE", &home);
    for name in STEERING {
        cmd.env_remove(name);
    }
    cmd.env("https_proxy", format!("http://127.0.0.1:{port}"));
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut out = child.stdout.take().unwrap();
    let out = std::thread::spawn(move || std::io::read_to_string(&mut out).unwrap_or_default());
    let deadline = std::time::Instant::now() + LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            panic!("podssh doctor still ran after {LIMIT:?}");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let out = out.join().unwrap();
    let _ = std::fs::remove_dir_all(&home);
    // The report has failures, so its code is 1, read directly.
    assert_eq!(status.code(), Some(1), "{out}");
    let words = |l: &str| l.split_whitespace().map(str::to_string).collect::<Vec<_>>();
    let connects: Vec<&str> = out.lines().filter(|l| words(l).get(1).map(String::as_str) == Some("CONNECT")).collect();
    assert!(!connects.is_empty(), "{out}");
    for line in &connects {
        assert_eq!(words(line).first().map(String::as_str), Some("FAIL"), "{line}");
    }
    assert!(connects.iter().any(|l| l.contains("the proxy failed, not its answer")), "{out}");
    let probe = out.lines().find(|l| words(l).get(1..3) == Some(&["IP".to_string(), "CONNECT".to_string()][..]));
    let probe = probe.unwrap_or_else(|| panic!("no IP CONNECT line:\n{out}"));
    assert!(probe.trim_start().starts_with("FAIL") && probe.contains("the proxy failed"), "{probe}");
}
