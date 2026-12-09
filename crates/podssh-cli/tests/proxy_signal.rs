//! A signal stops `podssh proxy` with the code that `pipe` gives and one
//! line that names it (T-1198): SIGINT is 130, SIGTERM 143. The relay is a
//! listener on the loopback that takes the connection and says nothing, so
//! the proxy is mid-open when the signal comes; the signal is sent only
//! once the connection arrived, which is after the proxy took its handlers.
#![cfg(unix)]

use std::io::Read;
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn each_signal_stops_the_proxy_with_its_code_and_one_line() {
    for (signal, code, name) in [(libc::SIGINT, 130, "SIGINT"), (libc::SIGTERM, 143, "SIGTERM")] {
        let relay = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = relay.local_addr().unwrap().port();
        let mut child = Command::new(env!("CARGO_BIN_EXE_podssh"))
            .args(["proxy", "127.0.0.1", "22"])
            .env("PODSSH_SSH_CONFIG", "none")
            .env("PODSSH_SETTINGS", "none")
            .env("PODSSH_SESSION_LOG", "no")
            .env("PODSSH_RELAY", format!("localhost:{port}"))
            .env_remove("HTTPS_PROXY")
            .env_remove("https_proxy")
            .env_remove("ALL_PROXY")
            .env_remove("PODSSH_OFFLINE")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("podssh proxy runs");
        let (_held, _) = relay.accept().expect("the proxy reached the relay");
        // SAFETY: a signal to the podssh that this test started.
        unsafe { libc::kill(child.id() as libc::pid_t, signal) };
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if start.elapsed() > Duration::from_secs(20) {
                let _ = child.kill();
                panic!("{name}: the proxy did not stop");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut err = String::new();
        let _ = child.stderr.take().unwrap().read_to_string(&mut err);
        assert_eq!(status.code(), Some(code), "{name}: {err}");
        let last = err.lines().last().unwrap_or_default();
        assert!(last.contains(name) && last.starts_with("podssh proxy:"), "{name}: {err}");
    }
}
