//! The lines of a run whose proxy refuses each connection (T-1126): each
//! relay host's failure is said once, with no "(os error N)", and no line
//! promises what -v adds while the lines are shown. The proxy is port 1 of
//! the loopback, where nothing listens (never a freed port, which another
//! process can take), so each dial is refused at once and none leaves this
//! host. The roads of other parties that follow the relay are off.

mod cleanup;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The bound on one run: each dial is refused on the loopback at once.
const LIMIT: Duration = Duration::from_secs(60);

/// A proxy that refuses each connection.
const PROXY: &str = "http://127.0.0.1:1";

/// Every variable that could steer a run somewhere this test did not choose.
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
    "PODSSH_DIRECT",
    "PODSSH_MPTCP",
    "SSL_CERT_FILE",
    "SSH_AUTH_SOCK",
];

/// The built-in relay host and each of its seed pool, which a fresh cache
/// tries after it: the hosts whose failures the lines name.
fn hosts() -> Vec<String> {
    let seed = podssh_relay::pool::seed().into_iter().map(|h| h.to_string());
    std::iter::once(podssh_relay::relay::default_relay_host().to_string()).chain(seed).collect()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("podssh-refused-proxy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    podssh_relay::cache::private_dir(&dir).expect("a scratch directory");
    cleanup::at_test_end(&dir);
    dir
}

/// `podssh ARGS` with HOME and the cache under `home`, through the proxy
/// that refuses: its code, read directly, and its stderr.
fn run(home: &Path, args: &[&str]) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.args(args);
    for name in STEERING {
        cmd.env_remove(name);
    }
    cmd.env("HTTPS_PROXY", PROXY).env("https_proxy", PROXY);
    // The roads of other parties that follow the relay, which no test asks.
    cmd.env("PODSSH_LAST_RESORT", "no").env("PODSSH_TRANSIT", "no").env("PODSSH_FORWARDER_FALLBACK", "no");
    cmd.env("PODSSH_SSH_CONFIG", "none").env("PODSSH_SETTINGS", "none");
    cmd.env("HOME", home).env("USERPROFILE", home);
    cmd.env("XDG_CACHE_HOME", home.join("cache")).env("LOCALAPPDATA", home.join("cache"));
    let started = Instant::now();
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let mut err = child.stderr.take().unwrap();
    let err = std::thread::spawn(move || std::io::read_to_string(&mut err).unwrap_or_default());
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            panic!("podssh {args:?} still ran after {} s", LIMIT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    (status.code().unwrap_or(-1), err.join().unwrap())
}

/// One rule for each command that opens through the relay: its code, each
/// line once, each host's failure in one line at most, no "(os error N)",
/// and no hint of lines that are shown already.
#[test]
fn each_relay_host_s_failure_is_said_once_with_no_os_error() {
    let hosts = hosts();
    for (name, args, code) in [
        ("ssh", &["ssh", "-o", "BatchMode=yes", "git@github.com", "true"][..], 255),
        ("proxy", &["proxy", "github.com", "22"][..], 69),
    ] {
        let home = scratch(name);
        let (rc, err) = run(&home, args);
        assert_eq!(rc, code, "podssh {name}:\n{err}");
        let lines: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
        assert!(!lines.is_empty(), "podssh {name} said nothing");
        assert!(!err.contains("os error"), "podssh {name}:\n{err}");
        assert!(!err.contains("-v gives"), "podssh {name}:\n{err}");
        let mut seen = HashSet::new();
        for line in &lines {
            assert!(seen.insert(*line), "podssh {name} said a line twice: {line}\n{err}");
        }
        for host in &hosts {
            let naming = lines.iter().filter(|l| l.contains(&format!("{host}: "))).count();
            assert!(naming <= 1, "podssh {name} said {host}'s failure {naming} times:\n{err}");
        }
    }
}
