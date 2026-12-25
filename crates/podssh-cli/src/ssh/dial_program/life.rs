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
//! - On Windows it is in a job that ends with podssh's last handle of it, and
//!   it gets no console window (`CREATE_NO_WINDOW`): a mux has no console, so
//!   Windows would open one for it.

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
    /// `leads`: what [`prepare`] said of it.
    pub(super) fn of(child: Child, leads: bool) -> Life {
        Life {
            #[cfg(unix)]
            group: child.id().filter(|_| leads).and_then(|pid| i32::try_from(pid).ok()),
            #[cfg(windows)]
            job: child.raw_handle().filter(|_| leads).and_then(windows::job_of),
            child: Some(child),
        }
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
pub(super) fn prepare(cmd: &mut Command) -> bool {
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
pub(super) fn prepare(cmd: &mut Command) -> bool {
    cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    true
}

#[cfg(windows)]
mod windows {
    use std::os::windows::io::{FromRawHandle, OwnedHandle, RawHandle};

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// A job that ends `process`, and what it starts from now on, once its one
    /// handle closes: also when this process is killed. `None` where Windows
    /// refuses one; the program itself is then ended by its handle.
    pub(super) fn job_of(process: RawHandle) -> Option<OwnedHandle> {
        // SAFETY: a new job with no name, whose handle no child inherits.
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return None;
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
        tied.then_some(job)
    }
}
