//! What a new process gets of its starter: on a named pipe with
//! a random name, whose access list holds this user alone, the starter says
//! the environment, the directory and the streams, which it copied into the
//! new process before. A stream that is a console is not copied: the new
//! process joins the starter's console and opens it. It joins it too where a
//! program that is started directly would share it, so a prompt is answered
//! there whichever way started the process. Each end checks the other: the starter takes the process that it
//! started and no other, and that one a pipe of this user alone.
//!
//! The words: a length of 4 bytes, then UTF-16 with a NUL after each of the
//! starter's pid (0: its console is not for the new process), stdin, stdout, stderr, the directory, and each NAME=VALUE.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    DuplicateHandle, SetLastError, DUPLICATE_SAME_ACCESS, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_OUTBOUND, SECURITY_IDENTIFICATION, SYNCHRONIZE,
};
use windows_sys::Win32::System::Console::{
    AttachConsole, GetConsoleMode, GetStdHandle, SetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_NOWAIT, PIPE_REJECT_REMOTE_CLIENTS,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, CREATE_NEW_CONSOLE, CREATE_NO_WINDOW, DETACHED_PROCESS, PROCESS_DUP_HANDLE,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

use super::{Away, Stream, Streams, GIVEN_FLAG};
use crate::mux::win_pipe::{served_by_this_user, OwnerOnly};

const WHICH: [u32; 3] = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
/// In the place of a stream's handle.
const NULL: &str = "null";
const CONSOLE: &str = "console";
/// More than an environment (32767 characters a variable) and a path ever hold.
const MOST: u64 = 16 << 20;

/// The process `pid`, held so that its number stays its own.
pub(super) fn hold(pid: u32) -> io::Result<Away> {
    let rights = PROCESS_DUP_HANDLE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | SYNCHRONIZE;
    // SAFETY: the handle is checked, and owned by the value below.
    let process = unsafe { OpenProcess(rights, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: opened above.
    Ok(Away { process: unsafe { OwnedHandle::from_raw_handle(process) }, pid })
}

/// The starter's end.
pub(super) struct Gift {
    name: String,
    pipe: File,
}

impl Gift {
    pub(super) fn new() -> io::Result<Gift> {
        let name = format!(r"\\.\pipe\podssh-start-{:032x}", rand::random::<u128>());
        let mut owner = OwnerOnly::new()?;
        let wide: Vec<u16> = OsStr::new(&name).encode_wide().chain([0]).collect();
        // Room for all of it, so that a write waits for no reader; the wait
        // for a client is this file's own, with its limit.
        // SAFETY: a name with its NUL, and attributes that live through the call.
        let pipe = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_OUTBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                1 << 20,
                0,
                0,
                &owner.attributes(),
            )
        };
        if pipe == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: made above, owned here.
        Ok(Gift { name, pipe: unsafe { File::from_raw_handle(pipe) } })
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// Give `to` what `cmd` and `streams` say, once it asks.
    /// `flags` are those of a direct start.
    pub(super) fn give(
        mut self,
        to: &Away,
        cmd: &Command,
        streams: &Streams,
        flags: u32,
        limit: Duration,
    ) -> Result<(), String> {
        self.asked(to, limit)?;
        let mut words: Vec<OsString> = vec![OsString::new()];
        for (stream, which) in streams.iter().zip(WHICH) {
            words.push(
                copied(stream, which, to).map_err(|e| format!("a stream: {}", podssh_ws::text::said(&e)))?.into(),
            );
        }
        let joins = shares_console(flags) || words.iter().any(|word| word == CONSOLE);
        words[0] = if joins { std::process::id() } else { 0 }.to_string().into();
        let dir = cmd.get_current_dir().map(PathBuf::from).map_or_else(std::env::current_dir, Ok);
        words.push(dir.map(PathBuf::into_os_string).unwrap_or_default());
        words.extend(environment(cmd));
        let bytes = encode(&words);
        let sent = self.pipe.write(&bytes).map_err(|e| format!("its pipe: {}", podssh_ws::text::said(&e)))?;
        // One write that never waits takes all of it or nothing.
        if sent == bytes.len() {
            Ok(())
        } else {
            Err(format!("its pipe took {sent} of {} bytes", bytes.len()))
        }
    }

    /// Until `to`, and nobody else, is at the other end.
    fn asked(&self, to: &Away, limit: Duration) -> Result<(), String> {
        let (pipe, until) = (self.pipe.as_raw_handle(), Instant::now() + limit);
        loop {
            // SAFETY: this end of the pipe, in the mode that never waits.
            let came = unsafe {
                SetLastError(0);
                ConnectNamedPipe(pipe, std::ptr::null_mut())
            };
            if came == 0 && io::Error::last_os_error().raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) {
                break;
            }
            if let Ok(Some(status)) = to.try_wait() {
                return Err(format!("the process ended first: {status}"));
            }
            if Instant::now() > until {
                return Err(format!("the process did not ask for its streams within {} s", limit.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut pid = 0;
        // SAFETY: as above; `pid` takes the number.
        if unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) } == 0 || pid != to.id() {
            return Err(format!("process {pid} asked in its place"));
        }
        Ok(())
    }
}

/// Whether a program that is started with `flags` shares its starter's console.
fn shares_console(flags: u32) -> bool {
    flags & (CREATE_NEW_CONSOLE | CREATE_NO_WINDOW | DETACHED_PROCESS) == 0
}

/// The word for a stream, which is now in `to` where it is a handle.
fn copied(stream: &Stream, which: u32, to: &Away) -> io::Result<String> {
    let from = match stream {
        Stream::Null => return Ok(NULL.into()),
        Stream::Given(handle) => handle.as_raw_handle(),
        // SAFETY: no precondition.
        Stream::Own => unsafe { GetStdHandle(which) },
    };
    if from.is_null() || from == INVALID_HANDLE_VALUE {
        return Ok(NULL.into());
    }
    let mut mode = 0;
    // SAFETY: a handle of this process; only a console has a mode.
    if unsafe { GetConsoleMode(from, &mut mode) } != 0 {
        return Ok(CONSOLE.into());
    }
    let mut there: HANDLE = std::ptr::null_mut();
    // SAFETY: a handle of this process, copied into one that `to` holds; no
    // child of that one inherits it.
    let made = unsafe {
        DuplicateHandle(GetCurrentProcess(), from, to.process.as_raw_handle(), &mut there, 0, 0, DUPLICATE_SAME_ACCESS)
    };
    if made == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok((there as usize).to_string())
    }
}

/// The environment that `cmd` gives: this process's, with its changes. The
/// hidden variables of a drive (`=C:`) stay here, as `set` cannot set them.
fn environment(cmd: &Command) -> Vec<OsString> {
    let changed = |name: &OsStr| cmd.get_envs().any(|(key, _)| key.eq_ignore_ascii_case(name));
    let kept = std::env::vars_os().filter(|(name, _)| !changed(name));
    let new = cmd.get_envs().filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())));
    let all = kept.chain(new).filter(|(name, _)| !name.is_empty() && !name.to_string_lossy().contains('='));
    all.map(|(mut word, value)| {
        word.push("=");
        word.push(value);
        word
    })
    .collect()
}

