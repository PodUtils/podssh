//! `podssh node --print-unit` and `podssh serve --print-unit`, and the
//! refusals of `--install --system --run-as` and `--uninstall --system`
//! (T-709), as a process, offline: a printed unit is on stdout and no file
//! is written; a flag that goes with no other is refused with 64 before
//! anything is probed; a run with no root is refused with 77, and a user
//! with no passwd entry with 78. No test needs root, and none writes a unit.
//! A unit of this user's node is printed as `--install` would write it: a
//! TARGET that the node refuses is 64, and a pair not stored 78 (T-1024).
#![cfg(unix)]

mod pair_harness;

use std::path::Path;

use pair_harness::{cache_dir, podssh, scratch, store};

/// Each file under `dir`, for the check that nothing was written.
fn files(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(at) = todo.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            match path.is_dir() {
                true => todo.push(path),
                false => found.push(path.display().to_string()),
            }
        }
    }
    found.sort();
    found
}

fn root() -> bool {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() == 0 }
}

#[test]
fn a_printed_unit_of_a_node_is_on_stdout_and_nothing_is_written() {
    let home = scratch("t709-print");
    store(&home, "lab", 0);
    let before = files(&home);
    let (rc, out, err) = podssh(&home, &["node", "lab", "127.0.0.1:22", "--print-unit"], &[]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.starts_with("# Written by podssh node.\n"), "{out}");
    let env = cache_dir(&home).join("node-lab.env");
    assert!(out.contains(&format!("node lab 127.0.0.1:22 --env-file {}", env.display())), "{out}");
    assert!(out.contains("WantedBy=default.target"), "{out}");
    // The neutral description (T-1175), or the name of --unit-name.
    assert!(out.contains("\nDescription=pod-agent node lab\n"), "{out}");
    assert!(!env.exists(), "the file of the variables was written");
    assert_eq!(files(&home), before, "a printed unit writes nothing");
    let own = ["node", "lab", "127.0.0.1:22", "--print-unit", "--unit-name", "backup-sync"];
    let (rc, out, err) = podssh(&home, &own, &[]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("\nDescription=backup-sync\n"), "{out}");
    assert_eq!(files(&home), before, "a printed unit writes nothing");
}

/// A unit is printed only where `--install` would write it: each case is
/// refused with its code, its line names the cause, and stdout is empty.
#[test]
fn a_printed_unit_of_a_node_is_refused_where_its_install_would_be() {
    let home = scratch("t1024-print");
    store(&home, "lab", 0);
    for (args, code, says) in [
        (vec!["node", "nosuch", "127.0.0.1:22", "--print-unit"], 78, "no pair is stored under \"nosuch\""),
        (vec!["node", "lab", "--print-unit"], 64, "missing TARGET"),
        (vec!["node", "lab", "127.0.0.1:0x", "--print-unit"], 64, "TARGET 127.0.0.1:0x"),
        (vec!["node", "nosuch", "--print-unit"], 64, "missing TARGET"),
        (vec!["node", "lab", "127.0.0.1:22", "--print-unit", "--unit-name", "a/b"], 64, "--unit-name \"a/b\""),
    ] {
        let (rc, out, err) = podssh(&home, &args, &[]);
        assert_eq!(rc, code, "{args:?}: {err}");
        assert!(err.contains(says), "{args:?}: {err}");
        assert!(out.is_empty(), "{args:?}: {out}");
    }
}

