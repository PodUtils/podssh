//! Keep references in a way. Read private values only for the next spawn.
use std::ffi::OsString;
use std::path::Path;

use super::{Program, MACHINE};

const BAD: &str = "invalid dial environment entry";
const LIMIT: u64 = 64 * 1024;

fn entry(word: &str) -> Result<(&str, Option<&str>), &'static str> {
    let (name, value) = word.split_once('=').map_or((word, None), |(k, v)| (k, Some(v)));
    if name.is_empty()
        || name.eq_ignore_ascii_case(MACHINE)
        || !name.bytes().enumerate().all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || i > 0 && b.is_ascii_digit())
        || word.contains(['\0', '\r', '\n'])
    {
        return Err(BAD);
    }
    Ok((name, value))
}

pub(super) fn validate(words: &[String], file: Option<&str>) -> Result<(), String> {
    for word in words {
        entry(word)?;
    }
    if file.is_some_and(|path| !Path::new(path).is_absolute()) {
        return Err("--dial-env-file needs an absolute path".into());
    }
    Ok(())
}

pub(super) fn read(program: &Program) -> Result<Vec<(String, OsString)>, &'static str> {
    let mut env = Vec::new();
    for word in &program.env {
        let (name, value) = entry(word)?;
        let value = match value {
            Some(value) => value.into(),
            None => std::env::var_os(name).ok_or("a requested dial variable is missing")?,
        };
        env.push((name.to_owned(), value));
    }
    if let Some(path) = &program.env_file {
        let text = podssh_relay::cache::read_private_up_to(Path::new(path), LIMIT)
            .map_err(|_| "cannot read --dial-env-file as a private UTF-8 file of at most 64 KiB")?;
        for line in text.lines().filter(|line| !line.is_empty()) {
            let (name, value) = entry(line)?;
            env.push((name.to_owned(), value.ok_or(BAD)?.into()));
        }
    }
    Ok(env)
}
