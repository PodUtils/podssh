use super::*;
use crate::mux::home::tests::scratch;

const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ";

pub(in crate::mux::home) fn test_key() -> &'static str {
    KEY
}

fn machine(name: &str, aliases: &[&str]) -> Machine {
    Machine {
        revision: 0,
        name: name.into(),
        aliases: aliases.iter().map(|a| a.to_string()).collect(),
        args: vec!["u@h".into()],
        fallbacks: Vec::new(),
        host_key: KEY.into(),
        settings: Settings::default(),
        other: Other::new(),
    }
}

#[test]
fn names_are_free_text_of_one_line() {
    for good in ["a", "box 1", "b\u{f6}x", &"\u{f6}".repeat(64), "a:b/c"] {
        assert!(check_name(good).is_ok(), "{good:?}");
    }
    for bad in ["", &"x".repeat(65), "a\nb", " a", "a ", "-a"] {
        assert_eq!(check_name(bad).unwrap_err().exit, 64, "{bad:?}");
    }
    for (fold, a, b, same) in
        [(true, "Box", "bOX", true), (false, "Box", "bOX", false), (true, "\u{d6}l", "\u{f6}L", true)]
    {
        assert_eq!(same_with(fold, a, b), same, "{fold} {a} {b}");
    }
}

/// A file that cannot be read is named, and stays byte for byte as it was,
/// whatever is asked of the home.
#[test]
fn a_damaged_file_is_named_and_never_written_over() {
    let dir = scratch("damaged");
    let home = Home::open(&dir, true).unwrap();
    for text in
        ["", "{", "[]", "{\"machines\":[]}", "{\"schema\":2}", "{\"schema\":1,\"machines\":[{}]}", "{\"schema\":1} x"]
    {
        std::fs::write(home.registry(), text).unwrap();
        let mut called = false;
        let fail = Registry::change(&home, |_| {
            called = true;
            Ok(())
        })
        .unwrap_err();
        assert_eq!((fail.code, fail.exit, called), ("config_bad", 78, false), "{text:?}");
        assert!(fail.text.contains("registry.json"), "{}", fail.text);
        assert_eq!(std::fs::read_to_string(home.registry()).unwrap(), text);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a newer podssh wrote beside is still there after a change; an error
/// of a change writes nothing.
#[test]
fn a_change_keeps_what_it_does_not_know() {
    let dir = scratch("keeps");
    let home = Home::open(&dir, true).unwrap();
    let text = format!(
        "{{\"schema\":1,\"new\":7,\"machines\":[{{\"name\":\"a\",\"args\":[\"h\"],\"host_key\":\"{KEY}\",\"later\":[1],\
         \"settings\":{{\"spares\":1,\"more\":true}}}}]}}"
    );
    std::fs::write(home.registry(), text).unwrap();
    Registry::change(&home, |r| {
        r.machines.push(machine("b", &[]));
        Ok(())
    })
    .unwrap();
    let written = std::fs::read_to_string(home.registry()).unwrap();
    let value: Value = serde_json::from_str(&written).unwrap();
    assert_eq!((&value["new"], &value["machines"][0]["later"][0]), (&7.into(), &1.into()));
    assert_eq!(value["machines"][0]["settings"]["more"], true);
    assert_eq!(value["machines"][0]["settings"]["silent_limit_s"], 600);
    let failed = Registry::change(&home, |r| {
        r.machines.clear();
        Err::<(), _>(Fail::usage("no"))
    });
    assert!(failed.is_err());
    assert_eq!(std::fs::read_to_string(home.registry()).unwrap(), written);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Many writers and readers at once: each change is there at the end, and
/// no reader ever sees half a file.
#[test]
fn changes_at_once_lose_nothing() {
    let dir = scratch("at-once");
    let home = Home::open(&dir, true).unwrap();
    let writers: Vec<_> = (0..8)
        .map(|w| {
            let home = home.clone();
            std::thread::spawn(move || {
                for n in 0..10 {
                    Registry::change(&home, |r| {
                        r.machines.push(machine(&format!("m{w}-{n}"), &[]));
                        Ok(())
                    })
                    .unwrap();
                    Registry::load(&home).unwrap();
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap();
    }
    assert_eq!(Registry::load(&home).unwrap().machines.len(), 80);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_name_or_an_alias_belongs_to_one_machine() {
    let registry = Registry { machines: vec![machine("a", &["x"]), machine("x2", &[])], ..Registry::default() };
    assert_eq!(registry.find("x").unwrap().name, "a");
    assert_eq!(registry.at("x2").unwrap(), 1);
    assert_eq!(registry.at("nobody").unwrap_err().code, "no_such_machine");
    for (names, but, free) in [
        (&["b"][..], None, true),
        (&["a"], None, false),
        (&["x"], None, false),
        (&["x"], Some(0), true),
        (&["b", "b"], None, false),
        (&["b", "x2"], Some(0), false),
    ] {
        assert_eq!(registry.check_free(names, but).is_ok(), free, "{names:?} {but:?}");
    }
}

#[test]
fn a_pin_is_a_whole_public_key() {
    assert_eq!(check_key(&format!(" {KEY}  a comment")).unwrap(), KEY);
    assert!(machine("a", &[]).fingerprint().unwrap().starts_with("SHA256:"));
    for bad in ["", "ssh-ed25519", "ssh-ed25519 AAAA", "SHA256:abc", "none"] {
        assert_eq!(check_key(bad).unwrap_err().exit, 78, "{bad:?}");
    }
}

/// The value is that of the form in `docs/cli.md`, made by another program:
/// no later podssh may give another one for the same machine.
#[test]
fn the_hash_of_a_machine_stays_over_versions() {
    let kept = serde_json::json!({"name": "box \"é\"", "aliases": ["b/1"], "args": ["-p", "22", "u@h"], "host_key": "k v",
        "fallbacks": [["u@h\u{1}"]], "settings": {"silent_limit_s": 9, "a_later_one": 1}});
    let machine: Machine = serde_json::from_value(kept).unwrap();
    let with = |idle_limit_s, valid_until| {
        let settings = Settings { idle_limit_s, valid_until, ..machine.settings.clone() };
        Machine { settings, ..machine.clone() }.settings_hash()
    };
    assert_eq!(with(300, Some(7)), "17f8dc5615856cf06a14c2de012713a4d03bbc8c2a3452a1fc22208fb451a895");
    assert_eq!(with(0, Some(7)), "3dbf288971efba3d549d59f8066b2784a9b61b1b0f8040e6f522dbca1f58d2b2");
    assert_eq!(machine.settings_hash(), "685896cf8d320fd9bc950e71e57c146bf2ff051a55768dd9a9b09173666f826a");
}
