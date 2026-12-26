//! The output of a command whose answer is its stdout (T-965): `keygen`,
//! `doctor`, `man`, `status`, `config import`, `agent list` and `update`;
//! since T-1046 also `health`, `ping`, `play`, `relay`, `job`, `net`,
//! `share`, `session`, `detached`, `containers`, `sftp`, `--help` and
//! `--version`.
//! A write that fails (a full disk, a device that refuses it) is said in one
//! line, and the command exits 74 (pod-core's `Class::IoErr`) where it would have exited 0;
//! a command that failed keeps its own code. A reader that went away
//! (`| head`) is no failure, as elsewhere in podssh (`job follow`, a unit's
//! print). One helper, so that no command checks its writes its own way.
//! Since T-1130 also `cp`, `mv` and `scp`, whose progress objects go to
//! stdout beside the checked writer ([`aside`]); and a command whose write
//! failed after it did something lasting (a job that runs) says so in its
//! own words, in place of the plain line ([`instead`]).

use std::cell::RefCell;
use std::io::{self, Write};

thread_local! {
    /// The first failed write to stdout made beside the checked writer.
    /// Thread-local: each command and its current-thread runtime run on the
    /// thread of [`deliver`], and two tests in one process never meet.
    static ASIDE: RefCell<Option<io::Error>> = const { RefCell::new(None) };
    /// The words that replace [`deliver`]'s line.
    static INSTEAD: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// A write to stdout outside the checked writer, as `cp`'s progress
/// objects: a failure counts as one of the answer's own. The first is kept.
pub fn aside(done: &io::Result<()>) {
    if let Err(e) = done {
        let kept = io::Error::new(e.kind(), podssh_ws::text::said(&e));
        ASIDE.with(|slot| {
            slot.borrow_mut().get_or_insert(kept);
        });
    }
}

/// The line that [`deliver`] says, when the output failed, in place of its
/// own: what the command left behind, as the id of a job that started, so
/// that the user can find it. The exit stays 74.
pub fn instead(line: String) {
    INSTEAD.with(|slot| *slot.borrow_mut() = Some(line));
}

/// Whether `e` is a failure of the output: a reader that went away is none.
pub fn failed(e: &io::Error) -> bool {
    e.kind() != io::ErrorKind::BrokenPipe
}

/// `out`, whose first failure is kept; each write after it fails at once,
/// so that a broken stdout is not written to again and again.
pub struct Checked<'a> {
    out: &'a mut dyn Write,
    failed: Option<io::Error>,
    /// Whether the command wrote any byte: a command that has no answer to
    /// give loses nothing at a closed stdout.
    wrote: bool,
}

impl<'a> Checked<'a> {
    pub fn new(out: &'a mut dyn Write) -> Self {
        Checked { out, failed: None, wrote: false }
    }

    fn kept<T>(&mut self, done: io::Result<T>) -> io::Result<T> {
        if let Err(e) = &done {
            if self.failed.is_none() {
                self.failed = Some(io::Error::new(e.kind(), podssh_ws::text::said(&e)));
            }
        }
        done
    }

    fn again(&self) -> Option<io::Error> {
        self.failed.as_ref().map(|e| io::Error::new(e.kind(), podssh_ws::text::said(&e)))
    }
}

impl Write for Checked<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(e) = self.again() {
            return Err(e);
        }
        self.wrote |= !buf.is_empty();
        let done = self.out.write(buf);
        self.kept(done)
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(e) = self.again() {
            return Err(e);
        }
        let done = self.out.flush();
        self.kept(done)
    }
}