fn encode(words: &[OsString]) -> Vec<u8> {
    let text: Vec<u8> =
        words.iter().flat_map(|word| word.encode_wide().chain([0])).flat_map(u16::to_le_bytes).collect();
    let mut bytes = (text.len() as u32).to_le_bytes().to_vec();
    bytes.extend(text);
    bytes
}

fn decode(bytes: &[u8]) -> Option<Vec<OsString>> {
    let (length, text) = bytes.split_first_chunk::<4>()?;
    if u32::from_le_bytes(*length) as usize != text.len() || !text.len().is_multiple_of(2) {
        return None;
    }
    let units: Vec<u16> = text.as_chunks::<2>().0.iter().map(|two| u16::from_le_bytes(*two)).collect();
    let words = units.strip_suffix(&[0])?.split(|unit| *unit == 0);
    Some(words.map(OsString::from_wide).collect())
}

/// At the start of the program, before any thread: `args` as they are, or,
/// where [`super::start`] started this process, without the words that say so, and with the
/// environment, the directory and the streams of its starter. A process whose
/// starter is gone ends here: nobody waits for it, and nobody reads a line.
pub fn take(mut args: Vec<OsString>) -> Vec<OsString> {
    if args.first().is_none_or(|word| word != GIVEN_FLAG) || args.len() < 2 {
        return args;
    }
    if taken(&args[1]).is_none() {
        std::process::exit(crate::exitmap::sysexits::EX_TEMPFAIL);
    }
    args.drain(..2);
    args
}

