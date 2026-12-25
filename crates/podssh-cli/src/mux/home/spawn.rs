//! The start of the guard and of a machine's process: this binary again,
//! with no terminal and no window, outside of the starter's session, and on
//! Windows outside of its job, so that it lives on when an agent's shell or
//! a CI's step ends with all that it started.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use super::log::Log;
use super::place::{Home, Who};

/// In the environment of a new process that is to take over its machine.
pub const TAKE_OVER: &str = "PODSSH_MUX_TAKE_OVER";

/// The words of the guard of `home` after the program.
fn guard_words(home: &Home) -> Vec<std::ffi::OsString> {
    vec!["mux".into(), "guard".into(), "--home".into(), home.dir.clone().into()]
}

fn command(home: &Home, program: &Path, words: Vec<std::ffi::OsString>) -> Command {
    let mut cmd = Command::new(program);
    crate::detach::name_it(&mut cmd);
    // The flag of a detached child: each inherited descriptor closed and the
    // signals reset before anything else (`detach/child.rs`).
    cmd.arg(crate::detach::CHILD_FLAG).args(words).current_dir(&home.dir);
    cmd.env_remove(TAKE_OVER).env_remove(crate::detach::lock::SUPERVISOR_VARIABLE);
    cmd.stdin(Stdio::null()).stdout(Stdio::null());
    match Log::of(home, "").file() {
        Ok(file) => cmd.stderr(file),
        Err(_) => cmd.stderr(Stdio::null()),
    };
    cmd
}

/// The ways to start this program again; a test that calls the client from
/// its own process names the program.
fn programs() -> Vec<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(given) = std::env::var_os("PODSSH_MUX_TEST_PROGRAM") {
        return vec![given.into()];
    }
    crate::detach::binaries()
}

/// Start `words` by the first path of this program that works.
fn start(home: &Home, words: &[std::ffi::OsString], take_over: bool) -> io::Result<Child> {
    crate::detach::keep_own_handles();
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no path of this program was found");
    for program in programs() {
        let mut cmd = command(home, &program, words.to_vec());
        if take_over {
            cmd.env(TAKE_OVER, "1");
        }
        match own_session(&mut cmd) {
            Ok(child) => return Ok(child),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(unix)]
fn own_session(cmd: &mut Command) -> io::Result<Child> {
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

/// With no console at all (`DETACHED_PROCESS`), so no console host runs for
/// it; each program that it starts gets `CREATE_NO_WINDOW`
/// (`podssh_ssh::terminal::child_console_flags`).
#[cfg(windows)]
fn own_session(cmd: &mut Command) -> io::Result<Child> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS,
    };
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    match cmd.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
        // ERROR_ACCESS_DENIED: the job allows no process to leave.
        Err(e) if e.raw_os_error() == Some(5) => cmd.creation_flags(flags).spawn(),
        started => started,
    }
}

#[cfg(not(any(unix, windows)))]
fn own_session(cmd: &mut Command) -> io::Result<Child> {
    cmd.spawn()
}

/// The process of the machines, or of `only` one, started by the guard.
pub fn machines(home: &Home, only: Option<&str>, take_over: bool) -> io::Result<Child> {
    let words = ["mux", "run", "--home"].map(Into::into).into_iter();
    let only = only.into_iter().flat_map(|name| ["--".into(), name.into()]);
    let words: Vec<_> = words.chain([home.dir.clone().into()]).chain(only).collect();
    start(home, &words, take_over)
}

