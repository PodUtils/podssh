//! The tests of `serve_node`: each row of `podssh node` that serve takes
//! reaches the node's arguments, is named when it is given without NAME,
//! and goes into a unit as words that read back the same; the token's file
//! is refused when others can read it or it is a link.

use super::*;
use crate::exit_codes::EXIT_USAGE;
use crate::flags::{FlagRow, FROM_NODE, SERVE_FLAGS};
use crate::tree::Parsed;

/// serve's row of `long`, which its table must have.
fn row_of(long: &str) -> &'static FlagRow {
    SERVE_FLAGS.iter().find(|row| row.long == long).unwrap_or_else(|| panic!("serve has no row --{long}"))
}

/// `--LONG`, and a value where the row takes one.
fn typed(long: &str) -> Vec<String> {
    match row_of(long).arg {
        Some(_) => vec![format!("--{long}"), format!("/v/{long}")],
        None => vec![format!("--{long}")],
    }
}

/// serve's arguments of `argv`, after `serve`.
fn parsed(argv: &[String]) -> ServeArgs {
    let words = std::iter::once("serve".to_string()).chain(argv.iter().cloned());
    match crate::tree::parse(words) {
        Parsed::Serve(args) => *args,
        _ => panic!("not serve's arguments: {argv:?}"),
    }
}

/// Each row that serve takes is the row of node's table itself, and the
/// token's is funnel's: one table, so the help, the parser and the manual
/// say each one as the other command does.
#[test]
fn serve_takes_node_s_rows_and_funnel_s_token_as_they_are() {
    for long in FROM_NODE {
        let ours = row_of(long);
        let node = crate::flags::NODE_FLAGS.iter().find(|row| row.long == *long).expect("node's row");
        assert_eq!((ours.arg, ours.help, ours.kind), (node.arg, node.help, node.kind), "--{long}");
    }
    let token = row_of("tunnel-token-file");
    assert_eq!(token.help, crate::flags::TUNNEL_TOKEN_FILE.help);
    let mut seen = std::collections::BTreeSet::new();
    for row in SERVE_FLAGS {
        assert!(seen.insert(row.long), "--{} twice in serve's table", row.long);
    }
}

/// Each flag alone reaches the node's arguments, and is the one that a
/// refusal without NAME names.
#[test]
fn each_node_flag_of_serve_reaches_the_node_and_is_named_without_name() {
    let mut longs: Vec<&str> = FROM_NODE.to_vec();
    longs.push("tunnel-token-file");
    for long in longs {
        let mut argv = vec!["lab".to_string()];
        argv.extend(typed(long));
        let args = parsed(&argv);
        assert!(args.refused.is_empty(), "--{long}: {:?}", args.refused);
        let flag = format!("--{long}");
        assert_eq!(args.node.given(), Some(flag.as_str()), "--{long} reached no field");
        assert!(check(&args).is_ok(), "--{long} with NAME");
        let node = node_of(&args, "lab");
        assert_eq!(node.name.as_deref(), Some("lab"));
        assert_ne!(NodeArgs { name: None, ..node }, NodeArgs::default(), "--{long} did not reach the node");

        let mut alone = vec!["--stdio".to_string()];
        alone.extend(typed(long));
        let refusal = check(&parsed(&alone)).expect_err("a node's flag with --stdio");
        assert_eq!(refusal.code, EXIT_USAGE, "--{long}");
        assert!(refusal.message.starts_with(&format!("{flag} is a flag of the node of serve NAME")), "{refusal:?}");
    }
}

/// The token's tunnel is the quick tunnel's road, and the net's flags of
/// serve are the node's too.
#[test]
fn the_token_asks_the_tunnel_s_road_and_the_net_s_flags_reach_the_node() {
    let argv = ["lab", "--tunnel-token-file", "/t", "--net-url", "https://n.example/", "--net-ttl", "300"];
    let args = parsed(&argv.map(String::from));
    let node = node_of(&args, "lab");
    assert!(node.quick_tunnel, "{node:?}");
    assert_eq!(node.net_url.as_deref(), Some("https://n.example/"));
    assert_eq!(node.net_ttl.as_deref(), Some("300"));
}

/// The words of a unit read back as the same flags: each file by the path
/// that `absolute` gives, each value as it is; `--ask` is refused.
#[test]
fn the_words_of_a_unit_read_back_as_the_same_flags() {
    let mut argv = vec!["lab".to_string()];
    argv.extend(typed("tunnel-token-file"));
    for long in FROM_NODE.iter().filter(|long| **long != "ask") {
        argv.extend(typed(long));
    }
    // A repeated --access-host keeps each.
    argv.extend(["--access-host".to_string(), "second.example".to_string()]);
    let first = parsed(&argv);
    let same = |_: &str, value: &str| -> Result<String, Refusal> { Ok(value.to_string()) };
    let unit = words(&first.node, &same).expect("the words");
    let again = parsed(&std::iter::once("lab".to_string()).chain(unit).collect::<Vec<_>>());
    assert_eq!(again.node, first.node);
    let asked = parsed(&["lab".to_string(), "--ask".to_string()]);
    let refusal = words(&asked.node, &same).expect_err("--ask in a unit");
    assert_eq!(refusal.code, EXIT_USAGE);
}

