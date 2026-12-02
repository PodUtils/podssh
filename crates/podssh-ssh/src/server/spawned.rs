//! A program of a session as serve holds it (T-1074): its own child, or
//! one that serve's helper started, whose end comes on the helper's socket.
//! Each path of a session (pipes, a pty, serve's line discipline, a kept
//! shell) waits, kills and reads it the same way.

use std::io;
use std::process::ExitStatus;

use tokio::io::{AsyncRead, AsyncWrite};

/// A writer of a child's stdin, and a reader of its stdout or stderr.
pub(super) type Writer = Box<dyn AsyncWrite + Send + Unpin>;
pub(super) type Reader = Box<dyn AsyncRead + Send + Unpin>;

pub(super) enum Spawned {
    /// serve's own child, with `NoNewPrivs` as serve has it.
    Local(tokio::process::Child),
    /// A child of serve's helper, with no `NoNewPrivs`.
    #[cfg(target_os = "linux")]
    Helper(super::privsep::Child),
}

impl From<tokio::process::Child> for Spawned {
    fn from(child: tokio::process::Child) -> Spawned {
        Spawned::Local(child)
    }
}

impl Spawned {
    /// Its pid while it runs.
    pub(super) fn id(&self) -> Option<u32> {
        match self {
            Spawned::Local(child) => child.id(),
            #[cfg(target_os = "linux")]
            Spawned::Helper(child) => child.id(),
        }
    }

    /// SIGKILL to it.
    pub(super) fn start_kill(&mut self) -> io::Result<()> {
        match self {
            Spawned::Local(child) => child.start_kill(),
            #[cfg(target_os = "linux")]
            Spawned::Helper(child) => child.start_kill(),
        }
    }

    /// Its status; safe to cancel and to call again.
    pub(super) async fn wait(&mut self) -> io::Result<ExitStatus> {
        match self {
            Spawned::Local(child) => child.wait().await,
            #[cfg(target_os = "linux")]
            Spawned::Helper(child) => child.wait().await,
        }
    }

    pub(super) fn take_stdin(&mut self) -> Option<Writer> {
        match self {
            Spawned::Local(child) => child.stdin.take().map(|pipe| Box::new(pipe) as Writer),
            #[cfg(target_os = "linux")]
            Spawned::Helper(child) => child.stdin.take(),
        }
    }

    pub(super) fn take_stdout(&mut self) -> Option<Reader> {
        match self {
            Spawned::Local(child) => child.stdout.take().map(|pipe| Box::new(pipe) as Reader),
            #[cfg(target_os = "linux")]
            Spawned::Helper(child) => child.stdout.take(),
        }
    }

    pub(super) fn take_stderr(&mut self) -> Option<Reader> {
        match self {
            Spawned::Local(child) => child.stderr.take().map(|pipe| Box::new(pipe) as Reader),
            #[cfg(target_os = "linux")]
            Spawned::Helper(child) => child.stderr.take(),
        }
    }
}

/// A line for serve's log, where the settings say lines.
#[cfg(target_os = "linux")]
pub(super) fn say(extras: &super::start::Extras, line: &str) {
    if let Some(super::Say(say)) = extras.say.as_ref() {
        say(line);
    }
}

/// What a start by the helper gave, for the caller: the child; or the
/// line of a start that failed, `program`'s; or None where the helper is
/// gone and the start may run in serve, after a line that says so.
#[cfg(target_os = "linux")]
pub(super) fn by_helper(
    started: Result<super::privsep::Child, super::privsep::Failure>,
    helper: &super::privsep::Helper,
    program: &std::path::Path,
    extras: &super::start::Extras,
) -> Option<Result<Spawned, String>> {
    use super::privsep::Failure;
    match started {
        Ok(child) => Some(Ok(Spawned::Helper(child))),
        Err(Failure::Start(why)) => Some(Err(format!("{}: {why}", program.display()))),
        Err(Failure::Down(why)) if helper.required() => {
            Some(Err(format!("{why}; with --privsep require no session runs in serve itself")))
        }
        Err(Failure::Down(why)) => {
            say(extras, &format!("{why}: this session runs in serve, with NoNewPrivs"));
            None
        }
    }
}
