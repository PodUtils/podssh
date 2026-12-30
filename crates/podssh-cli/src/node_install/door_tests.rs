//! What a service finds of the files that its door is read from (T-1412):
//! a system unit lets each one through, and the settings that name the net
//! are the service's own.

use std::path::PathBuf;

use super::door::{others_settings, pinned_settings};
use super::system_tests::alice;
#[cfg(unix)]
use super::system_tests::node;
#[cfg(unix)]
use super::system_text::unit;
use crate::exitmap::sysexits::EX_CONFIG;
use crate::settings::{Defaults, Value};

/// Each file that a flag or a variable names is let through to the node: one
/// that it reads by a bind that it cannot write, the net's document and the
/// file of pairs, which it replaces, by one that it can (T-1412).
#[cfg(unix)]
#[test]
fn a_system_unit_lets_each_file_of_the_node_through() {
    let read = |dir: &str| format!("BindReadOnlyPaths=-{dir}");
    let made = |dir: &str| format!("BindPaths=-{dir}");
    for (words, dir, writes) in [
        (["--revoked", "/home/alice/lists/revoked"], "/home/alice/lists", false),
        (["--frp", "/home/alice/frp/file"], "/home/alice/frp", false),
        (["--mint", "net,keys:/home/alice/mint/keys"], "/home/alice/mint", false),
        (["--pairs", "/home/alice/pairs/file"], "/home/alice/pairs", true),
    ] {
        let text = unit(&node(&words), &alice()).expect("a unit");
        let line = if writes { made(dir) } else { read(dir) };
        assert!(text.lines().any(|l| l == line), "{words:?}: {line}: {text}");
    }
    let mut spec = node(&["--mint", "keys:https://a.example/home/list"]);
    let vars = "PODSSH_NET=/home/alice/nets/net.doc\nPODSSH_SETTINGS=/srv/x/settings\nPODSSH_FRP=/home/alice/f/frp\n";
    spec.named = super::env::files_of(vars);
    let text = unit(&spec, &alice()).expect("a unit");
    for line in [made("/home/alice/nets"), read("/home/alice/f")] {
        assert!(text.lines().any(|l| l == line), "{line}: {text}");
    }
    assert!(!text.contains("/srv/x"), "a directory that no line hides: {text}");
    // A path that a unit's list cannot hold is refused, never left out.
    spec.named = super::env::files_of("PODSSH_NET=/home/alice/my nets/net.doc\n");
    let refusal = unit(&spec, &alice()).expect_err("a blank");
    assert!(refusal.code == EX_CONFIG && refusal.message.contains("PODSSH_NET"), "{}", refusal.message);
}

/// The settings of the shell that installs a system unit are not its
/// user's: said, and refused when they name the node's net.
#[test]
fn the_settings_of_another_user_are_said_and_a_net_in_them_is_refused() {
    let value = Value { text: "https://net.example/doc".into(), at: "s:1".into() };
    let at = |path: &str, net: bool| Defaults {
        path: Some(PathBuf::from(path)),
        net_url: net.then(|| value.clone()),
        ..Defaults::default()
    };
    let (root, beside) = ("/root/.config/podssh/settings", "/usr/local/bin/podssh.settings");
    let mine = alice().config_dir().join("settings").display().to_string();
    let note = others_settings(&at(root, false), &alice(), false, false).expect("said").expect("a note");
    assert!(note.contains(root) && note.contains("alice"), "{note}");
    let refusal = others_settings(&at(root, true), &alice(), false, false).expect("said").expect_err("a net");
    assert!(refusal.code == EX_CONFIG && refusal.message.contains("--net-url"), "{}", refusal.message);
    assert!(matches!(others_settings(&at(root, true), &alice(), false, true), Some(Ok(_))), "a flag names the net");
    assert!(others_settings(&at(root, true), &alice(), true, false).is_none(), "the variable is carried");
    for path in [beside, &mine] {
        assert!(others_settings(&at(path, true), &alice(), false, false).is_none(), "{path}");
    }
    assert!(others_settings(&Defaults::default(), &alice(), false, false).is_none());
    // A user's service reads the settings that name its net, and no other.
    assert_eq!(pinned_settings(&at(root, true), false, false), Some(PathBuf::from(root)));
    for (net, by_flag, given) in [(false, false, false), (true, true, false), (true, false, true)] {
        assert_eq!(pinned_settings(&at(root, net), by_flag, given), None);
    }
}

/// The net's document is replaced in a directory of the user's, and only
/// read elsewhere: no line opens a directory of the system for it.
#[cfg(unix)]
#[test]
fn a_net_in_a_directory_of_another_user_is_only_read() {
    use super::door::owns;
    use std::os::unix::fs::MetadataExt;
    let dir = std::env::temp_dir().join(format!("podssh-door-owner-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut mine = alice();
    mine.uid = std::fs::metadata(&dir).unwrap().uid();
    assert!(owns(&mine, &dir));
    mine.uid += 1;
    assert!(!owns(&mine, &dir));
    std::fs::remove_dir_all(&dir).unwrap();
    let mut spec = node(&[]);
    spec.named = super::env::files_of("PODSSH_NET=/etc/net.doc\n");
    let text = unit(&spec, &alice()).expect("a unit");
    assert!(!text.lines().any(|l| l.contains("Paths=") && l.ends_with("/etc")), "{text}");
}

/// A system unit of a node with no --allow says its door in a note.
#[test]
fn a_system_unit_with_no_allowlist_says_its_door() {
    use super::door::check;
    let target = super::Target::System(alice());
    let run = |args: crate::node::NodeArgs| {
        let mut notes = Vec::new();
        check(&args, "lab", false, &target, &mut notes).map(|()| notes.join("; "))
    };
    let pair = crate::node::NodeArgs::default();
    let said = run(pair.clone()).unwrap();
    assert!(said.contains("connect token may come in"), "{said}");
    let allow = crate::node::NodeArgs { allow: Some("/k".into()), ..pair.clone() };
    assert_eq!(run(allow).unwrap(), "");
    assert_eq!(run(crate::node::NodeArgs { derp: true, ..pair }).unwrap_err().code, 64);
}
