//! A bad word in a road's variable is a configuration error (78) before any
//! connection, on each command that reaches a relay, as `PODSSH_ECH`'s is
//! (T-1260). Nothing connects: the run is offline and the target is a name
//! that no one answers.

use std::process::{Command, Stdio};

/// `podssh ARGS` with `name=value` set, offline: its exit code and stderr.
fn podssh(args: &[&str], name: &str, value: &str) -> (i32, String) {
    let home = std::env::temp_dir().join(format!("podssh-roadvars-{:016x}", rand::random::<u64>()));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.args(args).env("HOME", &home).env("XDG_CACHE_HOME", home.join("cache")).env("PODSSH_OFFLINE", "1");
    for gone in ["PODSSH_RELAY", "PODSSH_SETTINGS", "https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
        cmd.env_remove(gone);
    }
    cmd.env(name, value);
    let out = cmd.stdin(Stdio::null()).output().expect("podssh runs");
    let _ = std::fs::remove_dir_all(&home);
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_bad_word_of_a_road_variable_is_78_on_each_command_before_any_dial() {
    let commands: [&[&str]; 3] = [
        &["ssh", "user@unreachable.invalid", "true"],
        &["proxy", "unreachable.invalid", "22"],
        &["each", "unreachable.invalid", "--", "true"],
    ];
    for (variable, word) in
        [("PODSSH_HTTP_ROAD", "bogus-secret"), ("PODSSH_RELAY_LAYER", "bogus-secret"), ("PODSSH_ECH", "bogus-secret")]
    {
        for args in commands {
            let (code, err) = podssh(args, variable, word);
            assert_eq!(code, 78, "{variable} on {args:?}: {err}");
            assert!(err.contains(variable), "{variable} on {args:?} names itself: {err}");
            // PODSSH_ECH's own line is another module's; the roads' do not echo.
            assert!(variable == "PODSSH_ECH" || !err.contains(word), "{variable} on {args:?} echoes the word: {err}");
        }
    }
}

#[test]
fn a_good_word_is_not_a_configuration_error() {
    for (variable, word) in [("PODSSH_HTTP_ROAD", "split"), ("PODSSH_HTTP_ROAD", "no"), ("PODSSH_RELAY_LAYER", "no")] {
        let (code, err) = podssh(&["proxy", "unreachable.invalid", "22"], variable, word);
        assert_ne!(code, 78, "{variable}={word}: {err}");
    }
}
