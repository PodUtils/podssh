//! The variables of a node's or a tunnel's service (T-121, T-393): what
//! `--install` carries into a private file beside the pair, and what
//! `--env-file` reads back before anything else. A service starts with none
//! of the user's shell: with no proxy variable, a node behind a proxy cannot
//! reach the relay. No token of the environment is carried: the node's
//! credentials are its pair's, a tunnel's its keys', and
//! `PODSSH_CF_ACCESS_TOKEN_FILE`, `PODSSH_CF_ACCESS_CLIENT_ID_FILE` and
//! `PODSSH_CF_ACCESS_CLIENT_SECRET_FILE` name files for Cloudflare Access
//! (T-718): paths, which are carried, never a secret.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::Kind;
use crate::relay_settings::Refusal;
use crate::retired::{named, Retired, RETIRED};

/// The variables of other programs that the node reads and that a service
/// would not have: the proxy, the trust, the places of the user's files.
/// Each of podssh's own is carried too, but for [`SECRET`] and
/// [`NOT_CARRIED`].
pub(super) const CARRIED: &[&str] = &[
    "https_proxy",
    "HTTPS_PROXY",
    "all_proxy",
    "ALL_PROXY",
    "no_proxy",
    "NO_PROXY",
    "SSL_CERT_FILE",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
];

/// The prefix of podssh's own variables.
const OWN: &str = "PODSSH_";

/// The variables that are secrets themselves: never carried, and refused in
/// a file of variables.
pub(super) const SECRET: &[&str] = &["PODSSH_RELAY_TOKEN", "PODSSH_CF_ACCESS_TOKEN", "PODSSH_CF_ACCESS_CLIENT_SECRET"];

/// A service that tries no connection serves nothing.
pub(super) const NOT_CARRIED: &[&str] = &["PODSSH_OFFLINE"];

/// The first line of a file that `--install` wrote.
const HEAD: &str = "# The variables of a service of podssh: podssh --install wrote them.\n";

/// The start of the line that says which podssh wrote the file: one with no
/// such line is of a podssh before [`HEAD`] had it.
const BY: &str = "# podssh ";

/// Whether the value of `name` is a file, or for the net and the settings a
/// file or a word.
fn names_file(name: &str) -> bool {
    let named = [crate::net::store::ENV, crate::settings::SETTINGS_ENV, crate::frp_file::ENV, "SSL_CERT_FILE"];
    named.contains(&name) || name.starts_with(OWN) && name.ends_with("_FILE")
}

/// Each variable of this process that the file carries and that names a
/// file by its whole path.
pub(super) fn files_here() -> Vec<(String, PathBuf)> {
    files_of(&body().0)
}

/// [`files_here`] over the lines of a file.
pub(super) fn files_of(text: &str) -> Vec<(String, PathBuf)> {
    let lines = text.lines().filter_map(|line| line.split_once('='));
    let files = lines.filter(|(name, value)| names_file(name) && Path::new(value).is_absolute());
    files.map(|(name, value)| (name.to_string(), PathBuf::from(value))).collect()
}

/// A variable that the service reads and that no line of its file can hold
/// (78): left out, the service would be another one (T-1412).
pub(super) fn fits() -> Result<(), Refusal> {
    let unfit = std::env::vars_os().find_map(|(name, value)| {
        let name = name.into_string().ok().filter(|name| readable(name))?;
        let fits = value.to_str().is_some_and(|value| !value.contains(['\n', '\r', '\0']));
        (!fits).then_some(name)
    });
    match unfit {
        Some(name) => Err(Refusal::config(format!(
            "{name} is not one line of UTF-8, which the file of the service's variables holds: change it, or unset it"
        ))),
        None => Ok(()),
    }
}

/// Whether a file of variables may hold `name`.
fn readable(name: &str) -> bool {
    CARRIED.contains(&name) || name.starts_with(OWN) && !SECRET.contains(&name)
}