/// Whether descriptor 1 was closed when the process started, as the
/// constructor of the binary read it before Rust's runtime put /dev/null
/// there (T-1234).
#[cfg(unix)]
static CLOSED_AT_START: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Reads descriptor 1 before Rust's runtime runs: the binary calls it from
/// its constructor. Elsewhere it is never called, and a closed stdout reads
/// as open.
#[cfg(unix)]
pub extern "C" fn note_stdout_at_start() {
    // SAFETY: F_GETFD only reads the table of descriptors; a closed one
    // fails with EBADF. No Rust state is touched before main but an atomic.
    if unsafe { libc::fcntl(libc::STDOUT_FILENO, libc::F_GETFD) } == -1 {
        CLOSED_AT_START.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Whether this process has no stdout: its descriptor closed (`>&-`), or no
/// handle on Windows. Rust's stdout takes each write there for done, so an
/// answer would be lost with exit 0 (T-983, T-1234). On Unix the runtime
/// puts /dev/null on a closed descriptor before `main`, so the state at the
/// start is asked too: a later read alone sees /dev/null.
pub(crate) fn stdout_closed() -> bool {
    #[cfg(unix)]
    let closed = CLOSED_AT_START.load(std::sync::atomic::Ordering::Relaxed)
        // SAFETY: as above.
        || unsafe { libc::fcntl(libc::STDOUT_FILENO, libc::F_GETFD) } == -1;
    #[cfg(windows)]
    let closed = {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
        // SAFETY: a read of this process's standard handle.
        let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        handle.is_null() || handle == INVALID_HANDLE_VALUE
    };
    #[cfg(not(any(unix, windows)))]
    let closed = false;
    closed
}

/// Run `command` with `out` checked, then flush it: the command's code, or
/// 74 with one line when its output could not be written.
pub fn deliver(
    verb: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    command: impl FnOnce(&mut dyn Write, &mut dyn Write) -> i32,
) -> i32 {
    // A slot of an earlier command on this thread says nothing of this one.
    ASIDE.with(|slot| slot.borrow_mut().take());
    INSTEAD.with(|slot| slot.borrow_mut().take());
    let mut checked = Checked::new(out);
    let code = command(&mut checked, err);
    let _ = checked.flush();
    // Rust's stdout reports no error at a closed descriptor: say it here,
    // where the command wrote an answer, and `out` is the process's stdout.
    if checked.failed.is_none() && checked.wrote && stdout_closed() {
        checked.failed = Some(io::Error::other("stdout is closed"));
    }
    let aside = ASIDE.with(|slot| slot.borrow_mut().take());
    let instead = INSTEAD.with(|slot| slot.borrow_mut().take());
    // A reader that went away is no failure, wherever it was seen.
    match checked.failed.into_iter().chain(aside).find(failed) {
        None => code,
        Some(e) => {
            let line = instead.unwrap_or_else(|| {
                format!("podssh {verb}: the output could not be written: {}", podssh_ws::text::said(&e))
            });
            let _ = writeln!(err, "{line}");
            if code == 0 {
                crate::exitmap::ioerr()
            } else {
                code
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sink that takes `room` bytes, then fails each write with `kind`.
    struct Full {
        room: usize,
        kind: io::ErrorKind,
        writes: usize,
    }

    impl Write for Full {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.writes += 1;
            if self.room == 0 {
                return Err(io::Error::new(self.kind, "No space left on device (os error 28)"));
            }
            let n = buf.len().min(self.room);
            self.room -= n;
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Each case: what the command returns, the sink's failure, and the
    /// code and the line that follow.
    #[test]
    fn a_failed_write_is_said_once_and_exits_74_where_the_command_succeeded() {
        let cases: [(i32, Option<io::ErrorKind>, i32, Option<&str>); 6] = [
            (0, None, 0, None),
            (1, None, 1, None),
            (0, Some(io::ErrorKind::StorageFull), 74, Some("podssh keygen: the output could not be written: No space")),
            (0, Some(io::ErrorKind::Other), 74, Some("the output could not be written")),
            (1, Some(io::ErrorKind::StorageFull), 1, Some("the output could not be written")),
            (0, Some(io::ErrorKind::BrokenPipe), 0, None),
        ];
        for (returned, kind, code, line) in cases {
            let room = if kind.is_some() { 3 } else { usize::MAX };
            let mut sink = Full { room, kind: kind.unwrap_or(io::ErrorKind::Other), writes: 0 };
            let mut err = Vec::new();
            let got = deliver("keygen", &mut sink, &mut err, |out, _| {
                for _ in 0..5 {
                    let _ = writeln!(out, "a line of the answer");
                }
                returned
            });
            let said = String::from_utf8(err).unwrap();
            assert_eq!(got, code, "{kind:?}: {said}");
            match line {
                Some(line) => {
                    assert!(said.contains(line), "{kind:?}: {said}");
                    assert_eq!(said.lines().count(), 1, "said once: {said}");
                    assert!(!said.contains("os error"), "{said}");
                }
                None => assert!(said.is_empty(), "{kind:?}: {said}"),
            }
            if kind.is_some() {
                assert!(sink.writes <= 2, "the sink was not written to again after it failed: {}", sink.writes);
            }
        }
    }

    /// A write beside the checked writer counts as the answer's own, and a
    /// command's own words replace the plain line, once (T-1130). Each
    /// case: the failure beside, the words instead, the code returned; the
    /// code and the line that follow.
    #[test]
    fn a_write_beside_counts_and_a_command_s_own_words_replace_the_line() {
        fn full() -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::StorageFull, "No space left on device (os error 28)"))
        }
        fn gone() -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "Broken pipe (os error 32)"))
        }
        type Beside = fn() -> io::Result<()>;
        let (full, gone): (Beside, Beside) = (full, gone);
        // The failure beside, the words instead, the code given, the code
        // and the line that follow.
        type Case<'a> = (Option<Beside>, Option<&'a str>, i32, i32, Option<&'a str>);
        let cases: [Case; 6] = [
            (None, None, 0, 0, None),
            (Some(full), None, 0, 74, Some("podssh cp: the output could not be written: No space left on device")),
            (Some(full), None, 70, 70, Some("podssh cp: the output could not be written")),
            (Some(gone), None, 0, 0, None),
            (Some(full), Some("podssh job: job 1a2b3c4d runs on h"), 0, 74, Some("podssh job: job 1a2b3c4d runs on h")),
            // Words with no failure are no line.
            (None, Some("podssh job: job 1a2b3c4d runs on h"), 0, 0, None),
        ];
        for (beside, words, returned, code, line) in cases {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let got = deliver("cp", &mut out, &mut err, |_, _| {
                if let Some(beside) = beside {
                    aside(&beside());
                }
                if let Some(words) = words {
                    instead(words.to_string());
                }
                returned
            });
            let said = String::from_utf8(err).unwrap();
            assert_eq!(got, code, "{said}");
            match line {
                Some(line) => {
                    assert!(said.contains(line), "{said}");
                    assert_eq!(said.lines().count(), 1, "said once: {said}");
                    assert!(!said.contains("os error"), "{said}");
                }
                None => assert!(said.is_empty(), "{said}"),
            }
        }
        // Nothing stays for the next command of the thread.
        let mut err = Vec::new();
        assert_eq!(deliver("cp", &mut Vec::new(), &mut err, |_, _| 0), 0);
        assert!(err.is_empty());
    }
}
