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
            plist(&user, "dev.pod-agent.serve.lab", Path::new("/c/serve-lab.log")).expect("a plist"),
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
    assert_eq!(system_env, PathBuf::from("/var/lib/pod-agent-serve-lab/serve-lab.env"));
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

/// What each unit of serve keeps of the hardening, from one table: a system
/// unit each line of `SERVE_KEPT`; a user unit those that a user manager
/// sets with no user namespace (`Need::Seccomp`). No unit, which a user
/// reads, holds an id of the record.
#[test]
fn each_unit_of_serve_keeps_what_the_manual_says_and_names_no_entry() {
    use super::system_text::SERVE_KEPT;
    use pod_unit::hardening::{Need, LINES};
    let spec = serve::spec(&args(Some("auto")), "lab", env_path(Kind::Serve, "lab")).expect("a spec");
    let system = system_unit(&spec, &alice()).expect("a unit");
    let user = unit(&spec).expect("a user unit");
    let mut user_kept = Vec::new();
    for &key in SERVE_KEPT {
        let line = LINES.iter().find(|l| l.key == key).expect("a line of pod-unit");
        let active = format!("{}={}", line.key, line.value);
        assert!(system.lines().any(|l| l == active), "system: {active}: {system}");
        let in_user = line.need == Need::Seccomp;
        assert_eq!(user.lines().any(|l| l == active), in_user, "user: {active}: {user}");
        if in_user {
            user_kept.push(key);
        }
    }
    // The manual's notes of serve NAME --install name this list alone.
    assert_eq!(user_kept, ["RestrictRealtime"]);
    for (form, text) in [("system", &system), ("user", &user)] {
        let id = text.match_indices("T-").any(|(at, _)| text[at + 2..].starts_with(|c: char| c.is_ascii_digit()));
        assert!(!id, "{form}: an id of the record: {text}");
    }
}

/// Each flag of `serve NAME` reaches its service, or the installer refuses it
/// or reads it itself, as each of `node` does (T-1412).
#[test]
fn no_flag_of_serve_is_left_out_of_its_service() {
    use crate::flags::{FlagKind, SERVE_FLAGS};
    // What does not reach the service: the installer's own words, what goes
    // with --listen or --stdio (refused by `label`), and other runs.
    let other = [
        "install",
        "uninstall",
        "print-unit",
        "system",
        "run-as",
        "unit-name",
        "env-file",
        "detach",
        "detach-name",
        "restart",
        "reap",
        "stdio",
        "listen",
        "max-connections",
        "pending-max",
        "login-timeout",
        "audit-verify",
        "totp-new",
        "ask",
        "up",
        "down",
        "status",
    ];
    let mut kept = 0;
    for row in SERVE_FLAGS.iter().filter(|row| row.kind == FlagKind::Supported && !other.contains(&row.long)) {
        let flag = format!("--{}", row.long);
        let mut argv = vec!["serve".to_string(), "lab".into(), flag.clone()];
        argv.extend(row.arg.map(|_| "value".to_string()));
        let crate::tree::Parsed::Serve(args) = crate::tree::parse(argv) else { panic!("{flag}: not serve") };
        let words = super::print::serve_words(&args, "lab").unwrap_or_else(|e| panic!("{flag}: {}", e.message));
        let at = words.iter().position(|w| *w == flag);
        let at = at.unwrap_or_else(|| panic!("{flag} is left out of the service: {words:?}"));
        if row.arg == Some("FILE") {
            assert!(Path::new(&words[at + 1]).is_absolute(), "{flag}: {words:?}");
        }
        kept += 1;
    }
    assert!(kept >= 45, "only {kept} flags of serve were tried");
}
