//! `ts` behaviour tests (Tailscale): dispatch maps every failure to
//! a non-zero exit with empty stdout, and the VERB_OWNER row is gone.
//!
//! The plant for this suite is deleting the `Parsed::Ts` arm in
//! `dispatch.rs`: every test below must fail, because the arm — not the
//! removed owner row — does the work. `run` uses `Tty::none` (a pipe), so
//! every case carries `--timeout` past the `--timeout` gate except the gate test.
//!
//! Shapes that would attempt a live start (valid key + state) are absent
//! here: they would dial the control plane from a unit test. The live proof
//! is the ignored M10 test at the bottom (T-106), which runs where its
//! variables name a key and a kept state file.
//!
//! Only built with the `ts` feature; `ts_not_built.rs` covers the default
//! build, where `ts` parses and refuses.
#![cfg(feature = "ts")]

use podssh_cli::dispatch::{run, Streams};
use podssh_cli::tree::parse;

fn run_case(argv: &[&str]) -> (i32, String, String) {
    let owned: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    let p = parse(owned);
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let rc = run(&p, &mut Streams { out: &mut out, err: &mut err });
    (rc, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

/// Writes a key file closed to others (mode 0600 on Unix), as the one reader
/// of a secret file asks (T-1081).
fn write_private(path: &std::path::Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// A scratch key file with test-only bytes. Removed by the caller.
fn scratch_key(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("podssh-ts-behave-{name}-{}", std::process::id()));
    write_private(&path, b"tskey-auth-test-not-a-secret");
    path
}

/// `--jsonl` gives the status as one JSON object on one line: the event and
/// the three facts, nothing else, and never a key (T-240).
#[test]
fn the_jsonl_status_is_one_json_object_of_the_three_facts() {
    let facts = podssh_ts::status::StatusFacts {
        nodekey_prefix: "0123abcd".into(),
        tailnet_ip: "100.64.0.7".into(),
        home_region: 900,
    };
    let line = podssh_cli::ts::status_json(&facts);
    assert!(!line.contains('\n'), "{line}");
    let value: serde_json::Value = serde_json::from_str(&line).expect("one JSON object");
    let object = value.as_object().expect("an object");
    assert_eq!(object.len(), 4, "{line}");
    assert_eq!(object["event"], "status");
    assert_eq!(object["nodekey_prefix"], "0123abcd");
    assert_eq!(object["tailnet_ip"], "100.64.0.7");
    assert_eq!(object["home_region"], 900);
}

#[test]
fn ts_without_a_key_file_is_77_naming_the_flag() {
    for argv in [vec!["ts", "--timeout", "30s"], vec!["ts", "-W", "peer:22", "--timeout", "30s"]] {
        let (rc, out, err) = run_case(&argv);
        assert_eq!(rc, 77, "{argv:?}");
        assert!(out.is_empty(), "{argv:?}");
        assert!(err.contains("--ts-auth-key-file"), "{argv:?}: {err}");
    }
}

#[test]
fn ts_with_a_missing_key_file_is_78_naming_the_path() {
    let missing = std::env::temp_dir().join("podssh-ts-behave-no-such-dir-9f3/missing.key");
    let argv = vec![
        "ts".to_string(),
        "--ts-auth-key-file".to_string(),
        missing.to_string_lossy().into_owned(),
        "--timeout".to_string(),
        "30s".to_string(),
    ];
    let owned: Vec<String> = argv;
    let p = parse(owned);
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let rc = run(&p, &mut Streams { out: &mut out, err: &mut err });
    assert_eq!(rc, 78);
    assert!(out.is_empty());
    let text = String::from_utf8(err).unwrap();
    assert!(text.contains("missing.key"), "{text}");
}

/// A key file open to others, or a link, is refused with 78 and a line that
/// names the file (T-1103): the same reader as each other secret file.
#[cfg(unix)]
#[test]
fn ts_refuses_a_key_file_open_to_others_or_a_link_with_78() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("podssh-ts-behave-refused-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let open = dir.join("open.key");
    write_private(&open, b"tskey-auth-test-not-a-secret");
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
    let private = dir.join("private.key");
    write_private(&private, b"tskey-auth-test-not-a-secret");
    let link = dir.join("link.key");
    std::os::unix::fs::symlink(&private, &link).unwrap();
    for (file, name) in [(&open, "open.key"), (&link, "link.key")] {
        let argv = vec![
            "ts".to_string(),
            "--ts-auth-key-file".to_string(),
            file.to_string_lossy().into_owned(),
            "--timeout".to_string(),
            "30s".to_string(),
        ];
        let p = parse(argv);
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let rc = run(&p, &mut Streams { out: &mut out, err: &mut err });
        let text = String::from_utf8(err).unwrap();
        assert_eq!(rc, 78, "{name}: {text}");
        assert!(out.is_empty(), "{name}");
        assert!(text.contains(name), "{name}: {text}");
        assert!(!text.contains("tskey-"), "{name}: {text}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ts_with_an_empty_key_file_is_77() {
    let path = std::env::temp_dir().join(format!("podssh-ts-behave-empty-{}", std::process::id()));
    write_private(&path, b"\n");
    let argv = vec![
        "ts".to_string(),
        "--ts-auth-key-file".to_string(),
        path.to_string_lossy().into_owned(),
        "--timeout".to_string(),
        "30s".to_string(),
    ];
    let p = parse(argv);
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let rc = run(&p, &mut Streams { out: &mut out, err: &mut err });
    std::fs::remove_file(&path).ok();
    assert_eq!(rc, 77);
    assert!(out.is_empty());
}

#[test]
fn ts_host_form_refuses_with_empty_stdout() {
    let (rc, out, err) = run_case(&["ts", "peer", "--timeout", "30s"]);
    assert_eq!(rc, 70);
    assert!(out.is_empty());
    assert!(err.contains("not implemented yet"), "{err}");
}

#[test]
fn ts_without_a_state_file_is_64_naming_the_flag() {
    let key = scratch_key("state");
    let argv = vec![
        "ts".to_string(),
        "--ts-auth-key-file".to_string(),
        key.to_string_lossy().into_owned(),
        "--timeout".to_string(),
        "30s".to_string(),
    ];
    let p = parse(argv);
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let rc = run(&p, &mut Streams { out: &mut out, err: &mut err });
    std::fs::remove_file(&key).ok();
    assert_eq!(rc, 64);
    assert!(out.is_empty());
    let text = String::from_utf8(err).unwrap();
    assert!(text.contains("--ts-state"), "{text}");
}

#[test]
fn ts_with_a_state_parent_that_does_not_exist_is_64() {
    let key = scratch_key("parent");
    let missing = std::env::temp_dir().join("podssh-ts-behave-no-dir-9f3/state.json");
    let argv = vec![
        "ts".to_string(),
        "--ts-auth-key-file".to_string(),
        key.to_string_lossy().into_owned(),
        "--ts-state".to_string(),
        missing.to_string_lossy().into_owned(),
        "--timeout".to_string(),
        "30s".to_string(),
    ];
    let p = parse(argv);
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let rc = run(&p, &mut Streams { out: &mut out, err: &mut err });
    std::fs::remove_file(&key).ok();
    assert_eq!(rc, 64);
    assert!(out.is_empty());
    let text = String::from_utf8(err).unwrap();
    assert!(text.contains("does not exist"), "{text}");
}

#[test]
fn ts_with_a_bad_proxy_is_64() {
    let key = scratch_key("proxy");
    let argv = vec![
        "ts".to_string(),
        "--ts-auth-key-file".to_string(),
        key.to_string_lossy().into_owned(),
        "--ts-state".to_string(),
        "s.json".to_string(),
        "--ts-proxy".to_string(),
        "socks4://proxy.example:1080".to_string(), // SOCKS5 is taken since T-281; SOCKS4 is not
        "--timeout".to_string(),
        "30s".to_string(),
    ];
    let p = parse(argv);
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let rc = run(&p, &mut Streams { out: &mut out, err: &mut err });
    std::fs::remove_file(&key).ok();
    assert_eq!(rc, 64);
    assert!(out.is_empty());
    let text = String::from_utf8(err).unwrap();
    assert!(text.contains("--ts-proxy"), "{text}");
}

#[test]
fn ts_with_a_bad_wait_is_64_naming_the_ts_flag() {
    let key = scratch_key("wait");
    let argv = vec![
        "ts".to_string(),
        "--ts-auth-key-file".to_string(),
        key.to_string_lossy().into_owned(),
        "--ts-state".to_string(),
        "s.json".to_string(),
        "--ts-wait-allowlist".to_string(),
        "30x".to_string(),
        "--timeout".to_string(),
        "30s".to_string(),
    ];
    let p = parse(argv);
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let rc = run(&p, &mut Streams { out: &mut out, err: &mut err });
    std::fs::remove_file(&key).ok();
    assert_eq!(rc, 64);
    assert!(out.is_empty());
    let text = String::from_utf8(err).unwrap();
    assert!(text.contains("--ts-wait-allowlist"), "{text}");
}

#[test]
fn ts_tun_and_socks_modes_are_78_capability() {
    for mode in ["tun", "socks"] {
        let (rc, out, err) = run_case(&["ts", "--ts-mode", mode, "--timeout", "30s"]);
        assert_eq!(rc, 78, "{mode}");
        assert!(out.is_empty(), "{mode}");
        assert!(err.contains(mode), "{mode}: {err}");
    }
}

#[test]
fn ts_without_timeout_in_a_pipe_is_usage_64() {
    let (rc, out, err) = run_case(&["ts", "-W", "peer:22"]);
    assert_eq!(rc, 64);
    assert!(out.is_empty());
    assert!(err.contains("--timeout"), "{err}");
}

/// The live status (M10, T-106): a real node prints its one status line.
///
/// Ignored: it needs a tailnet's auth key, which a test never holds in the
/// repository. Its paths come from variables that only this test reads:
/// `PODSSH_TS_LIVE_KEY_FILE`, the key's file, which goes to podssh by its
/// path alone; `PODSSH_TS_LIVE_STATE`, a state file that stays across runs,
/// so that the node key, and its entry in a relay's allowlist, stay too;
/// and, where they are set, `PODSSH_TS_LIVE_RELAY` (`HOST[:PORT]`, a DERP
/// server that admits the key, such as `podssh relay serve --derp-keys`)
/// and `PODSSH_TS_LIVE_CONTROL_URL`. With no key or no state file named, it
/// says that it did not run. The operator's relay refuses a key that is not
/// in its allowlist with `1008 "not authorized"` (77): the relay working,
/// not the node.
#[test]
#[ignore = "M10 (T-106): live; needs a tailnet's key and a kept state file, named by PODSSH_TS_LIVE_KEY_FILE and PODSSH_TS_LIVE_STATE"]
fn ts_live_status_prints_the_node_line() {
    let named = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let (Some(key), Some(state)) = (named("PODSSH_TS_LIVE_KEY_FILE"), named("PODSSH_TS_LIVE_STATE")) else {
        eprintln!("ts_live_status: did not run: PODSSH_TS_LIVE_KEY_FILE and PODSSH_TS_LIVE_STATE name no files");
        return;
    };
    let (relay, control) = (named("PODSSH_TS_LIVE_RELAY"), named("PODSSH_TS_LIVE_CONTROL_URL"));
    let mut argv = vec!["ts", "--ts-mode", "relay", "--ts-auth-key-file", key.as_str(), "--ts-state", state.as_str()];
    argv.extend(["--timeout", "120s"]);
    if let Some(relay) = relay.as_deref() {
        argv.extend(["--ts-relay", relay]);
    }
    if let Some(url) = control.as_deref() {
        argv.extend(["--ts-control-url", url]);
    }
    // The state file stays: a new one is a new node key, and a new device.
    let (rc, out, err) = run_case(&argv);
    assert_eq!(rc, 0, "{err}");
    assert!(out.starts_with("node "), "{out}");
    assert!(std::path::Path::new(&state).exists(), "the state file stays");
}

/// `PODSSH_TIMEOUT` passes the gate of `ts` (GitHub #12): with it, `ts` stops
/// at the missing key file (77); without it, the gate refuses (64); a bad
/// value is 78. The binary runs, so the variable reaches only its process.
#[test]
fn podssh_timeout_passes_the_gate() {
    let run = |value: Option<&str>| {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.arg("ts").env("PODSSH_OFFLINE", "1").env_remove("PODSSH_TIMEOUT");
        if let Some(v) = value {
            cmd.env("PODSSH_TIMEOUT", v);
        }
        cmd.stdin(std::process::Stdio::null()).output().expect("podssh runs").status.code()
    };
    assert_eq!(run(Some("30s")), Some(77), "the variable passes the gate");
    assert_eq!(run(None), Some(64), "no flag and no variable, with no terminal");
    assert_eq!(run(Some("30x")), Some(78), "a bad variable");
}