/// The file of a service's variables in podssh's cache, beside a node's
/// pair: `node-NAME.env`, `ssh-NAME.env`.
pub(super) fn file_name(kind: Kind, label: &str) -> String {
    format!("{}.env", kind.stem(label))
}

/// The log of a LaunchAgent, beside the file of its variables, as launchd
/// keeps no journal: `node-NAME.log`.
#[cfg_attr(not(unix), allow(dead_code))]
pub(super) fn log_name(kind: Kind, label: &str) -> String {
    format!("{}.log", kind.stem(label))
}

/// The file's text from this process's variables, and the secrets that are
/// set and left out.
pub(super) fn body() -> (String, Vec<String>) {
    body_of(std::env::vars_os().filter_map(|(n, v)| Some((n.into_string().ok()?, v.into_string().ok()?))))
}

/// [`body`] over the given variables, for tests, in the order of their
/// names. A value with a line break cannot be a line of the file, and is
/// left out.
pub(super) fn body_of(vars: impl Iterator<Item = (String, String)>) -> (String, Vec<String>) {
    body_in(vars, RETIRED)
}

/// [`body_of`] with the table of retired names: a retired name is left out
/// and said, as the file's reader would refuse it (T-634).
pub(super) fn body_in(vars: impl Iterator<Item = (String, String)>, retired: &[Retired]) -> (String, Vec<String>) {
    let mut vars: Vec<(String, String)> = vars.filter(|(_, v)| !v.is_empty()).collect();
    vars.sort();
    let mut text = format!("{HEAD}{BY}{}\n", env!("CARGO_PKG_VERSION"));
    let mut left = Vec::new();
    for (name, value) in vars {
        let kept_out = [SECRET, NOT_CARRIED].iter().any(|names| names.contains(&name.as_str()));
        if kept_out || named(retired, &name).is_some() {
            left.push(name);
        } else if readable(&name) && !value.contains(['\n', '\r', '\0']) {
            text.push_str(&format!("{name}={}\n", whole(&name, value)));
        }
    }
    (text, left)
}

/// The value of `name`, a file by its whole path, as the service starts in
/// another directory. A net and settings named by no whole path are a fault
/// of the setting, and `~` is the reader's.
fn whole(name: &str, value: String) -> String {
    let setting = [crate::net::store::ENV, crate::settings::SETTINGS_ENV].contains(&name);
    if setting || !names_file(name) || value.starts_with('~') {
        return value;
    }
    std::path::absolute(&value).map_or(value, |path| path.display().to_string())
}

/// The variables of a file: `NAME=VALUE` lines, with blank lines and `#`
/// comments. A name that the node does not read, and a secret, are refused
/// with their line.
pub(super) fn parse(text: &str) -> Result<Vec<(String, String)>, String> {
    parse_in(text, RETIRED)
}

/// [`parse`] with the table of retired names: one that the file sets is
/// refused with its line and what replaced it, as a run refuses it (T-634);
/// an empty value is unset, as there.
pub(super) fn parse_in(text: &str, retired: &[Retired]) -> Result<Vec<(String, String)>, String> {
    let mut vars = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            return Err(format!("line {}: not NAME=VALUE", i + 1));
        };
        let name = name.trim();
        if SECRET.contains(&name) {
            return Err(format!("line {}: {name} is a token, and a service keeps none of the environment", i + 1));
        }
        if let Some(row) = named(retired, name).filter(|_| !value.is_empty()) {
            return Err(format!("line {}: {}", i + 1, row.refusal()));
        }
        if !readable(name) {
            return Err(format!("line {}: {name} is not a variable that podssh reads", i + 1));
        }
        vars.push((name.to_string(), value.to_string()));
    }
    Ok(vars)
}

/// The variables that name places of the user who runs the install. A
/// system unit runs as another user, and names that user's places itself.
#[cfg_attr(not(unix), allow(dead_code))]
pub(super) const HOME_BOUND: &[&str] = &["XDG_CACHE_HOME", "XDG_CONFIG_HOME", "PODSSH_CACHE_DIR"];

