//! The file of ECH lists (T-1266) on the relay's roads (T-1273), as a
//! process: pod-relay's sessions and the mint read the TLS context's own
//! cache, which reaches the file through podssh's reader of HTTPS records.
//! A name that the file keeps as one with no list is not read again: a
//! proxy of the test, which refuses each CONNECT and keeps its line, sees
//! the relay host alone. With no file, the resolvers are asked through it
//! first. Unix alone: the file is read only where it is private.
#![cfg(unix)]

mod refusing_proxy;
mod ssh_harness;
mod throughput_harness;

use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use refusing_proxy::refusing_proxy;
use throughput_harness::{command_in, Session};

const LIMIT: Duration = Duration::from_secs(120);
/// The relay host, which publishes nothing.
const HOST: &str = "relay-a.test";
/// A throwaway token of the test, so that `proxy` and `ping` mint none.
const TOKEN: &str = "ech-lists-test-token-0123456789";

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

/// The file of lists in `dir`, with `HOST` kept as a name with no list for
/// 250 s more, as a run that read its record writes it.
fn plant_miss(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let end = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() + 250;
    let path = dir.join("ech-lists.txt");
    std::fs::write(&path, format!("# podssh ech lists v1\n{HOST}\t{end}\tnone\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn a_name_that_the_file_keeps_is_not_read_again_on_the_relay_s_roads() {
    use std::os::unix::fs::PermissionsExt;
    let s = Session::start("ech-lists");
    let host_port = format!("{HOST}:{}", TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port());
    let hp = host_port.as_str();
    let commands: [(&str, Vec<String>); 2] = [
        ("proxy", ["proxy", "--relay-host", hp, "127.0.0.1", "22"].map(String::from).into()),
        ("ping", ["ping", "--relay-host", hp, "--count", "1", "--target", "127.0.0.1:22"].map(String::from).into()),
    ];
    for (name, args) in &commands {
        for planted in [true, false] {
            let cache = s.home.join(format!("cache-{name}-{planted}"));
            std::fs::create_dir_all(&cache).unwrap();
            std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o700)).unwrap();
            if planted {
                plant_miss(&cache);
            }
            let (proxy, seen) = refusing_proxy();
            let mut cmd = command_in(&s.home, args);
            for var in ["https_proxy", "ALL_PROXY", "all_proxy", "NO_PROXY", "no_proxy", "PODSSH_RELAY"] {
                cmd.env_remove(var);
            }
            cmd.env_remove("PODSSH_RELAY_ADDR").env_remove("PODSSH_LEASE_FILE");
            // `yes`: the record of a name of a reserved suffix is read too.
            cmd.env("HTTPS_PROXY", format!("http://127.0.0.1:{proxy}")).env("PODSSH_ECH", "yes");
            cmd.env("PODSSH_CACHE_DIR", &cache).env("PODSSH_RELAY_TOKEN", TOKEN).env("PODSSH_CLEARTEXT", "no");
            cmd.env("PODSSH_DIRECT", "no").env("PODSSH_LAST_RESORT", "no").env("PODSSH_FORWARDER_FALLBACK", "no");
            cmd.env("PODSSH_QUIC", "no");
            cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            let out = ran(cmd);
            let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            let row = format!("{name}, planted {planted}");
            assert_ne!(out.status.code(), Some(0), "{row}: the proxy refuses the relay too: {said}");
            let seen = seen.lock().unwrap().clone();
            // The name has no list, so the hello is plain, as `yes` sends it.
            assert!(seen.iter().any(|line| line.contains(HOST)), "{row}: the relay's CONNECT: {seen:?}");
            let read = seen.iter().any(|line| !line.contains(HOST));
            assert_eq!(read, !planted, "{row}: a resolver asked where the file kept nothing: {seen:?}");
            if !planted {
                let kept = std::fs::read_to_string(cache.join("ech-lists.txt")).unwrap_or_default();
                assert!(!kept.contains(HOST), "{row}: a failed read is not kept: {kept}");
            }
        }
    }
}
