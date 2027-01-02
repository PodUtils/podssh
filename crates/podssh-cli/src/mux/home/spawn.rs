//! The start of the guard and of a machine's process: this binary again,
//! with no terminal and no window, outside of the starter's session, and on
//! Windows outside of its job, so that it lives on when an agent's shell or
//! a CI's step ends with all that it started.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::log::Log;
use super::place::{Home, Who};

/// In the environment of a new process that is to take over its machine.
pub const TAKE_OVER: &str = "PODSSH_MUX_TAKE_OVER";

/// The words of the guard of `home` after the program.
fn guard_words(home: &Home) -> Vec<std::ffi::OsString> {
    vec!["mux".into(), "guard".into(), "--home".into(), home.dir.clone().into()]
}

fn command(home: &Home, program: &Path, words: Vec<std::ffi::OsString>) -> io::Result<Command> {
    let mut cmd = Command::new(program);
    let registry = super::registry::Registry::load(home).map_err(|fail| io::Error::other(fail.text))?;
    if let Some(list) = registry.env_keep {
        super::super::env_keep::apply(&mut cmd, &list);
    }
    crate::detach::name_it(&mut cmd);
    // The flag of a detached child: each inherited descriptor closed and the
    // signals reset before anything else (`detach/child.rs`).
    cmd.arg(crate::detach::CHILD_FLAG).args(words).current_dir(&home.dir);
    cmd.env_remove(TAKE_OVER).env_remove(crate::detach::lock::SUPERVISOR_VARIABLE);
    cmd.stdin(Stdio::null()).stdout(Stdio::null());
    cmd.stderr(Log::of(home, "").file().map_or_else(|_| Stdio::null(), Stdio::from));
    Ok(cmd)
}

/// The ways to start this program again; a test that calls the client from
/// its own process names the program.
fn programs() -> Vec<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(given) = std::env::var_os(super::names_tests::PROGRAM) {
        return vec![given.into()];
    }
    crate::detach::binaries()
}

/// A process that was started here.
#[cfg(not(windows))]
pub type Kid = std::process::Child;
#[cfg(windows)]
pub type Kid = crate::detach::outside::Away;

/// Start `words` by the first path of this program that works.
fn start(home: &Home, words: &[std::ffi::OsString], take_over: bool) -> io::Result<Kid> {
    crate::detach::keep_own_handles();
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no path of this program was found");
    for program in programs() {
        let mut cmd = command(home, &program, words.to_vec())?;
        if take_over {
            cmd.env(TAKE_OVER, "1");
        }
        match own_session(home, &mut cmd) {
            Ok(child) => return Ok(child),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(unix)]
fn own_session(_: &Home, cmd: &mut Command) -> io::Result<Kid> {
    use std::os::unix::process::CommandExt;
    // SAFETY: setsid is one system call, which is safe after a fork.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        })
    };
    cmd.spawn()
}

/// Out of the starter's job, with no handle of the starter
/// ([`crate::detach::outside`]), and with no console at all
/// (`DETACHED_PROCESS`), so no console host runs for it; each program that it
/// starts gets `CREATE_NO_WINDOW`
/// (`podssh_ssh::terminal::child_console_flags`).
#[cfg(windows)]
fn own_session(home: &Home, cmd: &mut Command) -> io::Result<Kid> {
    use crate::detach::outside::{start, Stream};
    use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
    let log = Log::of(home, "start");
    let stderr = log.file().map_or(Stream::Null, |file| Stream::Given(file.into()));
    let streams = [Stream::Null, Stream::Null, stderr];
    start(cmd, streams, DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP, &mut |note| log.say(note))
}

#[cfg(not(any(unix, windows)))]
fn own_session(_: &Home, cmd: &mut Command) -> io::Result<Kid> {
    cmd.spawn()
}

/// The process of the machines, or of `only` one, started by the guard.
pub fn machines(home: &Home, only: Option<&str>, take_over: bool) -> io::Result<Kid> {
    let words = ["mux", "run", "--home"].map(Into::into).into_iter();
    let only = only.into_iter().flat_map(|name| ["--".into(), name.into()]);
    let words: Vec<_> = words.chain([home.dir.clone().into()]).chain(only).collect();
    start(home, &words, take_over)
}

/// Start the guard where none runs and nobody else starts one just now.
/// `None`: there is nothing to do.
pub fn guard_once(home: &Home) -> io::Result<Option<Kid>> {
    use pod_core::lock::{FileLock, Mode};
    // The lock would make the directory of a deleted home again.
    if !home.dir.is_dir() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let turn = home.file("guard-start.lock");
    let turn = FileLock::try_lock(&turn, Mode::Exclusive).map_err(|e| io::Error::other(e.to_string()))?;
    if turn.is_none() || home.held(Who::Guard) || home.stopped().exists() {
        return Ok(None);
    }
    home.forget_failure(Who::Guard);
    // The record of one that was killed would say that the new one serves
    // from the moment that it has the lock.
    super::place::remove(&home.record(Who::Guard));
    #[cfg_attr(windows, allow(unused_mut))]
    let mut started = start(home, &guard_words(home), false)?;
    // The next one looks for the guard's lock, so this turn lasts until it
    // serves, or the start failed.
    for _ in 0..1500 {
        if home.guard_serves() || !matches!(started.try_wait(), Ok(None)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(Some(started))
}

/// This program, as a file: two builds differ in it, and one build at one
/// place does not.
pub fn identity() -> String {
    let path = own_path();
    let Ok(meta) = std::fs::metadata(&path) else { return String::new() };
    let time = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    #[cfg(unix)]
    let place = {
        use std::os::unix::fs::MetadataExt;
        format!("{}:{}", meta.dev(), meta.ino())
    };
    #[cfg(not(unix))]
    let place = path.display().to_string();
    format!("{place}:{}:{}", meta.len(), time.map_or(0, |t| t.as_nanos()))
}

/// The file of this process's program; on Linux the image that runs, also
/// after its file was replaced.
fn own_path() -> PathBuf {
    if cfg!(target_os = "linux") && Path::new("/proc/self/exe").exists() {
        return PathBuf::from("/proc/self/exe");
    }
    std::env::current_exe().unwrap_or_default()
}

/// Become `program` as the guard of `home`, in this process: its children
/// stay its own, so it can still reap them. Gives the reason when it fails.
#[cfg(unix)]
pub fn become_guard(home: &Home, program: &str) -> io::Error {
    use std::os::unix::process::CommandExt;
    command(home, Path::new(program), guard_words(home)).map_or_else(|e| e, |mut cmd| cmd.exec())
}