/// The token's file: one that others can read, and a link, are refused
/// (78) before anything else is read, and the line names the flag.
#[cfg(unix)]
#[test]
fn a_token_file_that_others_can_read_or_a_link_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("podssh-serve-node-token-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let open = dir.join("open");
    std::fs::write(&open, "not a token\n").unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
    let private = dir.join("private");
    std::fs::write(&private, "not a token\n").unwrap();
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o600)).unwrap();
    let link = dir.join("link");
    std::os::unix::fs::symlink(&private, &link).unwrap();
    for file in [&open, &link] {
        let argv = ["lab".to_string(), "--tunnel-token-file".to_string(), file.display().to_string()];
        let refusal = before_key(&parsed(&argv), "lab").expect_err("refused");
        assert_eq!(refusal.code, crate::secret_file::EXIT, "{refusal:?}");
        assert!(refusal.message.starts_with("--tunnel-token-file"), "{refusal:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A tunnel of Cloudflare's goes beside `--derp` (T-1075), so no check of
/// the start refuses the two; beside `--iroh` it is refused (64) by the
/// check of the words, before any line of the start (T-1127).
#[test]
fn a_tunnel_goes_beside_derp_and_is_refused_beside_iroh() {
    let beside = check(&parsed(&["lab", "--derp", "--quick-tunnel"].map(String::from)));
    assert!(beside.is_ok(), "{beside:?}");
    for argv in [["lab", "--iroh", "--quick-tunnel"], ["lab", "--iroh", "--tunnel-token-file=/none"]] {
        let refusal = check(&parsed(&argv.map(String::from))).expect_err("refused");
        assert_eq!(refusal.code, EXIT_USAGE, "{refusal:?}");
        assert!(refusal.message.starts_with("--iroh and a tunnel of Cloudflare's"), "{refusal:?}");
    }
}

/// Each refusal of serve NAME's words is 64 from [`check`], which `run`
/// makes before the helper, the drop and the probe of systemd say a line
/// (T-1127): NAME that is no label, and two flags that cannot go together.
#[test]
fn each_refusal_of_name_s_words_comes_from_the_check_of_the_start() {
    let long = "a".repeat(129);
    for (argv, says) in [
        (vec![long.as_str()], "it has 129 characters, 128 at most"),
        (vec!["lab", "--iroh", "--quick-tunnel"], "--iroh and a tunnel of Cloudflare's"),
        (vec!["lab", "--revoked", "/none", "--no-e2e"], "--revoked names grants"),
    ] {
        let argv: Vec<String> = argv.into_iter().map(String::from).collect();
        let refusal = check(&parsed(&argv)).expect_err("refused");
        assert_eq!(refusal.code, EXIT_USAGE, "{argv:?}: {refusal:?}");
        assert!(refusal.message.contains(says), "{argv:?}: {refusal:?}");
    }
}

/// One rule for the words of serve's refusal of a key that no line lists
/// (T-1220): a node whose door took the client's podssh key says that this
/// key is no login, and names each keys file where the SSH key goes; a
/// serve with no node, a gateway and a node of --no-e2e add nothing.
#[test]
fn a_node_s_refusal_of_an_unlisted_key_says_that_its_door_s_key_is_no_login() {
    let words = |argv: &[&str]| parsed(&argv.iter().map(|w| w.to_string()).collect::<Vec<_>>());
    let home = [(std::path::PathBuf::from("/h/.ssh/authorized_keys"), false)];
    let two = [(std::path::PathBuf::from("/k/a"), true), (std::path::PathBuf::from("/k/b"), true)];
    let none: [(std::path::PathBuf, bool); 0] = [];
    // (serve's arguments, the key files and whether each is there, the words of the hint)
    type Case<'a> = (ServeArgs, &'a [(std::path::PathBuf, bool)], Option<&'a str>);
    let table: Vec<Case> = vec![
        (words(&["lab"]), &home[..], Some("an SSH key that /h/.ssh/authorized_keys lists")),
        (words(&["lab"]), &two[..], Some("an SSH key that /k/a or /k/b lists")),
        (words(&["lab"]), &none[..], Some("an SSH key that a --authorized-key of this serve lists")),
        (words(&["lab", "--no-e2e"]), &home[..], None),
        (words(&["--stdio"]), &home[..], None),
        (ServeArgs { gateway: Some("/r".into()), ..words(&["lab"]) }, &home[..], None),
    ];
    for (args, files, want) in table {
        let hint = unlisted_hint(&args, files);
        match (hint.as_deref(), want) {
            (Some(line), Some(want)) => {
                assert!(line.contains(want), "{line}");
                assert!(line.contains("by its podssh key") && line.contains("member of the net"), "{line}");
                assert!(!line.contains('\n'), "one line: {line}");
            }
            (None, None) => {}
            (got, want) => panic!("{:?}: got {got:?}, want {want:?}", args.name),
        }
    }
}