#[test]
fn a_printed_unit_of_serve_names_its_flags_and_writes_nothing() {
    let home = scratch("t709-serve");
    // Printed only where --install would write it: with its pair (T-1107).
    store(&home, "lab", 0);
    let before = files(&home);
    let args = ["serve", "lab", "--no-forwarding", "--authorized-keys", "keys", "--print-unit"];
    let (rc, out, err) = podssh(&home, &args, &[]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.starts_with("# Written by podssh serve.\n"), "{out}");
    assert!(out.contains(" serve lab --authorized-keys /") && out.contains(" --no-forwarding"), "{out}");
    assert_eq!(files(&home), before, "a printed unit writes nothing");
    let (rc, _, err) = podssh(&home, &["serve", "--stdio", "--print-unit"], &[]);
    assert_eq!(rc, 64, "{err}");
    let (rc, out, err) = podssh(&home, &["serve", "nosuch", "--print-unit"], &[]);
    assert_eq!(rc, 78, "{err}");
    assert!(err.contains("no pair is stored under \"nosuch\"") && out.is_empty(), "{err}");
}

#[test]
fn the_flags_of_a_system_unit_that_go_with_no_other_are_refused_with_64() {
    let home = scratch("t709-flags");
    for (args, says) in [
        (vec!["--print-unit", "--install"], "--print-unit"),
        (vec!["--system"], "--system goes with"),
        (vec!["--install", "--run-as", "nobody"], "--run-as USER goes with --system"),
        (vec!["--install", "--system"], "--system needs --run-as"),
        (vec!["--print-unit", "--system"], "--system needs --run-as"),
    ] {
        let mut all = vec!["node", "lab", "127.0.0.1:22"];
        all.extend_from_slice(&args);
        let (rc, out, err) = podssh(&home, &all, &[]);
        assert_eq!(rc, 64, "{all:?}: {err}");
        assert!(err.contains(says), "{all:?}: {err}");
        assert!(out.is_empty(), "{all:?}: {out}");
    }
}

#[test]
fn a_system_install_with_no_root_is_refused_with_77_and_writes_nothing() {
    if root() {
        eprintln!("did not run: this test runs as root, whose install would be real");
        return;
    }
    let home = scratch("t709-root");
    let args = ["node", "lab", "127.0.0.1:22", "--install", "--system", "--run-as", "nobody"];
    let (rc, _, err) = podssh(&home, &args, &[]);
    assert_eq!(rc, 77, "{err}");
    assert!(err.contains("root"), "{err}");
    let (rc, _, err) = podssh(&home, &["node", "lab", "--uninstall", "--system"], &[]);
    assert_eq!(rc, 77, "{err}");
}

#[test]
fn a_system_unit_of_a_user_with_no_passwd_entry_is_refused_with_78() {
    let home = scratch("t709-user");
    let args = ["node", "lab", "127.0.0.1:22", "--print-unit", "--system", "--run-as", "no-such-user-t709"];
    let (rc, out, err) = podssh(&home, &args, &[]);
    // A setting that cannot be used (T-1108).
    assert_eq!(rc, 78, "{err}");
    assert!(err.contains("/etc/passwd") && err.contains("no-such-user-t709"), "{err}");
    assert!(out.is_empty(), "{out}");
}

