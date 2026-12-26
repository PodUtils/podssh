//! Windows: a process that outlives this one, with no handle that it was not
//! given, also where the job of this one ends each of its processes and lets
//! none leave (an agent's tool, a CI's step).
//!
//! It inherits nothing. A shell that has a pipe as its output hands that pipe
//! to each program that it starts, also to one whose own output it sends to
//! `nul`; a process that kept it would hold a reader of the shell's output
//! for as long as it lives. So the new process asks for what is meant for it
//! on a named pipe that this user alone may open ([`gift`]): the environment,
//! the directory, and the streams, which are copied into it. Nothing of these
//! is on a command line or in a file.
//!
//! It is started in the first way that works:
//!
//! 1. Directly, out of the job where the job allows it
//!    (`CREATE_BREAKAWAY_FROM_JOB`).
//! 2. By WMI ([`wmi`]): its service makes the process, which is then in no job
//!    of this one's.
//! 3. Directly and in the job, with a line that says so: it ends with the job.
//!
//! No way opens a window: a console is shared with the starter, or there is
//! none (`CREATE_NO_WINDOW`, `DETACHED_PROCESS`).

mod gift;
mod wmi;

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::ptr::null;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::JobObjects::IsProcessInJob;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetCurrentProcess, GetExitCodeProcess, ResumeThread, TerminateProcess, WaitForSingleObject,
    CREATE_BREAKAWAY_FROM_JOB, CREATE_SUSPENDED, INFINITE, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};

pub use gift::take;

/// The first word of a process that was started here; the name of the pipe that
/// has its environment and streams follows.
pub const GIVEN_FLAG: &str = "--detach-given";
/// `ERROR_ACCESS_DENIED`: a job that allows no breakaway.
const DENIED: i32 = 5;

/// A stream of the new process.
pub enum Stream {
    Null,
    /// The one of this process.
    Own,
    Given(OwnedHandle),
}

/// In the order of a process: stdin, stdout, stderr.
pub type Streams = [Stream; 3];

/// A process that was started by either way.
pub struct Away {
    process: OwnedHandle,
    pid: u32,
}

impl From<Child> for Away {
    fn from(child: Child) -> Away {
        Away { pid: child.id(), process: child.into() }
    }
}

impl Away {
    pub fn id(&self) -> u32 {
        self.pid
    }

    /// Its end, waited for.
    pub fn wait(&self) -> io::Result<ExitStatus> {
        self.within(INFINITE)?.ok_or_else(|| io::Error::other("the wait ended before the process"))
    }

    /// Its end, where it ended.
    pub fn try_wait(&self) -> io::Result<Option<ExitStatus>> {
        self.within(0)
    }

    fn within(&self, ms: u32) -> io::Result<Option<ExitStatus>> {
        let process = self.process.as_raw_handle();
        // SAFETY: the process's handle, open as long as `self`.
        match unsafe { WaitForSingleObject(process, ms) } {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => return Ok(None),
            _ => return Err(io::Error::last_os_error()),
        }
        let mut code = 0;
        // SAFETY: as above; `code` takes the exit code.
        if unsafe { GetExitCodeProcess(process, &mut code) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Some(ExitStatus::from_raw(code)))
    }

