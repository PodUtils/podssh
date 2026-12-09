//! Each refusal of an input before any side effect (T-1107), as a process,
//! offline: the case is refused with its code and its line, and the side
//! effect that it would have had first is absent from what the run says.
//! `podssh node --routes auto` says each network that it finds on a line of
//! its own (`--routes auto: ...`), even when it finds none, so no such line
//! means no scan of the kernel's tables and no read of a cloud's metadata
//! service. serve's reaper says `the reaper, ..., runs serve as pid N` once
//! its child started, so no such line means no child. A printed unit is on
//! stdout, so an empty stdout means no unit.
#![cfg(unix)]

mod pair_harness;

use std::os::unix::fs::PermissionsExt;

use pair_harness::{podssh, scratch};

/// One row: the words, the code, a part of the refusal's line, and a part
/// of a line that must not be there.
type Row<'a> = (Vec<&'a str>, i32, &'a str, &'a str);

#[test]
fn each_refusal_of_an_input_comes_before_its_scan_its_child_and_its_unit() {
    let home = scratch("t1107-order");
    let open_token = home.join("token-open");
    std::fs::write(&open_token, "not a token\n").unwrap();
    std::fs::set_permissions(&open_token, std::fs::Permissions::from_mode(0o644)).unwrap();
    let missing = home.join("token-missing");
    let (open_token, missing) = (open_token.display().to_string(), missing.display().to_string());
    let scan = "--routes auto:";
    let child = "the reaper,";
    #[rustfmt::skip]
    let rows: Vec<Row> = vec![
        // F12: no pair is stored under lab, and no other road is asked.
        (vec!["node", "lab", "--exit", "--routes", "auto,cloud"], 78, "no pair is stored under \"lab\"", scan),
        (vec!["node", "lab", "--exit", "--routes", "auto"], 78, "no pair is stored under \"lab\"", scan),
        // F11: the words, each before any scan.
        (vec!["node", "lab", "--exit", "--routes", "auto,"], 64, "an empty word", scan),
        (vec!["node", "lab", "--exit", "--routes", "auto,cloud,,10.0.0.0/8"], 64, "an empty word", scan),
        (vec!["node", "lab", "--exit", "--routes", "auto", "--routes-exclude", ""], 64, "--routes-exclude names no range", scan),
        (vec!["node", "lab", "--exit", "--routes", "auto,8.8.8.0/24"], 64, "--routes 8.8.8.0/24: a public network", scan),
        (vec!["node", "lab", "--exit", "--routes", "8.8.8.0/24"], 64, "--routes 8.8.8.0/24: a public network", scan),
        // F10: serve's own words before its reaper's child.
        (vec!["serve", "--stdio", "--reap", "--listen", "127.0.0.1:0"], 64, "--stdio and --listen: give one of them", child),
        (vec!["serve", "--listen", "127.0.0.1:0", "--reap", "--pty", "bad"], 64, "--pty takes auto, notify, line, kernel or no", child),
        (vec!["serve", "--stdio", "--reap", "--keep-lease", "1h"], 64, "--keep-lease needs NAME", child),
        (vec!["serve", "--stdio", "--reap", "--shell", "/bin/sh", "--no-shell"], 64, "--shell and --no-shell", child),
        (vec!["serve", "--stdio", "--reap", "--privsep", "yes"], 64, "--privsep takes auto, require or no", child),
        (vec!["serve", "--reap"], 64, "give --stdio", child),
        // F8: a printed unit runs the checks of --install that read no host.
        (vec!["serve", "lab", "--print-unit"], 78, "no pair is stored under \"lab\"", "ExecStart="),
        (vec!["serve", "lab", "--print-unit", "--tunnel-token-file", &open_token], 78, "--tunnel-token-file", "ExecStart="),
        (vec!["serve", "lab", "--print-unit", "--tunnel-token-file", &missing], 78, "--tunnel-token-file", "ExecStart="),
    ];
    for (args, code, says, absent) in rows {
        let (rc, out, err) = podssh(&home, &args, &[]);
        assert_eq!(rc, code, "{args:?}: {err}");
        assert!(err.contains(says), "{args:?}: {err}");
        assert!(!err.contains(absent) && !out.contains(absent), "{args:?}: {absent:?} came first: {err}");
        assert!(out.is_empty(), "{args:?}: {out}");
    }
}

/// The checks above leave a run of sound words to go on: a printed unit of
/// serve with its pair stored is on stdout (the side effect that they
/// guard is the run's own).
#[test]
fn a_sound_printed_unit_of_serve_is_still_printed() {
    let home = scratch("t1107-sound");
    pair_harness::store(&home, "lab", 0);
    let (rc, out, err) = podssh(&home, &["serve", "lab", "--print-unit"], &[]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("ExecStart="), "{out}");
}
