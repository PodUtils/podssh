//! Whether a user unit of systemd runs with no login session, and, for
//! `podssh up --service`, turning that on (T-1207). `loginctl` is run only
//! when `up` asked for it, never for `node --install` or `serve --install`:
//! those keep telling the state (the command that the user typed is the one
//! that the host's owner may have meant to keep small).

use std::path::Path;

use pod_unit::Host;

/// Where logind keeps one file for each user whose lingering is on.
pub(super) const DIR: &str = "/var/lib/systemd/linger";

/// The longest piece of the program's own words that a line carries.
const SAID: usize = 160;

/// The user of this process, as `USER` or `LOGNAME` name it.
pub(super) fn user() -> Option<String> {
    ["USER", "LOGNAME"].iter().find_map(|n| std::env::var(n).ok().filter(|u| !u.is_empty()))
}

/// The line that says the state of lingering for `user`, read in `dir`. With
/// `turn_on`, and lingering off, `loginctl enable-linger USER` runs first
/// (bounded by `host`'s limit); a refusal or a missing `loginctl` changes
/// nothing else: the unit stays installed and started.
pub(super) fn line(host: &dyn Host, user: Option<&str>, dir: &Path, turn_on: bool) -> String {
    let Some(user) = user else {
        return "a user unit runs while this user has a session, unless lingering is on (loginctl enable-linger)"
            .into();
    };
    let on = || dir.join(user).exists();
    if on() {
        return format!("lingering is on for {user}: the service runs at boot and after logout");
    }
    // A name that starts with a dash would be read as a flag, not a user.
    if !turn_on || user.starts_with('-') {
        return off(user);
    }
    match host.run("loginctl", &["enable-linger", user], None) {
        // No loginctl (or none that answered in time): the state as it is.
        Err(_) => off(user),
        Ok(_) if on() => {
            format!("lingering is on for {user}: podssh turned it on, so the service runs at boot and after logout")
        }
        Ok(ran) if ran.success() => format!(
            "lingering is still off for {user}: loginctl enable-linger {user} answered 0 but logind kept no file; \
             the service runs while {user} has a session"
        ),
        Ok(ran) => {
            let said = ran.stderr.lines().rev().map(str::trim).find(|l| !l.is_empty());
            let said = match said {
                Some(words) => words.chars().filter(|c| !c.is_control()).take(SAID).collect(),
                None => ran.code.map_or_else(|| "no exit code".to_string(), |code| format!("exit {code}")),
            };
            format!(
                "lingering is off for {user}: loginctl enable-linger {user} was refused ({said}); the service runs \
                 while {user} has a session; run loginctl enable-linger {user} as root to keep it running at boot \
                 and after logout"
            )
        }
    }
}

/// The state of lingering, said, with no change.
fn off(user: &str) -> String {
    format!(
        "lingering is off for {user}: the service runs while {user} has a session; loginctl enable-linger \
         {user}, where this host allows it, keeps it running at boot and after logout"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pod_core::process::Ran;
    use pod_core::{Class, Failure, Stage};
    use std::sync::Mutex;

    /// A `loginctl` that answers as told, and writes the linger file when it
    /// answers 0 and `writes`; `None` is a host with no `loginctl`.
    struct Stand {
        answer: Option<(i32, &'static str)>,
        writes: Option<std::path::PathBuf>,
        calls: Mutex<Vec<String>>,
    }

    impl Host for Stand {
        fn run(&self, program: &str, args: &[&str], _input: Option<&[u8]>) -> Result<Ran, Failure> {
            self.calls.lock().unwrap().push(format!("{program} {}", args.join(" ")));
            let (code, stderr) =
                self.answer.ok_or_else(|| Failure::new(Stage::Relay, Class::NotFound, "no loginctl"))?;
            if let (0, Some(file)) = (code, &self.writes) {
                std::fs::write(file, "").unwrap();
            }
            Ok(Ran { code: Some(code), stdout: String::new(), stderr: stderr.into() })
        }
        fn admin(&self) -> bool {
            false
        }
        fn systemd_booted(&self) -> bool {
            true
        }
    }

    /// (user, file there, turn_on, loginctl, writes file, expected words, runs loginctl)
    type Case<'a> = (Option<&'a str>, bool, bool, Option<(i32, &'a str)>, bool, &'a str, bool);

    /// One rule for the family: the state, the asked change and the answer of
    /// `loginctl` give one true line, and `loginctl` runs only when it can help.
    #[test]
    fn lingering_is_turned_on_only_where_asked_and_each_outcome_is_one_line() {
        let polkit = "Failed to enable linger: Interactive authentication required.";
        // (user, file there, turn_on, loginctl, writes file, expected words, runs loginctl)
        let table: &[Case] = &[
            (None, false, true, Some((0, "")), true, "unless lingering is on", false),
            (Some("u"), true, true, Some((0, "")), true, "lingering is on for u: the service runs", false),
            (Some("u"), false, false, Some((0, "")), true, "lingering is off for u: the service runs", false),
            (Some("u"), false, true, Some((0, "")), true, "lingering is on for u: podssh turned it on", true),
            (
                Some("u"),
                false,
                true,
                Some((0, "")),
                false,
                "still off for u: loginctl enable-linger u answered 0",
                true,
            ),
            (Some("u"), false, true, Some((1, polkit)), false, "refused (Failed to enable linger: Interactive", true),
            (Some("u"), false, true, Some((1, "")), false, "refused (exit 1)", true),
            (Some("u"), false, true, None, false, "lingering is off for u: the service runs while u has", true),
            (Some("-x"), false, true, Some((0, "")), true, "lingering is off for -x", false),
        ];
        for (n, (user, there, turn_on, answer, writes, want, runs)) in table.iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("podssh-linger-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            if let (true, Some(u)) = (there, user) {
                std::fs::write(dir.join(u), "").unwrap();
            }
            let file = user.filter(|_| *writes).map(|u| dir.join(u));
            let host = Stand { answer: *answer, writes: file, calls: Mutex::new(Vec::new()) };
            let said = line(&host, *user, &dir, *turn_on);
            assert!(said.contains(want), "case {n}: {said}");
            assert!(!said.contains('\n'), "case {n}: one line");
            let calls = host.calls.lock().unwrap();
            assert_eq!(!calls.is_empty(), *runs, "case {n}: {calls:?}");
            if *runs {
                assert_eq!(calls.as_slice(), ["loginctl enable-linger u"], "case {n}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
