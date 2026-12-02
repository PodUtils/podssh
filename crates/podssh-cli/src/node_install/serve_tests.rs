//! The units of `podssh serve NAME --install` (T-1076), on each form that
//! `pod-unit` renders, from one table: each runs serve NAME with its flags
//! and `--env-file`, names its file of variables, and holds no token; a
//! system unit names USER's runtime directory by the number, never by a
//! specifier of systemd; T-1074's `--privsep` goes in only when given.

use std::path::{Path, PathBuf};

use super::env::SECRET;
use super::system::Account;
use super::system_text::{env_path, runtime_dir, unit as system_unit};
use super::text::{cron_lines, plist, task_xml, unit};
use super::{serve, Kind};
use crate::serve::ServeArgs;

fn alice() -> Account {
    Account {
        user: "alice".into(),
        uid: 1000,
        gid: 1000,
        home: PathBuf::from("/home/alice"),
        shell: Some("/bin/bash".into()),
    }
}

fn args(privsep: Option<&str>) -> ServeArgs {
    ServeArgs {
        name: Some("lab".into()),
        authorized_keys: vec!["/home/alice/.ssh/keys".into()],
        privsep: privsep.map(str::to_string),
        ..Default::default()
    }
}

#[test]
fn each_form_of_a_unit_of_serve_runs_serve_name_with_its_file_of_variables() {
    let user_env = PathBuf::from("/home/alice/.cache/podssh/serve-lab.env");
    let system_env = env_path(Kind::Serve, "lab");
    let user = serve::spec(&args(Some("auto")), "lab", user_env.clone()).expect("a spec");
    let system = serve::spec(&args(Some("auto")), "lab", system_env.clone()).expect("a spec");
    let forms: Vec<(&str, String, &Path)> = vec![
        ("a user unit of systemd", unit(&user).expect("a unit"), &user_env),
        ("a system unit of systemd", system_unit(&system, &alice()).expect("a unit"), &system_env),
        ("the crontab", cron_lines(&user).expect("lines").join("\n"), &user_env),
        (
            "a LaunchAgent",
            plist(&user, "dev.podssh.serve.lab", Path::new("/c/serve-lab.log")).expect("a plist"),
            &user_env,
        ),
        ("a task of Windows", task_xml(&user, "HOST\\alice").expect("a task"), &user_env),
    ];
    for (form, text, env) in forms {
        for word in ["serve", "lab", "--authorized-keys", "/home/alice/.ssh/keys", "--privsep", "--env-file"] {
            assert!(text.contains(word), "{form}: {word}: {text}");
        }
        assert!(text.contains(&env.display().to_string()), "{form}: {text}");
        for secret in SECRET {
            assert!(!text.contains(secret), "{form}: {secret}: {text}");
        }
    }
    assert_eq!(system_env, PathBuf::from("/var/lib/podssh-serve-lab/serve-lab.env"));
}

#[test]
fn a_system_unit_of_serve_names_the_runtime_directory_by_the_number() {
    let spec = serve::spec(&args(None), "lab", env_path(Kind::Serve, "lab")).expect("a spec");
    let text = system_unit(&spec, &alice()).expect("a unit");
    assert_eq!(runtime_dir(1000), "/run/user/1000");
    let line = "Environment=\"XDG_RUNTIME_DIR=/run/user/1000\"";
    assert!(text.lines().any(|l| l == line), "{line}: {text}");
    assert!(!text.contains("%U") && !text.contains("%u"), "{text}");
    assert!(text.lines().any(|l| l == "User=alice"), "{text}");
    assert!(!text.contains("--privsep"), "the flag goes in only when given: {text}");
    // A user unit names none: its own manager gives the runtime directory.
    let user = unit(&spec).expect("a user unit");
    assert!(!user.contains("XDG_RUNTIME_DIR"), "a user unit takes its manager's own: {user}");
}