/// Start the guard where none runs and nobody else starts one just now.
/// `None`: there is nothing to do. The inner value is the child, which is
/// absent where the system started it for us.
#[allow(clippy::option_option)]
pub fn guard_once(home: &Home) -> io::Result<Option<Option<Child>>> {
    use pod_core::lock::{FileLock, Mode};
    let turn = home.file("guard-start.lock");
    let turn = FileLock::try_lock(&turn, Mode::Exclusive).map_err(|e| io::Error::other(e.to_string()))?;
    if turn.is_none() || home.held(Who::Guard) {
        return Ok(None);
    }
    let started = guard(home)?;
    // The next one looks for the guard's lock, so this turn lasts until it
    // is held, or the start failed.
    let mut started = started;
    for _ in 0..200 {
        let ended = started.as_mut().is_some_and(|child| !matches!(child.try_wait(), Ok(None)));
        if home.held(Who::Guard) || ended {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(Some(started))
}

/// Whether a guard has its lock within `bound`.
#[cfg(windows)]
fn held_within(home: &Home, bound: Duration) -> bool {
    let until = std::time::Instant::now() + bound;
    while !home.held(Who::Guard) {
        if std::time::Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

fn guard(home: &Home) -> io::Result<Option<Child>> {
    let words = guard_words(home);
    #[cfg(windows)]
    {
        // A process of a job may be able to leave the inner job and still be
        // in an outer one, so the child itself is asked.
        let mut child = start(home, &words, false)?;
        if !job::holds(&child) {
            return Ok(Some(child));
        }
        let _ = child.kill();
        let _ = child.wait();
        // PowerShell's yes is no proof: the guard's lock is.
        let why = match job::start_by_wmi(home, &words) {
            Ok(()) if held_within(home, Duration::from_secs(8)) => return Ok(None),
            Ok(()) => "it said yes, and no guard came".to_string(),
            Err(why) => why,
        };
        Log::of(home, "guard").say(&format!(
            "the starter's job of Windows lets no process leave, and WMI started none ({why}): the guard ends with \
             that job"
        ));
    }
    start(home, &words, false).map(Some)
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
    command(home, Path::new(program), guard_words(home)).exec()
}

#[cfg(windows)]
mod job {
    use std::io::Write;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::System::JobObjects::IsProcessInJob;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    use crate::mux::home::place::Home;

    const LIMIT: Duration = Duration::from_secs(20);

    /// Whether `child` is in any job; one whose job is not known is.
    pub fn holds(child: &Child) -> bool {
        let mut inside = 0;
        // SAFETY: the handle of a child that this process holds.
        let asked = unsafe { IsProcessInJob(child.as_raw_handle(), std::ptr::null_mut(), &mut inside) };
        asked == 0 || inside != 0
    }

    /// `'text'` of PowerShell.
    fn quoted(text: &str) -> String {
        format!("'{}'", text.replace('\'', "''"))
    }

    /// The script: WMI's own service makes the process, so it is nobody's
    /// child and in nobody's job. It gets this environment, read by the
    /// script itself, as a command line would show what is in it.
    pub(super) fn script(line: &str, dir: &str) -> String {
        format!(
            "$e = [string[]](Get-ChildItem env: | ForEach-Object {{ $_.Name + '=' + $_.Value }})\n\
             $s = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property \
             @{{ShowWindow=[uint16]0; CreateFlags=[uint32]8; EnvironmentVariables=$e}}\n\
             $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments \
             @{{CommandLine={}; CurrentDirectory={}; ProcessStartupInformation=$s}}\n\
             exit $r.ReturnValue\n",
            quoted(line),
            quoted(dir)
        )
    }

    pub fn start_by_wmi(home: &Home, words: &[std::ffi::OsString]) -> Result<(), String> {
        let program = std::env::current_exe().map_err(|e| e.to_string())?;
        let all = [program.into_os_string(), crate::detach::CHILD_FLAG.into()].into_iter().chain(words.iter().cloned());
        let line: Vec<String> = all.map(|w| pod_unit::quote::windows_word(&w.to_string_lossy())).collect();
        let script = script(&line.join(" "), &home.dir.to_string_lossy());
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let shell = format!(r"{system}\System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut child = Command::new(shell)
            .args(["-NoProfile", "-NonInteractive", "-Command", "-"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("PowerShell: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(script.as_bytes());
        }
        let until = Instant::now() + LIMIT;
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => return Err(format!("PowerShell gave {status}")),
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("PowerShell gave no answer".into());
                }
            }
        }
    }
}
