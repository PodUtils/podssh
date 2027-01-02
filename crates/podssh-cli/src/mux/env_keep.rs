//! Only names are stored. Values come from the process starting the mux.
use std::ffi::OsStr;
use std::process::Command;

use pod_core::lock::{FileLock, Mode};

use super::home::{
    answer::{Done, Fail},
    place::Home,
    registry::Registry,
};

pub(crate) fn validate(list: &str) -> Result<(), &'static str> {
    if list.is_empty() {
        return Ok(());
    }
    for name in list.split(',') {
        if name.is_empty()
            || !name
                .bytes()
                .enumerate()
                .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || i > 0 && b.is_ascii_digit())
        {
            return Err("--env-keep takes comma-separated variable names");
        }
    }
    Ok(())
}

pub(crate) fn apply(cmd: &mut Command, list: &str) {
    let matches = |key: &OsStr, name: &str| {
        if cfg!(windows) {
            key.eq_ignore_ascii_case(OsStr::new(name))
        } else {
            key == OsStr::new(name)
        }
    };
    // Explicit removals also reach the Windows detached-process handoff,
    // which reconstructs the environment from Command::get_envs.
    for (key, _) in std::env::vars_os() {
        if !(list.split(',').any(|name| matches(&key, name)) || cfg!(windows) && matches(&key, "SystemRoot")) {
            cmd.env_remove(key);
        }
    }
}

/// The same turn that covers launching the guard covers changing its list.
pub(super) fn update(home: &Home, registry: &mut Registry, list: Option<&str>) -> Done<Option<FileLock>> {
    let Some(list) = list else { return Ok(None) };
    validate(list).map_err(Fail::usage)?;
    if registry.env_keep.as_deref() == Some(list) {
        return Ok(None);
    }
    let turn = FileLock::try_lock(&home.file("guard-start.lock"), Mode::Exclusive)
        .map_err(|e| Fail::config(podssh_ws::text::said(&e)))?
        .ok_or_else(|| Fail::busy("a guard is starting; try again when it serves"))?;
    if home.runs(registry.names().iter().map(String::as_str)) {
        return Err(Fail::busy("stop the home before changing --env-keep"));
    }
    registry.env_keep = Some(list.into());
    Ok(Some(turn))
}
