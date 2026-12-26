//! Small private files podssh keeps between runs: a minted relay token, and
//! the relay's pool of hosts. The entries of a token are `pod-relay`'s
//! (PodUtils/podcrates, T-684), in podssh's places.
//!
//! The operator's decisions (2026-10-01, 2026-10-08; T-243): the cache lives
//! in the first usable of the directory that `PODSSH_CACHE_DIR` names, the
//! user's cache directory, the user's runtime directory, the temporary
//! directory, and the working directory; `PODSSH_CACHE_DIR=none` keeps no
//! file. Each place comes from the environment, but the temporary
//! directory's fixed places, tried last. Each file is readable by its owner
//! only. A cached file that is a symlink, belongs to another user, or is
//! readable by anyone else is ignored rather than trusted. Nothing here ever
//! prints a token.
//!
//! A usual place in another user's tree is passed over, and only read
//! (T-593).

use std::path::{Path, PathBuf};

// One durable replace of a private file (T-805): written and synced, renamed,
// its directory synced.
pub use pod_core::files::{replace_private, Commit};

#[cfg(any(windows, test))]
mod closed;
#[cfg(windows)]
mod closed_win;
mod dirs;
#[cfg(unix)]
mod owner;
mod pod;
#[cfg(unix)]
pub use dirs::places_with;
pub use dirs::{
    candidate_dirs, candidate_dirs_from, chosen, chosen_from, kept_note, places, places_from, read_dirs, Chosen,
    Passed, Places, DIR_ENV,
};
#[cfg(unix)]
pub use owner::{make_dirs as make_dirs_with, passwd_home, Host};
pub use pod::{pod_places, POD_APP};
// A private file that the user names, or that podssh keeps for good (a key,
// the binary KRL of `serve --revoked-keys`): pod-core's reads, each refusal
// with its reason, and its new file made whole under a random name (T-820).
pub use pod_core::files::{create_file_in_first, create_private, read_own, read_own_bytes, Others};

// The entries of a relay token: pod-relay of PodUtils/podcrates.
pub use pod_relay::cache::{
    file_name, load_from, peek_from, remove_from, store_in_first, valid_token, Cached, Peek, MIN_REMAINING_MS,
};

/// The largest cache file read (a pool of a few hundred host names fits).
/// A larger one is not read: a cache file is ignored, and made again (T-201).
pub const MAX_FILE: u64 = 64 * 1024;

/// The cached token for `relay_host` with at least [`MIN_REMAINING_MS`] left
/// at `now_ms`, from the first directory that has one, a place passed over
/// last (T-593).
pub fn load(relay_host: &str, now_ms: i64) -> Option<Cached> {
    load_from(&read_dirs(), relay_host, now_ms)
}

/// The entry for `relay_host` in the first directory that has a trusted one,
/// expired or not, as a [`Peek`].
pub fn peek(relay_host: &str) -> Option<Peek> {
    peek_from(&read_dirs(), relay_host)
}

/// The contents of the private file `name`, from the first directory that has
/// a trusted one.
pub fn load_file(name: &str) -> Option<String> {
    load_file_from(&candidate_dirs(), name)
}

/// [`load_file`] over explicit directories (for tests).
pub fn load_file_from(dirs: &[PathBuf], name: &str) -> Option<String> {
    dirs.iter().find_map(|dir| read_trusted(&dir.join(name)))
}

/// Save `body` as the private file `name` in the first directory that accepts
/// it.
pub fn store_file(name: &str, body: &[u8]) -> Result<PathBuf, String> {
    store_file_in_first(&candidate_dirs(), name, body)
}

/// [`store_file`] over explicit directories (for tests).
pub fn store_file_in_first(dirs: &[PathBuf], name: &str, body: &[u8]) -> Result<PathBuf, String> {
    store_noting(dirs, name, body).map(|stored| stored.path)
}

/// Where a file went, and why each directory before it refused it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub path: PathBuf,
    /// `DIR: reason`, for each directory that refused the file first.
    pub refused: Vec<String>,
}