/// [`body`] for a system unit: the text, the secrets left out, and the
/// variables of [`HOME_BOUND`] left out.
#[cfg_attr(not(unix), allow(dead_code))]
pub(super) fn body_for_system() -> (String, Vec<String>, Vec<String>) {
    let (text, left) = body();
    let (kept, dropped) = without(&text, HOME_BOUND);
    (kept, left, dropped)
}

/// The lines of a file's `text` but those that set one of `names`, and the
/// names left out.
#[cfg_attr(not(unix), allow(dead_code))]
pub(super) fn without(text: &str, names: &[&str]) -> (String, Vec<String>) {
    let mut dropped = Vec::new();
    let mut kept = String::new();
    for line in text.lines() {
        match line.split_once('=').map(|(name, _)| name) {
            Some(name) if names.contains(&name) => dropped.push(name.to_string()),
            _ => kept.push_str(&format!("{line}\n")),
        }
    }
    (kept, dropped)
}

/// Where `--install` would write the file of `label`'s variables: the first
/// directory of the cache. `--print-unit` names it, and writes nothing.
pub(super) fn planned(kind: Kind, label: &str) -> Result<PathBuf, Refusal> {
    let dirs = podssh_relay::cache::candidate_dirs();
    match dirs.first() {
        Some(dir) => Ok(dir.join(file_name(kind, label))),
        None => Err(Refusal::config("PODSSH_CACHE_DIR is none: a service needs a file of its variables")),
    }
}

/// What a service of an older podssh is told at each start.
pub(super) const OLDER: &str = "an older podssh installed this service, and it could leave out flags: run --install \
                                again with all the flags of this service";

/// Whether an `--install` of a podssh that named no version wrote `text`; a
/// file that a person wrote is no such file.
pub(super) fn of_older(text: &str) -> bool {
    text.starts_with(HEAD) && !text.lines().any(|line| line.starts_with(BY))
}

/// Whether this run is a service's: `--env-file` was read, or tried.
static SERVICE: AtomicBool = AtomicBool::new(false);

/// [`SERVICE`].
pub(crate) fn service() -> bool {
    SERVICE.load(Ordering::SeqCst)
}

/// Read FILE, a private file, and set each of its variables in this process.
/// A FILE that cannot be found ends the run as [`super::later`] says.
pub(super) fn apply(path: &Path) -> Result<(), Refusal> {
    SERVICE.store(true, Ordering::SeqCst);
    let text = crate::secret_file::read(path)
        .map(zeroize::Zeroizing::new)
        .map_err(|e| Refusal::config(format!("--env-file: {}", podssh_ws::text::said(&e))))?;
    let vars = parse(&text).map_err(|e| Refusal::config(format!("--env-file {}: {e}", path.display())))?;
    if of_older(&text) {
        podssh_ssh::err_line!("podssh: --env-file {}: {OLDER}", path.display());
    }
    for (name, value) in vars {
        // The first thing that the node does, while this process has one
        // thread: no reader of a variable can race this write.
        unsafe { std::env::set_var(name, value) };
    }
    // The start read the settings, and the hosts of Cloudflare Access in
    // them, before this file said where they are.
    crate::settings::again();
    crate::access::again();
    Ok(())
}

/// Remove the file of `label`'s variables from each directory of the cache
/// where it is ours: the first one removed, if any. The lock of its runs
/// and a LaunchAgent's log go with it.
pub(super) fn remove(kind: Kind, label: &str) -> Option<PathBuf> {
    let name = file_name(kind, label);
    let dirs = podssh_relay::cache::candidate_dirs();
    let found = dirs.iter().map(|dir| dir.join(&name)).find(|path| path.is_file());
    for beside in [super::lock::file_name(&name), log_name(kind, label)] {
        podssh_relay::cache::remove_named_from(&dirs, &beside);
    }
    podssh_relay::cache::remove_named_from(&dirs, &name);
    found.filter(|path| !path.exists())
}
