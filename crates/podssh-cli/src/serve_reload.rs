//! `podssh serve reload NAME` (T-1076, GitHub #371): SIGHUP to the serve
//! NAME that runs as this user, which reads its keys, its CAs, its revoked
//! keys and its gateway's routes again (T-117, T-855, T-1078), cycles each
//! road whose pair or token changed (`serve_cycle`), and keeps each session
//! of the resumable layer. The run is found by its lock, never by a pid alone, which
//! the system gives to another process once its own ended: serve NAME holds
//! `serve/NAME.lock` in the cache, with its pid in it, from the moment it
//! catches SIGHUP. Before that moment a SIGHUP would end it, so no reload
//! finds it then. A run under `--reap` or `--restart` is found the same way:
//! the lock is serve's, never its reaper's or its supervisor's.
//!
//! One serve NAME of this user at a time: a run holds `serve/NAME.run`
//! from before its first road ([`claim`]), so that a second run ends at
//! once (75), where it would meet the relay's 409 for 45 s. That lock is
//! apart from `NAME.lock`, whose pid a reload signals: a SIGHUP before
//! serve catches it would end the run.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pod_core::lock::FileLock;

#[cfg(unix)]
use crate::detach::lock::{holder, Holder};
#[cfg(unix)]
use crate::exitmap::sysexits::{EX_NOPERM, EX_UNAVAILABLE};
use crate::node_install::lock::{try_hold, Tried};
use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;

/// The first word of `podssh serve reload NAME`.
pub const WORD: &str = "reload";
/// The directory of the locks of serve NAME, in the cache.
const DIR: &str = "serve";

/// This process's NAME, once serve NAME starts.
static NAME: OnceLock<String> = OnceLock::new();
/// The lock that this process holds, kept open until it ends.
static HELD: OnceLock<FileLock> = OnceLock::new();
/// The lock of this run of serve NAME ([`claim`]), kept open until it ends.
static RUN: OnceLock<FileLock> = OnceLock::new();

/// The NAME of this run of serve, for [`enter`].
pub fn named(name: &str) {
    let _ = NAME.set(name.to_string());
}

/// `serve/NAME.lock` in `dir`, a directory of the cache.
fn lock_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(DIR).join(format!("{name}.lock"))
}

/// The first directory of the cache whose `serve` directory can be made
/// private (0700), found once: a run may leave its working directory, the
/// last place of the cache, and its lock must not move.
fn own_dir() -> Option<PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            podssh_relay::cache::candidate_dirs()
                .into_iter()
                .find(|dir| podssh_relay::cache::private_dir(&dir.join(DIR)).is_ok())
        })
        .clone()
}

/// In serve NAME, once SIGHUP is caught: hold the lock of NAME for the life
/// of this process, so that `podssh serve reload NAME` finds it. A lock that
/// cannot be had is said in one line, and serve goes on: a reload by
/// `kill -HUP` still works.
pub fn enter() {
    let Some(name) = NAME.get() else { return };
    if HELD.get().is_some() {
        return;
    }
    let Some(dir) = own_dir() else {
        podssh_ssh::err_line!(
            "podssh serve: no directory of the cache takes the lock of serve {name}: podssh serve reload {name} does \
             not find this run; kill -HUP {} reaches it",
            std::process::id()
        );
        return;
    };
    let path = lock_path(&dir, name);
    match try_hold(&path) {
        Ok(Tried::Held(lock)) => {
            let _ = HELD.set(lock);
        }
        Ok(Tried::Taken(pid)) => podssh_ssh::err_line!(
            "podssh serve: another serve {name} holds {}{}: podssh serve reload {name} reaches that one",
            path.display(),
            pid.map_or_else(String::new, |pid| format!(" (pid {pid})"))
        ),
        Err(why) => podssh_ssh::err_line!(
            "podssh serve: no lock of serve {name} ({why}): podssh serve reload {name} does not find this run"
        ),
    }
}