/// Each flag that a service does not take is refused by `--install` itself,
/// with its code and its name, and so is a road that the run would refuse
/// (T-1412): nothing is installed with 0 to fail at each start.
#[test]
fn an_install_refuses_what_its_service_would_refuse() {
    let home = scratch("t1412-refused");
    store(&home, "lab", 0);
    let node = ["node", "lab", "127.0.0.1:22"];
    let serve = ["serve", "lab"];
    let table: &[(&[&str], &[&str], i32, &str)] = &[
        (&node, &["--temporary", "k"], 64, "--temporary"),
        (&node, &["--ephemeral-key"], 64, "--ephemeral-key"),
        (&node, &["--iroh", "--iroh-ephemeral"], 64, "--iroh-ephemeral"),
        (&node, &["--ask"], 64, "--ask"),
        (&node, &["--carrier", "stdio"], 64, "--carrier"),
        (&node, &["--grant-to", "k"], 64, "--grant-to"),
        (&node, &["--grant-route", "r"], 64, "--grant-route"),
        (&node, &["--grant-for", "1h"], 64, "--grant-for"),
        (&node, &["--detach"], 64, "--detach"),
        (&node, &["--detach-name", "x"], 64, "--detach-name"),
        (&node, &["--env-file", "x"], 64, "--env-file"),
        // A published site has the TARGET of its flag.
        (&node, &["--publish-tls", "127.0.0.1:443"], 64, "--publish-tls"),
        // A road that needs a door, with neither --allow nor a net.
        (&node, &["--quick-tunnel"], 64, "--allow"),
        (&node, &["--derp"], 64, "--allow"),
        (&node, &["--bore"], 64, "--allow"),
        (&node, &["--frp", "f"], 64, "--allow"),
        (&serve, &["--login-timeout", "9"], 64, "--login-timeout"),
        (&serve, &["--max-connections", "4"], 64, "--max-connections"),
        (&serve, &["--pending-max", "4"], 64, "--pending-max"),
        (&serve, &["--stdio"], 64, "--stdio"),
        (&serve, &["--listen", "127.0.0.1:0"], 64, "--listen"),
        (&serve, &["--ask"], 64, "--ask"),
    ];
    let before = files(&home);
    // No program is on PATH, so that a run that is not refused installs nothing.
    let bin = home.join("none").display().to_string();
    for (run, flags, code, says) in table {
        for verb in ["--install", "--print-unit"] {
            let args = [run, *flags, &[verb]].concat();
            let (rc, out, err) = podssh(&home, &args, &[("PATH", &bin)]);
            assert_eq!(rc, *code, "{args:?}: {out}{err}");
            assert!(err.contains(says) && out.is_empty(), "{args:?}: {out}{err}");
        }
    }
    // serve's login guards the pair's road; another road needs the node's door.
    for road in ["--derp", "--quick-tunnel"] {
        let (rc, out, err) = podssh(&home, &["serve", "lab", road, "--install"], &[("PATH", &bin)]);
        assert!(rc == 64 && err.contains("--allow") && out.is_empty(), "{road}: {rc}: {out}{err}");
    }
    assert_eq!(files(&home), before, "a refused install writes nothing");
    let site = ["node", "lab", "--publish-tls", "127.0.0.1:443", "--print-unit"];
    let (rc, out, err) = podssh(&home, &site, &[]);
    assert!(rc == 0 && out.contains("--publish-tls 127.0.0.1:443"), "{out}{err}");
    // The GSRN road needs no pair: a build with none says so.
    let gsr = ["node", "alone", "127.0.0.1:22", "--gsr", "--allow", "keys", "--print-unit"];
    let (rc, _, err) = podssh(&home, &gsr, &[]);
    assert!(rc != 78 && !err.contains("no pair"), "{rc}: {err}");
}

/// The settings and the net of an install are what its service reads: one
/// that cannot be read stops the install (78), and names the file.
#[test]
fn an_install_with_a_net_or_settings_that_cannot_be_read_is_refused() {
    let home = scratch("t1412-net");
    store(&home, "lab", 0);
    let gone = home.join("gone").display().to_string();
    // A value that no line of the service's file holds is no value left out.
    let two = "a\nb";
    for (name, value) in [
        ("PODSSH_NET", gone.as_str()),
        ("PODSSH_NET", "net.doc"),
        ("PODSSH_SETTINGS", &gone),
        ("PODSSH_RELAY_RANK", two),
        ("NO_PROXY", two),
    ] {
        for run in [&["node", "lab", "127.0.0.1:22", "--print-unit"][..], &["serve", "lab", "--print-unit"]] {
            let (rc, out, err) = podssh(&home, run, &[(name, value)]);
            assert_eq!(rc, 78, "{name}={value} {run:?}: {out}{err}");
            assert!(err.contains(name) && out.is_empty(), "{name}={value} {run:?}: {out}{err}");
        }
    }
    let (rc, out, err) = podssh(&home, &["node", "lab", "127.0.0.1:22", "--print-unit"], &[("PODSSH_NET", "no")]);
    assert!(rc == 0 && !out.is_empty(), "{err}");
}
