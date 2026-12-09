//! The title of a detached child in a list of processes (T-1157): a neutral
//! name in `comm` and in the command line, so that a monitor that kills each
//! process whose name holds `ssh` does not kill a run that outlives its
//! caller. `PODSSH_TITLE` and the settings file's `Title` change it; `off`
//! keeps the name that started podssh.
//!
//! Linux: `pod_enter::title::hide` points the command line at the title and
//! sets `comm`; where it refuses (qemu-user, a kernel with no
//! `CONFIG_CHECKPOINT_RESTORE`), `prctl(PR_SET_NAME)` sets `comm` alone.
//! Other Unix: the child's `argv[0]` is the title, set by the parent, and
//! the words after it stay visible. Windows: the image name is the file's,
//! which the packager owns; nothing is set.

use std::sync::OnceLock;

/// The title when nothing names one.
pub const DEFAULT: &str = "pod-agent";
/// The variable that names the title.
pub const VARIABLE: &str = "PODSSH_TITLE";
/// Linux's `comm` holds 15 bytes.
const LONGEST: usize = 15;

/// What a run's title is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// The name that started podssh stays.
    Off,
    Name(String),
}

/// The title that `text` names: `off`, or 1 to 15 bytes of ASCII letters,
/// digits, `-`, `_` and `.`; anything else is `None`.
pub fn parse(text: &str) -> Option<Choice> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("off") {
        return Some(Choice::Off);
    }
    let fits = !text.is_empty()
        && text.len() <= LONGEST
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    fits.then(|| Choice::Name(text.to_string()))
}

/// The title from the variable, else the settings file, else the default.
/// A value that is no title falls to the next source: a bad word must not
/// leave a run with its old name.
pub fn choose(variable: Option<&str>, setting: Option<&str>) -> Choice {
    [variable, setting]
        .into_iter()
        .flatten()
        .find_map(parse)
        .unwrap_or_else(|| Choice::Name(DEFAULT.to_string()))
}

/// The choice of this process.
pub fn chosen() -> Choice {
    let variable = std::env::var(VARIABLE).ok();
    choose(variable.as_deref(), crate::settings::here().title.as_ref().map(|v| v.text.as_str()))
}

/// The words that started this process, kept before the title hides them:
/// where the command line is rewritten, `std::env::args_os` reads the title.
static ORIGINAL: OnceLock<Vec<std::ffi::OsString>> = OnceLock::new();

/// `std::env::args_os`, as the process started: a run that starts this
/// binary again (a node's upgrade, a supervisor's run) reads its words here.
pub fn args_os() -> Vec<std::ffi::OsString> {
    ORIGINAL.get().cloned().unwrap_or_else(|| std::env::args_os().collect())
}

/// What was done, for `podssh detached status`.
static SHOWN: OnceLock<String> = OnceLock::new();

/// The title that this process took, or `none`.
pub fn shown() -> &'static str {
    SHOWN.get().map_or("none", String::as_str)
}

/// Take the title: before any thread, as `hide` needs one. Never fails the
/// run: a refusal leaves a weaker title, and none leaves the name.
pub fn apply() {
    let _ = ORIGINAL.set(std::env::args_os().collect());
    let shown = match chosen() {
        Choice::Off => "none".to_string(),
        Choice::Name(name) => take(&name),
    };
    let _ = SHOWN.set(shown);
}

#[cfg(target_os = "linux")]
fn take(name: &str) -> String {
    match pod_enter::title::hide(name) {
        Ok(saved) => {
            // The old command line is not put back: the run keeps its title.
            std::mem::forget(saved);
            name.to_string()
        }
        Err(_) => match comm_only(name) {
            true => format!("{name} (name only)"),
            false => "none".to_string(),
        },
    }
}

/// `comm` alone, the second path.
#[cfg(target_os = "linux")]
fn comm_only(name: &str) -> bool {
    let Ok(c) = std::ffi::CString::new(name) else { return false };
    // SAFETY: a NUL-ended name of at most 15 bytes, for this process.
    unsafe { libc::prctl(libc::PR_SET_NAME, c.as_ptr()) == 0 }
}

/// Other systems: the parent gave `argv[0]` ([`argv0`]).
#[cfg(all(unix, not(target_os = "linux")))]
fn take(name: &str) -> String {
    format!("{name} (argv[0] only)")
}

#[cfg(not(unix))]
fn take(_: &str) -> String {
    "none".to_string()
}

/// The `argv[0]` of a child that the parent starts: the title, or the name
/// that started podssh when the title is off or there is none to take.
pub fn argv0(started_as: std::ffi::OsString) -> std::ffi::OsString {
    match chosen() {
        Choice::Name(name) => name.into(),
        Choice::Off => started_as,
    }
}
