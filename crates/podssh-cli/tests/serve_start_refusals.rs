//! The refusals of `podssh serve`'s start (T-1127), one table: a refusal of
//! the words (64, "podssh did nothing") is serve's only line, with no line
//! of the helper, the capabilities or the cgroup before it; a refusal of the
//! setup after a bind (78: no authorized key, a file of keys that is a
//! directory or missing, a message of the day that is missing) never says
//! that serve listens and that keys guard each login. Unix's: serve refuses
//! Windows before all of these.

#![cfg(unix)]

mod serve_kit;

use std::process::{Command, Stdio};

use serve_kit::{podssh_env, run, scratch, BIN};

/// A key that parses (GitHub's host key), for the rows that need a key.
const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl github";

/// `podssh serve ARGS` in the scratch home, with nothing that could dial.
fn serve(home: &std::path::Path, args: &[&str]) -> (Option<i32>, String) {
    let mut cmd = Command::new(BIN);
    cmd.arg("serve").args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    podssh_env(&mut cmd, home);
    cmd.env_remove("PODSSH_LISTEN").env_remove("HTTPS_PROXY").env_remove("https_proxy");
    for name in ["PODSSH_LAST_RESORT", "PODSSH_TRANSIT", "PODSSH_FORWARDER_FALLBACK"] {
        cmd.env(name, "no");
    }
    let (code, _, err) = run(cmd, None);
    (code, err)
}

#[test]
fn a_refusal_of_the_start_says_no_start_line_before_it_and_no_listener_after_a_bind() {
    let dir = scratch("start-refusals");
    let home = dir.0.as_path();
    let keys_dir = home.join("keys.d");
    std::fs::create_dir_all(&keys_dir).unwrap();
    let (keys_dir, gone, motd) = (
        keys_dir.display().to_string(),
        home.join("none.pub").display().to_string(),
        home.join("none.motd").display().to_string(),
    );
    let long = "a".repeat(129);

    // The words: 64, and serve's one line.
    for (args, says) in [
        (vec![long.as_str()], "it has 129 characters, 128 at most"),
        (vec!["lab", "--iroh", "--quick-tunnel"], "--iroh and a tunnel of Cloudflare's"),
        (vec!["lab", "--revoked", "/none", "--no-e2e"], "--revoked names grants"),
    ] {
        let (code, err) = serve(home, &args);
        assert_eq!(code, Some(64), "{args:?}: {err}");
        let lines: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 1, "{args:?}: the refusal alone: {err}");
        assert!(lines[0].starts_with("podssh serve: ") && lines[0].contains(says), "{args:?}: {err}");
    }

    // The setup, after the bind: 78, and no line that serve listens.
    let listen = ["--listen", "127.0.0.1:0"];
    for (more, says) in [
        (vec![], "no authorized key"),
        // The reader's words of a directory are the cache's (podcrates): the code and the order alone.
        (vec!["--authorized-keys", keys_dir.as_str()], ""),
        (vec!["--authorized-keys", gone.as_str()], gone.as_str()),
        // A key that reads, and the shell that each host has: the motd's refusal is the last of the start.
        (vec!["--authorized-key", KEY, "--shell", "/bin/sh", "--motd", motd.as_str()], "--motd"),
    ] {
        let args: Vec<&str> = listen.iter().copied().chain(more).collect();
        let (code, err) = serve(home, &args);
        // A host that refuses the bind (a sandbox) ends at the bind, said.
        if code == Some(77) && err.contains("this host refuses the listener") {
            eprintln!("did not run {args:?}: this host refuses the bind");
            continue;
        }
        assert_eq!(code, Some(78), "{args:?}: {err}");
        assert!(err.contains(says), "{args:?}: {err}");
        assert!(!err.contains("listening on") && !err.contains("guard each login"), "{args:?}: {err}");
    }
}