fn taken(name: &OsStr) -> Option<()> {
    // A server that is another's may ask who this is, and not act as it.
    let pipe = std::fs::OpenOptions::new().read(true).security_qos_flags(SECURITY_IDENTIFICATION).open(name).ok()?;
    if !served_by_this_user(&pipe).ok()? {
        return None;
    }
    let mut bytes = Vec::new();
    pipe.take(MOST).read_to_end(&mut bytes).ok()?;
    let words = decode(&bytes)?;
    let [starter, streams @ .., _] = words.get(..5)? else { return None };
    let dir = &words[4];
    let starter = starter.to_str()?.parse().ok()?;
    if starter != 0 {
        // SAFETY: no precondition; one that fails leaves the console that this
        // process shares already, or none, and its streams open below as none.
        unsafe { AttachConsole(starter) };
    }
    for (word, which) in streams.iter().zip(WHICH) {
        let handle = stream(word.to_str()?, which)?;
        // SAFETY: a handle that this process has for its whole life.
        unsafe { SetStdHandle(which, handle) };
    }
    // SAFETY: before any thread of this program.
    unsafe {
        for (name, _) in std::env::vars_os() {
            std::env::remove_var(name);
        }
        for word in &words[5..] {
            let wide: Vec<u16> = word.encode_wide().collect();
            let at = wide.iter().position(|unit| *unit == u16::from(b'='))?;
            std::env::set_var(OsString::from_wide(&wide[..at]), OsString::from_wide(&wide[at + 1..]));
        }
    }
    // One that went meanwhile leaves the system's.
    let _ = std::env::set_current_dir(dir);
    Some(())
}

/// The handle that a word of a stream names.
fn stream(word: &str, which: u32) -> Option<HANDLE> {
    let open = |path: &str| {
        let both = which != STD_INPUT_HANDLE || path == "CONIN$";
        std::fs::OpenOptions::new().read(true).write(both).open(path).ok()
    };
    match word {
        NULL => {}
        CONSOLE => {
            if let Some(console) = open(if which == STD_INPUT_HANDLE { "CONIN$" } else { "CONOUT$" }) {
                return Some(console.into_raw_handle());
            }
        }
        handle => return Some(handle.parse::<usize>().ok()? as HANDLE),
    }
    Some(open("NUL")?.into_raw_handle())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each word comes back as it went, also one that is no Unicode; bytes
    /// that are cut, or that are too many, are none.
    #[test]
    fn the_words_come_back_whole_or_not_at_all() {
        let words: Vec<OsString> = vec!["7".into(), "".into(), "a=b c".into(), OsString::from_wide(&[0xd800, 0x41])];
        let bytes = encode(&words);
        assert_eq!(decode(&bytes), Some(words));
        for bad in [&bytes[..bytes.len() - 2], &bytes[..3], &[]] {
            assert_eq!(decode(bad), None, "{} bytes", bad.len());
        }
        let more = [&bytes[..], &[0, 0]].concat();
        assert_eq!(decode(&more), None);
    }

    /// The changes of the command win over this process's variables, whatever
    /// the case of their names, as Windows has one variable for both.
    #[test]
    fn the_environment_is_this_ones_with_the_changes_of_the_command() {
        let mut cmd = Command::new("x");
        cmd.env("podssh_given_new", "1=2").env_remove("path");
        let all = environment(&cmd);
        assert!(all.contains(&"podssh_given_new=1=2".into()));
        assert!(!all.iter().any(|word| word.to_string_lossy().to_ascii_uppercase().starts_with("PATH=")));
        assert!(all.iter().any(|word| word.to_string_lossy().to_ascii_uppercase().starts_with("SYSTEMROOT=")));
        assert!(all.iter().all(|word| !word.to_string_lossy().starts_with('=')));
    }

    /// Without its flag the words stay as they are.
    #[test]
    fn a_plain_start_is_left_alone() {
        for words in [vec![], vec!["mux".into(), "start".into()], vec![GIVEN_FLAG.into()]] {
            assert_eq!(take(words.clone()), words);
        }
    }
}
