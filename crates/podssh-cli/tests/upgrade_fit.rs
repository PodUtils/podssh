//! The answer of this binary to a node that would hand its sessions over
//! (T-1412): it takes them only where a start with the node's variables
//! would open the node's door. A plain `--version` reads no file.

use std::path::Path;
use std::process::Command;

const WORD: &str = "podssh-handover ";

/// The variables of the node, and the words of a refusal; none: it is taken.
type Row<'a> = (&'a [(&'a str, &'a Path)], &'a [&'a str]);

/// `--version` in a home of the test's, with `vars`: the code and stdout.
fn version(home: &Path, vars: &[(&str, &Path)], probe: bool) -> (Option<i32>, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.arg("--version");
    for name in ["PODSSH_SETTINGS", "PODSSH_NET", "PODSSH_HANDOVER"] {
        cmd.env_remove(name);
    }
    for name in ["HOME", "USERPROFILE", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "APPDATA", "LOCALAPPDATA"] {
        cmd.env(name, home);
    }
    cmd.env("PODSSH_CACHE_DIR", home.join("cache")).envs(vars.iter().copied());
    if probe {
        cmd.env("PODSSH_HANDOVER", "probe");
    }
    let out = cmd.output().unwrap();
    (out.status.code(), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn a_binary_takes_a_node_only_where_its_door_would_open() {
    let home = std::env::temp_dir().join(format!("podssh-fit-{}", std::process::id()));
    podssh_relay::cache::private_dir(&home).unwrap();
    podssh_relay::cache::private_dir(&home.join("cache")).unwrap();
    let (gone, good, wrong, half) = (home.join("gone"), home.join("good"), home.join("wrong"), home.join("half"));
    for (path, text) in [(&good, "# none\n"), (&wrong, "NoSuchWord 1\n"), (&half, "NetUrl https://a.example/l\n")] {
        std::fs::write(path, text).unwrap();
    }
    #[rustfmt::skip]
    let rows: [Row<'_>; 7] = [
        (&[], &[]),
        (&[("PODSSH_SETTINGS", &good)], &[]),
        (&[("PODSSH_SETTINGS", &gone)], &["settings", "gone"]),
        (&[("PODSSH_SETTINGS", &wrong)], &["settings", "wrong"]),
        (&[("PODSSH_SETTINGS", &half)], &["NetUrl", "NetOwner"]),
        (&[("PODSSH_NET", &gone)], &["PODSSH_NET", "gone"]),
        (&[("PODSSH_NET", &wrong)], &["net's document", "wrong"]),
    ];
    for (vars, words) in rows {
        let (code, plain) = version(&home, vars, false);
        assert_eq!((code, plain.lines().count()), (Some(0), 1), "{vars:?}: {plain}");
        let (code, said) = version(&home, vars, true);
        assert_eq!(code, Some(0), "{vars:?}: {said}");
        let first = said.lines().next().unwrap_or_default();
        assert!(first.starts_with(plain.trim()), "{vars:?}: {said}");
        assert_eq!(said.contains(WORD), words.is_empty(), "{vars:?}: {said}");
        if !words.is_empty() {
            let all = words.iter().chain(&["podssh update --rollback"]).all(|word| first.contains(word));
            assert!(all, "{vars:?}: {said}");
        }
    }
    std::fs::remove_dir_all(&home).unwrap();
}

/// The flags of the node that asks are read from its own words, where the
/// system shows them: here a shell stands in for the node.
#[cfg(target_os = "linux")]
#[test]
fn the_flags_of_the_node_that_asks_count() {
    let home = std::env::temp_dir().join(format!("podssh-fit-flags-{}", std::process::id()));
    podssh_relay::cache::private_dir(&home).unwrap();
    let half = home.join("half");
    std::fs::write(&half, "NetUrl https://a.example/l\n").unwrap();
    let asked = |settings: &Path, words: &[&str]| {
        let out = Command::new("sh")
            .args(["-c", "\"$0\" --version; exit $?", env!("CARGO_BIN_EXE_podssh")])
            .args(words)
            .env("HOME", &home)
            .env("PODSSH_CACHE_DIR", home.join("cache"))
            .env("PODSSH_NET", home.join("gone.doc"))
            .env("PODSSH_SETTINGS", settings)
            .env("PODSSH_HANDOVER", "probe")
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    let none = Path::new("none");
    let url = ["--net-url", "https://a.example/l", "--net-owner", "K"];
    assert!(asked(&half, &[]).contains("no NetOwner"));
    assert!(asked(&half, &url[2..]).contains(WORD), "the owner is a flag, and the first fetch makes the file");
    assert!(asked(none, &[]).contains("no such file"));
    assert!(asked(none, &url).contains(WORD));
    std::fs::remove_dir_all(&home).unwrap();
}