    pub fn kill(&self) -> io::Result<()> {
        // SAFETY: as above.
        if unsafe { TerminateProcess(self.process.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

/// Start `cmd`, whose program is an absolute path of this binary, with
/// `streams` in the place of the command's own. `flags` are the creation
/// flags of a direct start. `note` hears which other way it took, and why.
pub fn start(cmd: &mut Command, streams: Streams, flags: u32, note: &mut dyn FnMut(&str)) -> io::Result<Away> {
    match given(cmd, &streams, flags, note) {
        Ok(away) => Ok(away),
        // A host with no named pipes, or a word that is no text: as any
        // program starts another.
        Err(why) => {
            note(&format!("the run is maybe in the job of this program, and ends with it then ({why})"));
            plain(cmd, streams, flags)
        }
    }
}

fn given(cmd: &Command, streams: &Streams, flags: u32, note: &mut dyn FnMut(&str)) -> Result<Away, String> {
    let mut gift = gift::Gift::new().map_err(|e| format!("the pipe to it: {}", podssh_ws::text::said(&e)))?;
    let words = std::iter::once(cmd.get_program()).chain(cmd.get_args());
    let words: Option<Vec<String>> = words.map(|word| word.to_str().map(pod_unit::quote::windows_word)).collect();
    let words = words.ok_or("a word of its command line is not Unicode")?;
    let line = |gift: &gift::Gift| {
        let name = pod_unit::quote::windows_word(gift.name());
        let own = [words[0].as_str(), GIVEN_FLAG, name.as_str()];
        own.into_iter().chain(words[1..].iter().map(String::as_str)).collect::<Vec<_>>().join(" ")
    };
    let away = made(&line, &mut gift, flags, note).map_err(|e| podssh_ws::text::said(&e))?;
    gift.give(&away, cmd, streams, flags, LIMIT).inspect_err(|_| {
        let _ = away.kill();
    })?;
    Ok(away)
}

/// The process of `line`, by the first way that works; it asks on `gift`.
fn made(
    line: &dyn Fn(&gift::Gift) -> String,
    gift: &mut gift::Gift,
    flags: u32,
    note: &mut dyn FnMut(&str),
) -> io::Result<Away> {
    // SAFETY: the pseudo-handle of this process.
    if !in_job(unsafe { GetCurrentProcess() }) {
        return create(&line(gift), flags, |_| true).map(|(away, _)| away);
    }
    // It can leave the inner job and still be in an outer one, so it is asked
    // before it runs.
    match create(&line(gift), flags | CREATE_BREAKAWAY_FROM_JOB, |process| !in_job(process)) {
        Ok((away, true)) => return Ok(away),
        Ok((_, false)) => {}
        Err(e) if e.raw_os_error() == Some(DENIED) => {}
        Err(e) => return Err(e),
    }
    let by_wmi = wmi::create(line(gift), LIMIT)
        .and_then(|pid| gift::hold(pid).map_err(|e| format!("its process: {}", podssh_ws::text::said(&e))));
    match by_wmi {
        Ok(away) => {
            note("the caller's job of Windows lets no process leave it, so WMI started this run, outside of that job");
            Ok(away)
        }
        Err(why) => {
            // WMI can start the process after its limit. That one finds no pipe
            // of its name any more and ends ([`gift::take`]), and never asks
            // in the place of this one.
            *gift = gift::Gift::new()?;
            let (away, _) = create(&line(gift), flags, |_| true)?;
            note(&format!(
                "the caller's job of Windows allows no process to leave it, and WMI started none ({why}): the run ends \
                 with that job"
            ));
            Ok(away)
        }
    }
}

/// The process of `line`, which inherits nothing, and what `good` says of it
/// before its first step; one that is not good never runs.
fn create(line: &str, flags: u32, good: impl FnOnce(HANDLE) -> bool) -> io::Result<(Away, bool)> {
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    // It has no stream yet. Without this flag Windows gives a program that shares
    // the console a copy of each stream of its starter, also where it inherits
    // nothing: such a copy would hold the reader of the starter's output.
    let how =
        STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, dwFlags: STARTF_USESTDHANDLES, ..Default::default() };
    let mut made = PROCESS_INFORMATION::default();
    // SAFETY: a line with its NUL that the call may change, and two structures
    // that live through it; no handle is inherited.
    let ok = unsafe {
        CreateProcessW(
            null(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            flags | CREATE_SUSPENDED,
            null(),
            null(),
            &how,
            &mut made,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the two handles of the call, owned here alone.
    let (process, thread) =
        unsafe { (OwnedHandle::from_raw_handle(made.hProcess), OwnedHandle::from_raw_handle(made.hThread)) };
    let away = Away { process, pid: made.dwProcessId };
    let good = good(away.process.as_raw_handle());
    if !good {
        away.kill()?;
    // SAFETY: the thread of the new process, which waits.
    } else if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
        let why = io::Error::last_os_error();
        away.kill()?;
        return Err(why);
    }
    Ok((away, good))
}

fn plain(cmd: &mut Command, streams: Streams, flags: u32) -> io::Result<Away> {
    let [stdin, stdout, stderr] = streams.map(|stream| match stream {
        Stream::Null => Stdio::null(),
        Stream::Own => Stdio::inherit(),
        Stream::Given(handle) => handle.into(),
    });
    super::child::keep_each_handle();
    cmd.stdin(stdin).stdout(stdout).stderr(stderr);
    let child = match cmd.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
        Err(e) if e.raw_os_error() == Some(DENIED) => cmd.creation_flags(flags).spawn(),
        started => started,
    };
    // The command holds this process's copies of the streams, whose end a
    // reader waits for.
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Ok(child?.into())
}

/// Whether `process` is in any job; one that is not known is.
fn in_job(process: HANDLE) -> bool {
    let mut inside = 0;
    // SAFETY: a handle of a process that the caller holds, and no job named.
    let asked = unsafe { IsProcessInJob(process, std::ptr::null_mut(), &mut inside) };
    asked == 0 || inside != 0
}

/// How long WMI has to start the process, and that one to ask for its streams.
const LIMIT: Duration = Duration::from_secs(15);

#[cfg(test)]
mod tests;