/// [`store_file_in_first`], with the refusals of the directories that came
/// first: a directory that the user named and that refused says why
/// (T-243).
pub fn store_noting(dirs: &[PathBuf], name: &str, body: &[u8]) -> Result<Stored, String> {
    if dirs.is_empty() {
        return Err(format!("{DIR_ENV} is none, so podssh keeps no file such as {name}"));
    }
    let mut refused = Vec::new();
    for dir in dirs {
        match write_private(dir, name, body) {
            Ok(path) => return Ok(Stored { path, refused }),
            Err(e) => refused.push(format!("{}: {}", dir.display(), podssh_ws::text::said(&e))),
        }
    }
    Err(format!("no directory would take {name} ({})", refused.join("; ")))
}

/// Save a token under `key` (see `token::token_key`), with the relay that
/// minted it, in the first directory that accepts it. Returns where it went,
/// or every directory's reason for refusing.
pub fn store(key: &str, token: &str, expires_ms: i64, minted_by: &str) -> Result<PathBuf, String> {
    store_in_first(&candidate_dirs(), key, token, expires_ms, minted_by)
}

/// [`store`], with the refusals of the directories that came first.
pub fn store_noted(key: &str, token: &str, expires_ms: i64, minted_by: &str) -> Result<Stored, String> {
    if !valid_token(token) {
        return Err("refusing to cache something that is not a relay token".into());
    }
    let dirs = candidate_dirs();
    if dirs.is_empty() {
        return Err(format!("{DIR_ENV} is none, so podssh keeps no file such as {}", file_name(key)));
    }
    let stored = pod_relay::cache::Cache::in_dirs(dirs).store_noted(key, token, expires_ms, minted_by)?;
    Ok(Stored { path: stored.path, refused: stored.refused })
}

/// What to say of `PODSSH_CACHE_DIR` once a file went to `stored`: a
/// relative path that was not used, or the named directory's refusal
/// (T-243). Nothing when the choice was followed, or there was none.
pub fn chosen_note(chosen: &Chosen, stored: &Stored) -> Option<String> {
    match chosen {
        Chosen::Relative(value) => Some(format!(
            "{DIR_ENV}={value} is not an absolute path, so it was not used; the file went to {}",
            stored.path.display()
        )),
        Chosen::Dir(dir) if !stored.path.starts_with(dir) => Some(format!(
            "{DIR_ENV} could not be used ({}); the file went to {}",
            stored.refused.first().map_or("refused", String::as_str),
            stored.path.display()
        )),
        _ => None,
    }
}

/// Forget the cached token for `relay_host` everywhere it is ours to delete,
/// a place passed over too, so that a refused token is not read again there.
pub fn remove(relay_host: &str) {
    remove_from(&read_dirs(), relay_host);
}

/// The names of the files that start with `prefix` and end with `suffix`, in
/// each directory, that are ours as [`load_file_from`] takes them; sorted, once
/// each.
pub fn names_from(dirs: &[PathBuf], prefix: &str, suffix: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let fits = name.len() > prefix.len() + suffix.len() && name.starts_with(prefix) && name.ends_with(suffix);
            if fits && !names.contains(&name) && read_trusted(&entry.path()).is_some() {
                names.push(name);
            }
        }
    }
    names.sort();
    names
}

/// A private file that the user names, such as a pair file: read only when it
/// is a regular file of this user that nobody else can read, as ssh reads a
/// key. A symbolic link that the user gives is followed.
pub fn read_private(path: &Path) -> Result<String, String> {
    read_private_up_to(path, MAX_FILE)
}

/// [`read_private`] of a file that may hold `most` bytes: a role's own file
/// of pairs or of counts, which a full role makes larger than a file of the
/// cache (T-677).
pub fn read_private_up_to(path: &Path, most: u64) -> Result<String, String> {
    let shown = path.display();
    // No wait at the open: a FIFO with no writer, or a device, is refused at
    // once, as each file that is not a regular one (T-1239).
    let (file, meta) = pod_core::files::open_public(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::InvalidInput => format!("{shown} is not a regular file"),
        _ => format!("{shown}: {}", podssh_ws::text::said(&e)),
    })?;
    if meta.len() > most {
        return Err(match most {
            MAX_FILE => format!("{shown} is larger than a file of the cache can be"),
            _ => format!("{shown} holds more than {} KiB", most >> 10),
        });
    }
    closed(path, &file, Others::NoAccess)?;
    let mut text = String::new();
    std::io::Read::read_to_string(&mut &file, &mut text)
        .map_err(|e| format!("{shown}: {}", podssh_ws::text::said(&e)))?;
    Ok(text)
}