/// `serve/NAME.run` in `dir`, a directory of the cache: it ends in `.run`
/// and each reload lock in `.lock`, so it is never another NAME's.
fn run_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(DIR).join(format!("{name}.run"))
}

/// Before serve NAME's first road: hold `serve/NAME.run` for the life of
/// this process. Another run that holds it is a refusal (75) that names
/// its pid where the file says one. A lock that cannot be had is one line,
/// and serve goes on: a run with no lock serves.
pub fn claim(name: &str, err: &mut dyn Write) -> Result<(), Refusal> {
    if let Some(lock) = claim_in(own_dir().as_deref(), name, err)? {
        let _ = RUN.set(lock);
    }
    Ok(())
}

fn claim_in(dir: Option<&Path>, name: &str, err: &mut dyn Write) -> Result<Option<FileLock>, Refusal> {
    let Some(dir) = dir else {
        let _ = writeln!(
            err,
            "podssh serve: no directory of the cache takes the lock of serve {name}: a second serve {name} would \
             not be refused at its start"
        );
        return Ok(None);
    };
    let path = run_path(dir, name);
    match try_hold(&path) {
        Ok(Tried::Held(lock)) => Ok(Some(lock)),
        Ok(Tried::Taken(pid)) => {
            let by = pid.map_or_else(String::new, |pid| format!(" (pid {pid})"));
            let message = format!("serve {name} runs already as this user{by}: it holds {}", path.display());
            Err(Refusal { message, code: crate::exitmap::sysexits::EX_TEMPFAIL })
        }
        Err(why) => {
            let _ = writeln!(
                err,
                "podssh serve: no lock of serve {name} ({why}): a second serve {name} would not be refused at its \
                 start"
            );
            Ok(None)
        }
    }
}

/// `podssh serve reload NAME`: 0 once SIGHUP is sent; 64 with no NAME or a
/// bad one; 69 when no serve NAME runs here or it ended meanwhile; 77 when
/// the system refuses the signal; 70 where there is no SIGHUP (Windows).
pub fn send(args: &ServeArgs, err: &mut dyn Write) -> i32 {
    match target(args) {
        Ok(name) => reach(&name, err),
        Err(refusal) => refusal.report("serve", err),
    }
}

/// The NAME of a reload, checked; a reload takes no other flag of a run.
fn target(args: &ServeArgs) -> Result<String, Refusal> {
    let Some(name) = args.service.of.clone() else {
        return Err(Refusal::usage("serve reload needs NAME, the label of the serve NAME that runs"));
    };
    if args.stdio || !args.listen.is_empty() || args.service.install || args.service.uninstall {
        return Err(Refusal::usage(
            "serve reload NAME sends SIGHUP to a serve that runs: give it with no --stdio, --listen, --install or \
             --uninstall",
        ));
    }
    crate::pairs::check_label(&name)?;
    Ok(name)
}

#[cfg(unix)]
fn reach(name: &str, err: &mut dyn Write) -> i32 {
    let mut unread = None;
    let mut faults = Vec::new();
    for dir in podssh_relay::cache::candidate_dirs() {
        let path = lock_path(&dir, name);
        match holder(&path) {
            Holder::Held(Some(pid)) => return hangup(name, pid, err),
            Holder::Held(None) => unread = Some(path),
            Holder::Free => {}
            Holder::Unknown(why) => faults.push(format!("{}: {why}", path.display())),
        }
    }
    let message = match unread {
        Some(path) => format!("serve {name} holds {}, whose pid cannot be read: kill -HUP its pid", path.display()),
        None if faults.is_empty() => format!(
            "no serve {name} runs as this user here: no process holds serve/{name}.lock in the cache; run reload as \
             the user that runs serve {name}"
        ),
        None => format!("no serve {name} was found: {}", faults.join("; ")),
    };
    Refusal { message, code: EX_UNAVAILABLE }.report("serve", err)
}

