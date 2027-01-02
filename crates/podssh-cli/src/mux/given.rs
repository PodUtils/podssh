//! What the values of `mux`'s flags mean, where they are more than a word.

use crate::ssh::args::SshArgs;

/// `--lock-file`: the file, by its whole path, as the mux has another working
/// directory later; `none` is no file.
pub(crate) fn lock_file(text: &str) -> Result<Option<String>, String> {
    if text.is_empty() {
        return Err("--lock-file: give a file, or none".into());
    }
    if text == "none" {
        return Ok(None);
    }
    let whole = std::path::absolute(text).map_err(|e| format!("--lock-file {text}: {}", podssh_ws::text::said(&e)))?;
    whole.into_os_string().into_string().map(Some).map_err(|_| format!("--lock-file {text}: its path is not UTF-8"))
}

/// The last second that a date of four digits can name.
const LAST_SECOND: i64 = 253_402_300_799;

/// `--valid-until`: a moment in whole seconds since 1970, UTC; `none` is no
/// end. A date goes there and back, as the calendar takes a 30 February too.
/// More seconds than a date can name are most often milliseconds.
pub(crate) fn valid_until(text: &str) -> Result<Option<i64>, String> {
    if text == "none" {
        return Ok(None);
    }
    let parse = || {
        if text.bytes().all(|b| b.is_ascii_digit()) {
            return text.parse().ok().filter(|seconds| *seconds <= LAST_SECOND);
        }
        if text.len() != 20 || !text.is_ascii() {
            return None;
        }
        let number = |start, end| text.get(start..end)?.parse::<i64>().ok();
        let days = pod_core::clock::days_from_civil(number(0, 4)?, number(5, 7)?, number(8, 10)?);
        let seconds = days * 86400 + number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?;
        (seconds >= 0 && utc(seconds) == text).then_some(seconds)
    };
    parse().map(Some).ok_or_else(|| {
        format!("--valid-until {text}: seconds since 1970, a time such as 2027-01-02T03:04:05Z, or none")
    })
}

/// A moment as `--valid-until` takes it and the status says it.
pub(crate) fn utc(seconds: i64) -> String {
    crate::doctor::clock::format_utc(seconds)
}

/// The `ConnectTimeout` of `exec`, taken out of its `-o`: the one keyword of
/// a connection that a command of the engine has a use for.
pub(super) fn connect_timeout(ssh: &mut SshArgs) -> Result<Option<u64>, String> {
    let mut settings = crate::ssh::options::Settings::default();
    let is_it = |raw: &str| {
        let name = raw.trim_start().split(|c: char| c == '=' || c.is_whitespace()).next();
        name.is_some_and(|name| name.eq_ignore_ascii_case("ConnectTimeout"))
    };
    for list in [&mut ssh.options, &mut ssh.long_options] {
        for raw in list.iter().filter(|raw| is_it(raw)) {
            settings.apply(raw)?;
        }
        list.retain(|raw| !is_it(raw));
    }
    Ok(settings.connect_timeout)
}

/// Whether a flag of the connection was given: each field of `SshArgs` but
/// the positionals, `-v`, `-q`, and the flags that mux reads itself.
pub(super) fn connection_flags(ssh: &SshArgs) -> bool {
    let mut given = ssh.clone();
    given.destination = None;
    given.command.clear();
    given.verbose = 0;
    given.quiet = 0;
    given.local_forwards.clear();
    given.dynamic_forwards.clear();
    given.remote_forwards.clear();
    without_session(&mut given);
    given != SshArgs::default()
}

/// Take out the flags of a session, which are `exec`'s.
fn without_session(given: &mut SshArgs) {
    (given.tty, given.no_tty, given.stdin_null) = (0, false, false);
    (given.escape_char, given.record) = (None, None);
}

/// The first flag of a session that was given.
pub(super) fn session_flag(ssh: &SshArgs) -> Option<&'static str> {
    let given = [
        (ssh.tty > 0, "-t"),
        (ssh.no_tty, "-T"),
        (ssh.stdin_null, "-n"),
        (ssh.escape_char.is_some(), "-e"),
        (ssh.record.is_some(), "--record"),
    ];
    given.into_iter().find_map(|(given, flag)| given.then_some(flag))
}

/// The values of a session's flags, before anything runs.
pub(super) fn session(ssh: &SshArgs, engine: bool) -> Result<(), String> {
    if let Some(text) = &ssh.escape_char {
        podssh_ssh::escape::parse_escape_char(text)
            .ok_or_else(|| format!("-e {text}: expected none, a character or ^X"))?;
    }
    if ssh.record.is_some() && !engine {
        return Err("--record is for a mux of a home on this system: give --home DIR".into());
    }
    Ok(())
}

/// Validate an optional command ID before contacting the mux.
pub(super) fn command_id(id: Option<&str>, engine: bool) -> Result<(), String> {
    if !engine && id.is_some() {
        return Err("--id is for a mux of a home on this system: give --home DIR".into());
    }
    if let Some(id) = id.filter(|id| !super::frame::good_id(id)) {
        return Err(format!("--id {id:?}: 1 to 64 letters, digits, dots, underscores and hyphens"));
    }
    Ok(())
}

/// Part of a limit that is kept to say on stderr that it passed.
pub(crate) fn report_time(wait: std::time::Duration) -> std::time::Duration {
    (wait / 20).min(std::time::Duration::from_millis(100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validity_uses_whole_utc_seconds() {
        for (text, want) in [
            ("none", None),
            ("0", Some(0)),
            ("1970-01-01T00:00:01Z", Some(1)),
            ("2027-01-02T03:04:05Z", Some(1798859045)),
            ("9999-12-31T23:59:59Z", Some(LAST_SECOND)),
        ] {
            assert_eq!(valid_until(text).unwrap(), want);
        }
        let milliseconds = "1798859045000";
        for bad in ["", "-1", milliseconds, "2027-02-29T00:00:00Z", "2027-01-02T24:00:00Z", "2027-01-02T03:04:05"] {
            assert!(valid_until(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_lock_file_has_its_whole_path_or_is_none() {
        let here = std::env::current_dir().unwrap().join("x").join("lock").to_str().unwrap().to_string();
        assert_eq!(lock_file("x/lock"), Ok(Some(here.clone())));
        assert_eq!(lock_file(&here), Ok(Some(here)));
        assert_eq!(lock_file("none"), Ok(None));
        assert!(lock_file("").is_err());
    }
}