/// Delete the private file `name` from each directory where it is ours: a
/// file that another user owns, or that others can read, is not touched.
pub fn remove_named_from(dirs: &[PathBuf], name: &str) {
    for dir in dirs {
        let path = dir.join(name);
        if read_trusted(&path).is_some() {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// `host` lower-cased, with anything but `[a-z0-9.-]` replaced, for file names.
pub fn safe_name(host: &str) -> String {
    host.to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect()
}

/// Read a cache file only if it is a regular file of ours that nobody else can
/// read; anything else is ignored, as a cache file can be made again.
fn read_trusted(path: &Path) -> Option<String> {
    read_own(path, Others::NoAccess).ok().flatten()
}

/// Write `body` to `dir/name` via a private temporary file and a rename, so a
/// reader never sees a half-written token and the file is never readable by
/// others, not even for a moment.
fn write_private(dir: &Path, name: &str, body: &[u8]) -> std::io::Result<PathBuf> {
    make_private_dir(dir)?;
    let final_path = dir.join(name);
    // A cache file is made again when lost: a sync of its directory that
    // failed is no failure, as pod-core's own cache takes it. A file of the
    // cache is never bind-mounted, so no write in place.
    replace_private(&final_path, body, 0o600, false).map(|_| final_path)
}

/// The one warning line of a replace whose new file is in place but not
/// proved on disk; none for a durable one. Each caller says it on its own
/// path, as pod-core asks.
pub fn commit_note(path: &Path, commit: &Commit) -> Option<String> {
    match commit {
        Commit::Durable => None,
        Commit::InstalledUnconfirmed(e) => Some(format!(
            "{} is written, but its directory could not be synced ({}): a power cut may undo the change",
            path.display(),
            podssh_ws::text::said(&e)
        )),
        Commit::InPlace(e) => Some(format!(
            "{} could not be replaced by a rename ({}), so it was written in place",
            path.display(),
            podssh_ws::text::said(&e)
        )),
    }
}

#[cfg(unix)]
/// A new file that only its owner can read (mode 0600), never one that exists
/// and never through a symlink.
pub fn create_new_private(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(path)
}

/// A new file that only its owner, SYSTEM and the Administrators may open
/// (an access list of its own, T-274), never one that exists.
#[cfg(windows)]
pub fn create_new_private(path: &Path) -> std::io::Result<std::fs::File> {
    closed_win::create_new_private(path)
}

#[cfg(not(any(unix, windows)))]
pub fn create_new_private(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}

#[cfg(unix)]
/// A new file that each may read and only its owner may change (mode 0644),
/// never one that exists and never through a symlink (T-288). The mode is
/// set again once it is open: a umask of 077 would leave 0600, which the
/// manual's "others may read it" is not (T-970).
pub fn create_new_public(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o644))?;
    Ok(file)
}

/// A new file that each may read and only its owner, SYSTEM and the
/// Administrators may change, as OpenSSH for Windows makes a `.pub` file
/// (T-288), never one that exists.
#[cfg(windows)]
pub fn create_new_public(path: &Path) -> std::io::Result<std::fs::File> {
    closed_win::create_new_public(path)
}

#[cfg(not(any(unix, windows)))]
pub fn create_new_public(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}

/// Make `dir` a private directory of this user, as the cache's are: for the
/// tests of each crate, whose scratch directories hold files that podssh
/// checks (T-274).
pub fn private_dir(dir: &Path) -> std::io::Result<()> {
    make_private_dir(dir)
}

/// Whose a directory is that gives orders to processes of a user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whose {
    Ours,
    /// Windows: the host owns it, and its list names no account that may
    /// change it.
    Nobody,
    /// Windows: the host owns it, and its list names this account.
    Unclear(String),
    /// Another user owns it: its SID, or its uid.
    Theirs(String),
}

