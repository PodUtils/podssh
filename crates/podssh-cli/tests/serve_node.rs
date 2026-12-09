//! `podssh serve NAME` (T-107, Approach item 5): the node of the pair NAME
//! whose sessions podssh's own SSH server answers in the process, with no
//! TARGET and no listener. Through the stand-in relay of the reverse road
//! (Python and openssl), `podssh ssh node://` logs in to it with the
//! authorized key, runs a command whose exit comes back, and is refused with
//! another key; a second serve NAME of the user ends at once (75);
//! `--stdio` with NAME is 64. A host with neither Python nor
//! openssl says that the test did not run. The flags of `podssh node` that
//! serve NAME takes are NAME's (64 with `--stdio`), and a token file of a
//! named tunnel that others can read, or a link, is refused (78) before a
//! host key is made (T-1075). Two roads at once, through stand-in DERP
//! servers, are `derp_road`'s module `derp_serve`. Unix's.

#![cfg(unix)]

mod pair_harness;
mod ssh_harness;
mod throughput_harness;

use std::process::Stdio;

use throughput_harness::{lines_of, wait_for, Cell, Session};

#[test]
fn an_operator_logs_in_to_serve_name_through_the_relay_and_its_exit_comes_back() {
    let s = Session::start("serve-node");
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
    let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let out = s
        .stand_in(&words(&["relay", "pair", "lab", "--relay-host", &relay]), &ca)
        .env(pins.0, pins.1)
        .output()
        .unwrap();
    assert!(out.status.success(), "podssh relay pair: {}", String::from_utf8_lossy(&out.stderr));

    // The session's key logs in; the authorized key is its public half.
    let key = s.home.join("host_key");
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    let serve = words(&["serve", "lab", "--authorized-key", public.trim(), "--shell", "/bin/sh"]);
    let mut node =
        s.stand_in(&serve, &ca).env(pins.0, pins.1).stdin(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let lines = lines_of(&mut node);
    s.keep(node);
    let first = wait_for(&lines, "serving").expect("serve's node starts");
    assert!(first.contains("podssh serve, in this process"), "{first}");
    wait_for(&lines, "online").expect("the node is online");

    // A second serve lab of this user ends at once on the first's lock
    // (75), never after the relay's 409.
    let mut second = s
        .stand_in(&serve, &ca)
        .env(pins.0, pins.1)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let began = std::time::Instant::now();
    let code = loop {
        if let Some(status) = second.try_wait().unwrap() {
            break status.code();
        }
        if began.elapsed() > std::time::Duration::from_secs(10) {
            let _ = second.kill();
            let _ = second.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let mut said = String::new();
    std::io::Read::read_to_string(second.stderr.as_mut().unwrap(), &mut said).unwrap();
    assert_eq!(code, Some(75), "{said}");
    assert!(said.contains("serve lab runs already") && !said.contains("409"), "{said}");

    let user = std::env::var("USER").unwrap_or_else(|_| "tester".into());
    let login = |identity: &std::path::Path| {
        let mut args = vec!["ssh".to_string(), "-i".into(), identity.display().to_string()];
        args.extend(["-o".into(), "IdentitiesOnly=yes".into()]);
        args.extend(s.common());
        args.extend([format!("node://{user}@lab"), "echo SERVED-$((40+2)); exit 3".into()]);
        s.stand_in(&args, &ca).env(pins.0, pins.1).stdin(Stdio::null()).output().unwrap()
    };
    let out = login(&key);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{err}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "SERVED-42\n", "{err}");
    assert_eq!(s.connections.load(std::sync::atomic::Ordering::SeqCst), 0, "no TARGET is dialled: {err}");

    // Another key is refused by serve, as sshd refuses it.
    let other = s.home.join("other_key");
    let made = s
        .command(&words(&["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &other.display().to_string()]))
        .output()
        .unwrap();
    assert!(made.status.success());
    let out = login(&other);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(255), "{err}");
    assert!(err.contains("Permission denied") || err.contains("publickey"), "{err}");
    s.revoke_later("lab");
}

#[test]
fn stdio_and_name_together_are_a_usage_error() {
    let s = Session::start("serve-node-usage");
    let args = ["serve", "--stdio", "lab", "--authorized-key", "ssh-ed25519 AAAA x"].map(String::from);
    let out = s.command(&args).stdin(Stdio::null()).output().unwrap();
    assert_eq!(out.status.code(), Some(64), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--stdio and NAME"));
}

/// NAME with no pair stored, and no road of a node with no pair: 78, said
/// before the host key, so that the cache holds no new key (T-1043).
#[test]
fn name_with_no_pair_is_refused_before_a_host_key_is_made() {
    let s = Session::start("serve-node-no-pair");
    // A key that parses (GitHub's host key): the keys are read first.
    let key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl github";
    let args = ["serve", "nopair", "--authorized-key", key].map(String::from);
    let out = s.command(&args).stdin(Stdio::null()).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(78), "{err}");
    assert!(err.contains("no pair is stored under \"nopair\""), "{err}");
    assert!(!err.contains("host key"), "no key was said: {err}");
    // One line, the refusal: no line of serve's start comes before it (T-1233).
    assert_eq!(err.trim_end().lines().count(), 1, "one line: {err}");
    let made = s.home.join("cache").join("podssh").join("serve_host_ed25519_key");
    assert!(!made.exists(), "a host key was made: {}", made.display());
    // A label that the store cannot take is a usage error, also before any line.
    let args = ["serve", "Not A Label!", "--authorized-key", key].map(String::from);
    let out = s.command(&args).stdin(Stdio::null()).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!((out.status.code(), err.trim_end().lines().count()), (Some(64), 1), "{err}");
}

/// A flag of the node with `--stdio` is a usage error that names it (T-1075).
#[test]
fn a_node_flag_with_stdio_is_a_usage_error() {
    let s = Session::start("serve-node-flag-stdio");
    let args = ["serve", "--stdio", "--derp", "--authorized-key", "ssh-ed25519 AAAA x"].map(String::from);
    let out = s.command(&args).stdin(Stdio::null()).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(64), "{err}");
    assert!(err.contains("--derp is a flag of the node of serve NAME"), "{err}");
}

/// The token file of a named tunnel (T-1075, T-1081): one that others can
/// read, and a link to a private one, are refused (78) before a host key
/// is made, and the line names the flag, never the token.
#[test]
fn a_token_file_that_others_can_read_or_a_link_is_refused_before_a_host_key() {
    use std::os::unix::fs::PermissionsExt;
    let s = Session::start("serve-node-token");
    let key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl github";
    // The repository's fixture form: no credential.
    let body = "TESTONLYNOTATOKEN\n";
    let open = s.home.join("token-open");
    std::fs::write(&open, body).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
    let private = s.home.join("token-private");
    std::fs::write(&private, body).unwrap();
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o600)).unwrap();
    let link = s.home.join("token-link");
    std::os::unix::fs::symlink(&private, &link).unwrap();
    for file in [&open, &link] {
        let file = file.display().to_string();
        let args = ["serve", "lab", "--authorized-key", key, "--tunnel-token-file", file.as_str()].map(String::from);
        let out = s.command(&args).stdin(Stdio::null()).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(78), "{file}: {err}");
        assert!(err.contains("--tunnel-token-file"), "{err}");
        assert!(!err.contains("TESTONLYNOTATOKEN"), "the token goes in no line: {err}");
        assert!(!err.contains("host key"), "no key was said: {err}");
    }
    let made = s.home.join("cache").join("podssh").join("serve_host_ed25519_key");
    assert!(!made.exists(), "a host key was made: {}", made.display());
}
