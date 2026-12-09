//! `podssh up` (T-1162, GitHub #396), as processes: what it refuses before it
//! reads or makes anything (64, one line), and the unit that it prints, which
//! is the unit of `serve NAME` with the net's flags. The service itself, its
//! start and the reboot are T-1164's run on a host. Unix's.

#![cfg(unix)]

mod serve_kit;
mod ssh_harness;
mod throughput_harness;

use std::path::Path;
use std::process::{Command, Stdio};

use serve_kit::{podssh_env, scratch, BIN};

/// A fingerprint of the form that `--net-owner` takes.
const OWNER: &str = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

/// `podssh ARGS` in the scratch `home`, with no net held and none read.
fn podssh(home: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let mut cmd = Command::new(BIN);
    cmd.args(args).stdin(Stdio::null());
    podssh_env(&mut cmd, home);
    cmd.env("PODSSH_OFFLINE", "1").env("PODSSH_NET", "no").env_remove("PODSSH_CONFIG");
    let out = cmd.output().expect("podssh runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn up_refuses_what_it_lacks_in_one_line_before_it_makes_anything() {
    let home = scratch("t1162-refused");
    let url = "https://net.example/fleet.doc";
    let table: &[(&[&str], &str)] = &[
        (&["up"], "up with no NAME reads this host's name from the net"),
        (&["up", "w1"], "no net: give --net-url"),
        (&["up", "w1", "--net-url", url], "--net-owner"),
        (&["up", "w1", "--net-owner", OWNER], "go with --net-url"),
        (&["up", "w1", "--net-url", "http://net.example/d", "--net-owner", OWNER], "TLS alone"),
        (&["up", "w1", "--name", "w2", "--net-url", url, "--net-owner", OWNER], "differ"),
        (&["up", "w1", "--system", "--net-url", url, "--net-owner", OWNER], "go with --service or --print-unit"),
    ];
    for (args, says) in table {
        let (rc, out, err) = podssh(&home.0, args);
        assert_eq!(rc, Some(64), "{args:?}: {err}");
        assert!(err.contains(says), "{args:?}: {err}");
        assert_eq!(err.trim_end().lines().count(), 1, "one line: {err}");
        assert!(out.is_empty(), "{args:?}: {out}");
    }
}

#[test]
fn the_unit_of_up_is_the_unit_of_serve_with_the_net() {
    let home = scratch("t1162-unit");
    let url = "https://net.example/fleet.doc";
    for args in [
        &["up", "w1", "--net-url", url, "--net-owner", OWNER, "--print-unit"][..],
        &["up", "--name", "w1", "--net-url", url, "--net-owner", OWNER, "--print-unit"][..],
    ] {
        let (rc, out, err) = podssh(&home.0, args);
        assert_eq!(rc, Some(0), "{args:?}: {err}");
        let exec = out.lines().find(|l| l.starts_with("ExecStart=")).unwrap_or_else(|| panic!("{out}"));
        for word in [" serve w1 ", " --net-url https://net.example/fleet.doc", " --net-owner SHA256:", " --derp"] {
            assert!(exec.contains(word), "{word}: {exec}");
        }
        assert!(exec.ends_with("serve-w1.env"), "{exec}");
        assert!(err.is_empty(), "a print says nothing else: {err}");
    }
    // The same words with --service print the same unit, and make none.
    let args = ["up", "w1", "--service", "--print-unit", "--net-url", url, "--net-owner", OWNER];
    let (rc, out, err) = podssh(&home.0, &args);
    assert_eq!(rc, Some(0), "{err}");
    assert!(out.contains("ExecStart="), "{out}");
    assert!(!home.0.join(".config").exists(), "nothing is written");
}

#[test]
fn up_is_in_the_help() {
    let home = scratch("t1162-help");
    let (rc, out, _) = podssh(&home.0, &["--help"]);
    assert_eq!(rc, Some(0));
    assert!(out.lines().any(|l| l.trim_start().starts_with("up ")), "{out}");
}

/// A node with no key and no `--allow` (T-1233): the key is made and shown in
/// a line of `up` (64) that names what to run, not the line of `--derp`.
#[test]
fn up_with_no_node_key_makes_it_and_names_the_line_to_run() {
    let home = scratch("t1233-no-key");
    let args = ["up", "w1", "--net-url", "https://net.example/fleet.doc", "--net-owner", OWNER];
    let (rc, out, err) = podssh(&home.0, &args);
    assert_eq!(rc, Some(64), "{err}");
    assert_eq!(err.trim_end().lines().count(), 1, "one line: {err}");
    assert!(err.contains("podssh up:") && err.contains("is new") && err.contains("podssh net add w1 "), "{err}");
    assert!(!err.contains("--derp"), "{err}");
    assert!(out.is_empty(), "{out}");
}