impl Whose {
    /// Why `dir` is not used, where it is not this user's.
    pub fn refusal(&self, dir: &Path) -> std::io::Error {
        let take = format!("if it is yours, take it: icacls \"{}\" /setowner \"%USERNAME%\"", dir.display());
        let why = match self {
            Whose::Theirs(who) => format!("the directory belongs to another user ({who})"),
            Whose::Unclear(who) => {
                format!("the directory belongs to the administrators, and its access list names {who}; {take}")
            }
            _ => format!("the directory belongs to the administrators, and its access list names no user; {take}"),
        };
        std::io::Error::new(std::io::ErrorKind::PermissionDenied, why)
    }
}

/// `dir` made, or found, as a directory of this user alone, for what gives
/// orders to processes of this user (a home of `podssh mux`). It differs from
/// [`private_dir`] on Windows, where that one takes the group Administrators
/// for the user: here two administrators are two users. Ask [`dir_owner`]
/// first whether one that names nobody may be taken.
pub fn own_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        closed_win::make_own_dir(dir)
    }
    #[cfg(not(windows))]
    {
        make_private_dir(dir)
    }
}

/// Whose the directory `dir` is; nothing is changed.
pub fn dir_owner(dir: &Path) -> std::io::Result<Whose> {
    #[cfg(windows)]
    {
        closed_win::dir_owner(dir)
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let uid = std::fs::metadata(dir)?.uid();
        Ok(if uid == euid() { Whose::Ours } else { Whose::Theirs(format!("uid {uid}")) })
    }
    #[cfg(not(any(unix, windows)))]
    {
        std::fs::metadata(dir).map(|_| Whose::Ours)
    }
}

/// Make `dir` and each missing directory above it, as the cache makes its
/// own (on Unix, one above it only in a directory of this user's or root's,
/// T-593): the directories made, the highest first, for `doctor`, which
/// removes them again.
pub fn make_dirs(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    #[cfg(unix)]
    {
        owner::make_dirs(dir, &owner::Host::this())
    }
    #[cfg(not(unix))]
    {
        let missing: Vec<PathBuf> = dir.ancestors().take_while(|at| !at.exists()).map(Path::to_path_buf).collect();
        std::fs::create_dir_all(dir)?;
        Ok(missing.into_iter().rev().collect())
    }
}

/// Create `dir` (mode 0700) if needed and make sure it is a real directory of
/// ours that nobody else can write to.
#[cfg(unix)]
fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    owner::make_dirs(dir, &owner::Host::this())?;
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.uid() != euid() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "the directory is a symlink or belongs to another user",
        ));
    }
    if meta.mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// `dir` made, and given an access list of its own when its list lets
/// anyone else in (T-274).
#[cfg(windows)]
fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    closed_win::make_private_dir(dir)
}

#[cfg(not(any(unix, windows)))]
fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

/// Whether `file`, opened at `path`, is this user's and closed to the other
/// users beyond `others`: the refusal, with its remedy, when it is not. On
/// Unix the owner and the mode say it; on Windows the owner and the access
/// list, as OpenSSH for Windows reads them (T-274).
pub fn closed(path: &Path, file: &std::fs::File, others: Others) -> Result<(), String> {
    let shown = path.display();
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = file.metadata().map_err(|e| format!("{shown}: {}", podssh_ws::text::said(&e)))?;
        let (open, why) = match others {
            Others::NoAccess => (0o077, "others can read it; make it private (chmod 600)"),
            Others::Read => (0o022, "others can change it; chmod go-w"),
        };
        if meta.uid() != euid() || meta.mode() & open != 0 {
            return Err(format!("{shown} is another user's, or {why}"));
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        closed_win::closed(file, others).map_err(|why| {
            format!("{shown}: {why}; make it private: icacls \"{shown}\" /inheritance:r /grant:r \"%USERNAME%:F\"")
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (shown, file, others);
        Ok(())
    }
}

#[cfg(unix)]
fn euid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

#[cfg(all(test, unix))]
#[path = "cache/fifo_tests.rs"]
mod tests;
