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

/// Part of the caller's budget for reporting a timeout on healthy stderr.
pub(crate) fn report_time(wait: std::time::Duration) -> std::time::Duration {
    (wait / 20).min(std::time::Duration::from_millis(100))
}

pub(crate) fn output_limit(args: &super::MuxArgs) -> Option<std::time::Duration> {
    if !args.engine() || args.subcommand.as_deref() != Some("exec") {
        return None;
    }
    // A session lasts as long as its user wants, and so does its output.
    #[cfg(any(unix, windows))]
    if args.second.is_none() || super::client_exec::has_terminal(&args.ssh) {
        return None;
    }
    connect_timeout(&mut args.ssh.clone())
        .ok()
        .flatten()
        .into_iter()
        .chain(args.wait)
        .min()
        .map(|n| std::time::Duration::from_secs(n.min(super::frame::WITHIN_MOST)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_file_has_its_whole_path_or_is_none() {
        let here = std::env::current_dir().unwrap().join("x/lock").to_str().unwrap().to_string();
        assert_eq!(lock_file("x/lock"), Ok(Some(here.clone())));
        assert_eq!(lock_file(&here), Ok(Some(here)));
        assert_eq!(lock_file("none"), Ok(None));
        assert!(lock_file("").is_err());
    }
}
