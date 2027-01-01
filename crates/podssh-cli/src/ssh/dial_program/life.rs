//! The life of a program that is a way: it ends with its connection and with
//! podssh, however podssh ends, and so does what it started.
//!
//! - On Linux the kernel kills it when podssh dies (`PR_SET_PDEATHSIG`), also
//!   by a SIGKILL. What it started itself sees the end of its stdin then, as
//!   on another Unix the program does.
//! - With no terminal, and for a run in the background, it leads a session of
//!   its own, so that its whole group ends at once. A run at a terminal keeps
//!   it in the terminal's group, or a program that asks for a password there
//!   would be stopped.
//! - On Windows it is in a job that ends with podssh's last handle of it, from
//!   before its first step: it starts suspended, so that no child of it can be
//!   outside of the job. It gets no console window: a mux
//!   has no console, so Windows would open one for it.

use std::process::ExitStatus;
use std::time::Duration;

use tokio::process::{Child, ChildStderr, Command};

pub(super) struct Life {
    /// There until the drop.
    child: Option<Child>,
    #[cfg(unix)]
    group: Option<i32>,
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
}

impl Life {
    /// `leads`: what [`prepare`] said of it. On Windows the program runs from
    /// here on; where it cannot, it is ended.
    pub(super) fn of(child: Child, leads: bool) -> std::io::Result<Life> {
        #[cfg(windows)]
        let job = {
            let process = child.raw_handle().ok_or_else(|| std::io::Error::other("it ended at once"))?;
            let job = if leads { windows::job_of(process)? } else { None };
            windows::resume(process)?;
            job
        };
        Ok(Life {
            #[cfg(unix)]
            group: child.id().filter(|_| leads).and_then(|pid| i32::try_from(pid).ok()),
            #[cfg(windows)]
            job,
            child: Some(child),
        })
    }

    pub(super) fn stderr(&mut self) -> Option<ChildStderr> {
        self.child.as_mut()?.stderr.take()
    }

    /// Until the program exits with a status that is no success.
    pub(super) async fn fails(&mut self) {
        if let Some(child) = &mut self.child {
            if child.wait().await.is_ok_and(|status| !status.success()) {
                return;
            }
        }
        std::future::pending().await
    }

    /// Its status, within `wait`.
    pub(super) async fn exited(&mut self, wait: Duration) -> Option<ExitStatus> {
        tokio::time::timeout(wait, self.child.as_mut()?.wait()).await.ok()?.ok()
    }

    /// End it now, with what it started.
    pub(super) fn end(&mut self) {
        #[cfg(unix)]
        if let Some(group) = self.group.take() {
            // SAFETY: a signal to the group that the child leads. Nobody else
            // has its number: the child is not reaped yet, or was a moment ago.
            unsafe { libc::killpg(group, libc::SIGKILL) };
        }
        #[cfg(windows)]
        drop(self.job.take());
        if let Some(child) = &mut self.child {
            let _ = child.start_kill();
        }
    }
}

impl Drop for Life {
    fn drop(&mut self) {
        self.end();
        // It is waited for, so that no zombie stays. With no runtime podssh
        // ends itself, and the system takes it.
        if let (Some(mut child), Ok(runtime)) = (self.child.take(), tokio::runtime::Handle::try_current()) {
            runtime.spawn(async move {
                let _ = child.wait().await;
            });
        }
    }
}