#[cfg(unix)]
fn hangup(name: &str, pid: u32, err: &mut dyn Write) -> i32 {
    // A pid of 0 or 1, or one past the range, would signal a group or init.
    let Some(pid) = libc::pid_t::try_from(pid).ok().filter(|pid| *pid > 1) else {
        let message = format!("serve {name}'s lock names pid {pid}, which no reload signals");
        return Refusal { message, code: EX_UNAVAILABLE }.report("serve", err);
    };
    // SAFETY: kill has no memory effect; the lock's holder is that pid.
    if unsafe { libc::kill(pid, libc::SIGHUP) } == 0 {
        let _ = writeln!(
            err,
            "podssh serve: reload: SIGHUP sent to serve {name}, pid {pid}; its own lines say what it read"
        );
        return 0;
    }
    let e = std::io::Error::last_os_error();
    let code = if e.raw_os_error() == Some(libc::EPERM) { EX_NOPERM } else { EX_UNAVAILABLE };
    let message = format!("reload: SIGHUP to serve {name}, pid {pid}: {}", podssh_ws::text::said(&e));
    Refusal { message, code }.report("serve", err)
}

#[cfg(not(unix))]
fn reach(_: &str, err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "podssh serve: reload: not on Windows, which has no SIGHUP");
    crate::exit_codes::EXIT_NOT_IMPLEMENTED
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serve_service::ServiceFlags;

    fn reload(of: Option<&str>, service: ServiceFlags) -> ServeArgs {
        let service = ServiceFlags { of: of.map(str::to_string), ..service };
        ServeArgs { name: Some(WORD.into()), service, ..Default::default() }
    }

    #[test]
    fn a_reload_needs_a_name_and_no_flag_of_a_run() {
        let none = target(&reload(None, ServiceFlags::default())).expect_err("no NAME");
        assert!(none.message.contains("needs NAME"), "{}", none.message);
        let install = target(&reload(Some("lab"), ServiceFlags { install: true, ..Default::default() }));
        assert!(install.expect_err("refused").message.contains("--install"));
        assert!(target(&reload(Some("../x"), ServiceFlags::default())).is_err(), "a bad label");
        assert_eq!(target(&reload(Some("lab"), ServiceFlags::default())).expect("a NAME"), "lab");
    }

    #[test]
    fn the_lock_is_in_the_serve_directory_of_the_cache() {
        assert_eq!(lock_path(Path::new("/c"), "lab"), PathBuf::from("/c/serve/lab.lock"));
        assert_eq!(run_path(Path::new("/c"), "lab"), PathBuf::from("/c/serve/lab.run"));
    }

    /// A second claim of NAME, while the first holds it, is 75 with the
    /// holder's pid; another NAME is free; the claim comes back at the
    /// first's end; no directory is a line and no refusal.
    #[test]
    fn a_second_serve_name_is_refused_while_the_first_holds_its_lock() {
        let dir = std::env::temp_dir().join(format!("podssh-serve-run-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(DIR)).expect("a scratch directory");
        let mut err = Vec::new();
        let first = claim_in(Some(dir.as_path()), "lab", &mut err).expect("free").expect("held");
        let second = claim_in(Some(dir.as_path()), "lab", &mut err).expect_err("taken");
        assert_eq!(second.code, crate::exitmap::sysexits::EX_TEMPFAIL);
        assert!(second.message.contains("serve lab runs already"), "{second:?}");
        // Windows keeps a locked file's bytes from another handle: no pid.
        if cfg!(unix) {
            assert!(second.message.contains(&format!("(pid {})", std::process::id())), "{second:?}");
        }
        assert!(claim_in(Some(dir.as_path()), "other", &mut err).expect("free").is_some(), "another NAME");
        drop(first);
        assert!(claim_in(Some(dir.as_path()), "lab", &mut err).expect("free again").is_some());
        assert!(err.is_empty(), "{}", String::from_utf8_lossy(&err));
        assert!(claim_in(None, "lab", &mut err).expect("no refusal").is_none());
        assert!(String::from_utf8_lossy(&err).contains("no directory of the cache"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
