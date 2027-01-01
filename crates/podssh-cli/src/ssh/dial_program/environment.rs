//! Keep references in a way. Read private values only for the next spawn.
//! No line of a failure holds a value: a name from the file could be one too.
use std::ffi::OsString;
use std::path::Path;

use super::{Program, MACHINE};

const LIMIT: u64 = 64 * 1024;

/// `NAME` or `NAME=VALUE`; `None` where it is neither.
fn entry(word: &str) -> Option<(&str, Option<&str>)> {
    let (name, value) = word.split_once('=').map_or((word, None), |(k, v)| (k, Some(v)));
    let letters =
        name.bytes().enumerate().all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || i > 0 && b.is_ascii_digit());
    let good = !name.is_empty() && letters && !name.eq_ignore_ascii_case(MACHINE) && !word.contains(['\0', '\r', '\n']);
    good.then_some((name, value))
}

fn bad_word() -> String {
    format!("--dial-env takes NAME=VALUE or NAME, a name of letters, digits and _ that is not {MACHINE}")
}

pub(super) fn validate(words: &[String], file: Option<&str>) -> Result<(), String> {
    for word in words {
        entry(word).ok_or_else(bad_word)?;
    }
    if file.is_some_and(|path| !Path::new(path).is_absolute()) {
        return Err("--dial-env-file needs an absolute path".into());
    }
    Ok(())
}

pub(super) fn read(program: &Program) -> Result<Vec<(String, OsString)>, String> {
    let mut env = Vec::new();
    for word in &program.env {
        let (name, value) = entry(word).ok_or_else(bad_word)?;
        let value = match value {
            Some(value) => value.into(),
            None => std::env::var_os(name).ok_or_else(|| {
                format!(
                    "--dial-env {name}: the process that dials has no variable of this name; set it and start again"
                )
            })?,
        };
        env.push((name.to_owned(), value));
    }
    if let Some(path) = &program.env_file {
        let text = podssh_relay::cache::read_private_up_to(Path::new(path), LIMIT)
            .map_err(|why| format!("--dial-env-file: {why}"))?;
        for (at, line) in text.lines().enumerate().filter(|(_, line)| !line.is_empty()) {
            let Some((name, Some(value))) = entry(line) else {
                return Err(format!("--dial-env-file: line {} of {path} is not NAME=VALUE", at + 1));
            };
            env.push((name.to_owned(), value.into()));
        }
    }
    Ok(env)
}