/// How `cmd` starts; whether what it starts can be ended with it.
#[cfg(unix)]
pub(super) fn prepare(cmd: &mut Command, _carrier: bool) -> bool {
    let leads = crate::detach::is_child() || !has_terminal();
    // SAFETY: getpid has no preconditions.
    let parent = unsafe { libc::getpid() };
    // SAFETY: only calls that are safe between fork and exec, and no memory of
    // the parent beside two plain values.
    unsafe {
        cmd.pre_exec(move || {
            if leads {
                libc::setsid();
            }
            #[cfg(target_os = "linux")]
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            // A parent that died before that line sends no signal any more.
            if libc::getppid() != parent {
                return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    leads
}

/// Whether a person can answer the program at this process's terminal.
#[cfg(unix)]
fn has_terminal() -> bool {
    use std::os::unix::fs::OpenOptionsExt;
    let mut open = std::fs::OpenOptions::new();
    open.read(true).write(true).custom_flags(libc::O_NOCTTY).open("/dev/tty").is_ok()
}

#[cfg(windows)]
pub(super) fn prepare(cmd: &mut Command, carrier: bool) -> bool {
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED, DETACHED_PROCESS};
    // A pipe-only carrier needs no console host. Keep the hidden console
    // for existing helpers which may use console APIs.
    let console = if carrier { DETACHED_PROCESS } else { CREATE_NO_WINDOW };
    cmd.creation_flags(console | CREATE_SUSPENDED);
    true
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::os::windows::io::{FromRawHandle, OwnedHandle, RawHandle};

    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtResumeProcess(process: HANDLE) -> i32;
    }

    /// Let `process` run, which was started suspended. The handle of its
    /// thread, which `ResumeThread` asks for, stays in the standard library.
    pub(super) fn resume(process: RawHandle) -> io::Result<()> {
        // SAFETY: the handle of a child of this process, with each right.
        match unsafe { NtResumeProcess(process) } {
            0.. => Ok(()),
            status => Err(io::Error::other(format!("Windows did not let it run (status 0x{status:08x})"))),
        }
    }

    /// A job that ends `process`, and what it starts from now on, once its one
    /// handle closes: also when this process is killed. `None` where the job of
    /// this process allows no other one inside it; the program itself is then
    /// ended by its handle.
    pub(super) fn job_of(process: RawHandle) -> io::Result<Option<OwnedHandle>> {
        // SAFETY: a new job with no name, whose handle no child inherits.
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the handle made above, owned here alone.
        let job = unsafe { OwnedHandle::from_raw_handle(raw) };
        // SAFETY: a zeroed limit is a valid value; one flag is set.
        let mut limit: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        let at = (&limit as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast();
        // SAFETY: the job, its limit with its size, and the child's handle.
        let tied = unsafe {
            SetInformationJobObject(raw, JobObjectExtendedLimitInformation, at, size) != 0
                && AssignProcessToJobObject(raw, process) != 0
        };
        if tied {
            return Ok(Some(job));
        }
        match io::Error::last_os_error() {
            e if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => Ok(None),
            e => Err(e),
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::os::windows::io::{AsRawHandle, BorrowedHandle};

    use windows_sys::Win32::System::JobObjects::IsProcessInJob;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

    use super::*;

    /// The program does not run before it is in the job, so that nothing that it
    /// starts is outside of it.
    #[tokio::test]
    async fn a_program_is_in_its_job_before_its_first_step() {
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/d", "/c", "exit 7"]);
        let leads = prepare(&mut cmd, true);
        let mut child = cmd.spawn().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(child.try_wait().unwrap().is_none(), "it ran before it was in a job");
        let process = child.raw_handle().unwrap();
        let mut life = Life::of(child, leads).unwrap();
        let mut inside = 0;
        // SAFETY: the handles of the child and of its job, both open in `life`.
        let asked = unsafe { IsProcessInJob(process, life.job.as_ref().expect("a job").as_raw_handle(), &mut inside) };
        assert!(asked != 0 && inside != 0, "it is not in its job");
        assert_eq!(life.exited(Duration::from_secs(20)).await.and_then(|status| status.code()), Some(7));
    }

    /// One that is given up before it ran is ended, and does not wait for ever.
    #[tokio::test]
    async fn a_program_that_never_ran_is_ended() {
        let mut cmd = Command::new("cmd.exe");
        // As each program of a way is started.
        cmd.args(["/d", "/c", "exit 7"]).kill_on_drop(true);
        prepare(&mut cmd, true);
        let child = cmd.spawn().unwrap();
        // SAFETY: the child's handle, open until the copy is made.
        let process = unsafe { BorrowedHandle::borrow_raw(child.raw_handle().unwrap()) }.try_clone_to_owned().unwrap();
        drop(child);
        let mut code = 7;
        // SAFETY: the copy of the handle; `code` takes the exit code.
        let waited = unsafe { WaitForSingleObject(process.as_raw_handle(), 20_000) };
        unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) };
        assert!(waited == 0 && code != 7, "wait {waited}, code {code}");
    }
}
