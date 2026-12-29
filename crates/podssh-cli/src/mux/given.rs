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
