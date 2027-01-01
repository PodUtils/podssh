//! The program that is the way to a host (`-o ProxyCommand=exec:PROGRAM`),
//! from its start to its end.
//!
//! The way is there once the server's first byte came through it, not once
//! the program started: a sign-in takes its 10 to 15 s in between. Until then
//! the program has a limit ([`Program::limit`]), and what it gives when it
//! fails is kept: its exit code, by which 75 says to try again and 77 and 78
//! say that something must change first, and the last line of its stderr,
//! which is the reason that a person reads. Its stderr is shown as it comes.
//! It ends with its connection, and with podssh, however that ends ([`life`]).

mod environment;
pub(super) mod host_keys;
mod life;
#[cfg(all(test, unix))]
mod tests;

use std::io::Write as _;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use podssh_ws::write_limit::WriteLimit;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, Join, ReadBuf};

use self::life::Life;
use super::banner::Prefixed;
use super::transport::{Duplex, NotReached, Reached};
pub(crate) use super::transport_kind::Program;
use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_TEMPFAIL, EX_UNAVAILABLE};
use crate::pipe::pump::{End, Reader, Writer};

/// The limit of a dial where no `ConnectTimeout` gives one: that of a mux.
pub(crate) const LIMIT: Duration = Duration::from_secs(240);
/// The variable that names the mux to its program.
const MACHINE: &str = "PODSSH_MUX_MACHINE";
/// How long a program that closed its output has to exit, and then its stderr
/// to end.
const LAST: Duration = Duration::from_secs(2);
/// What is kept of a line of stderr, and of the lines that wait to be shown.
const LINE_MOST: usize = 4 * 1024;
const HELD_MOST: usize = 64 * 1024;

/// How a dial failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum How {
    /// The program could not start.
    NotStarted,
    /// It ended before the server's first byte; its exit code, where no
    /// signal ended it.
    Ended(Option<i32>),
    /// Nothing came within the limit.
    Silent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failed {
    pub(crate) how: How,
    /// What happened, in podssh's words.
    what: String,
    /// The last line of its stderr.
    said: Option<String>,
}

impl Failed {
    /// The line for a person.
    pub(crate) fn line(&self) -> String {
        match &self.said {
            Some(said) => format!("{}: {said}", self.what),
            None => self.what.clone(),
        }
    }

    /// The reason, for a status: the program's own last line where it has one.
    pub(crate) fn reason(&self) -> String {
        self.said.clone().unwrap_or_else(|| self.what.clone())
    }

    /// The exit code of the program, where it gave one.
    pub(crate) fn exit(&self) -> Option<i32> {
        match self.how {
            How::Ended(code) => code,
            How::NotStarted | How::Silent => None,
        }
    }

    /// The exit code of a command whose way this was.
    pub(crate) fn code(&self) -> i32 {
        match self.how {
            How::Ended(Some(code @ (EX_TEMPFAIL | EX_NOPERM | EX_CONFIG))) => code,
            How::NotStarted => EX_CONFIG,
            How::Ended(_) | How::Silent => EX_UNAVAILABLE,
        }
    }
}

/// The way through a program that answered.
pub(crate) struct Dialed {
    pub(crate) stream: Box<dyn Duplex>,
}

pub(super) async fn reach(program: &Program) -> Result<Reached, NotReached> {
    let said = Said::new(true);
    let dialed = match variables(program) {
        // A program that stopped takes no byte: such a write fails, as on
        // the direct road, and never waits for ever.
        Ok(env) => dial_with(program, said, env, Some(podssh_ws::client::WRITE_TIMEOUT)).await,
        Err(failed) => Err(failed),
    };
    match dialed {
        Ok(dialed) => Ok(Reached::plain(dialed.stream)),
        Err(failed) => Err(NotReached { lines: vec![failed.line()], code: failed.code() }),
    }
}

/// The way of a mux, whose link ends one that is silent for too long: a line
/// that stands still for minutes ends no write.
pub(crate) async fn dial(program: &Program, said: Said) -> Result<Dialed, Failed> {
    dial_with(program, said, variables(program)?, None).await
}

type Variables = Vec<(String, std::ffi::OsString)>;

pub(crate) fn variables(program: &Program) -> Result<Variables, Failed> {
    environment::read(program).map_err(|why| Failed { how: How::NotStarted, what: why, said: None })
}

/// Start `program` and wait for the server's first byte. Dropped before it is
/// done, it ends the program at once. A write that waits for `stuck` fails.
pub(crate) async fn dial_with(
    program: &Program,
    said: Said,
    env: Variables,
    stuck: Option<Duration>,
) -> Result<Dialed, Failed> {
    let name = name_of(&program.words[0]);
    // By the word that the user gave it with.
    let of = if program.carrier { "--jump-proxy" } else { "ProxyCommand" };
    let failed = |how, what: String, said: &Said| Failed { how, what: format!("{name}: {what}"), said: said.last() };
    let began = Instant::now();
    let mut leads = false;
    let started = crate::pipe::local::proxy(&program.words, |cmd| {
        // One that this process inherited speaks of another mux.
        match &program.machine {
            Some(machine) => cmd.env(MACHINE, machine),
            None => cmd.env_remove(MACHINE),
        };
        cmd.envs(env);
        // A program may echo a secret in a diagnostic, even after login.
        if program.env_file.is_some() || program.env.iter().any(|v| !v.contains('=')) {
            cmd.stderr(std::process::Stdio::null());
        }
        leads = life::prepare(cmd, program.carrier);
    });
    let (read, write, child) = match started {
        Ok(End { read, write, child: Some(child), .. }) => (read, write, child),
        Ok(_) => return Err(failed(How::NotStarted, "it did not start".into(), &said)),
        Err(not) => {
            let why = not.why.strip_prefix(&format!("exec:{}: ", program.words[0])).unwrap_or(&not.why).to_string();
            return Err(failed(How::NotStarted, format!("the program of {of} did not start: {why}"), &said));
        }
    };
    let mut life = Life::of(child, leads).map_err(|e| {
        let why = podssh_ws::text::said(&e);
        failed(How::NotStarted, format!("the program of {of} did not start: {why}"), &said)
    })?;
    let hearing = life.stderr().map(|errors| tokio::spawn(said.clone().hear(errors)));
    let mut io = tokio::io::join(read, write);
    let mut first = vec![0u8; 4096];
    let came = async {
        tokio::select! {
            biased;
            got = io.read(&mut first) => got.ok().filter(|n| *n > 0),
            // One that left its output to a child of its own exits with 0.
            () = life.fails() => None,
        }
    };
    let (how, what) = match tokio::time::timeout(program.limit, came).await {
        Ok(Some(n)) => {
            first.truncate(n);
            podssh_ssh::outcome::way(began, began.elapsed());
            let carried = Carried { io, _life: life };
            let stream = Prefixed::new(first, carried);
            let stream: Box<dyn Duplex> = match stuck {
                Some(limit) => Box::new(WriteLimit::new(stream, limit)),
                None => Box::new(stream),
            };
            return Ok(Dialed { stream });
        }
        Ok(None) => match life.exited(LAST).await {
            Some(status) => {
                let how = status
                    .code()
                    .map_or_else(|| format!("was ended by {status}"), |code| format!("ended with exit code {code}"));
                (How::Ended(status.code()), format!("the program of {of} {how} before an SSH server answered"))
            }
            None => {
                (How::Ended(None), format!("the program of {of} closed its output before an SSH server answered"))
            }
        },
        Err(_) => {
            let limit = program.limit.as_secs();
            (How::Silent, format!("no SSH server answered through the program of {of} within {limit} s"))
        }
    };
    // What it left behind goes too, and with it each holder of its stderr.
    life.end();
    if let Some(hearing) = hearing {
        let _ = tokio::time::timeout(LAST, hearing).await;
    }
    Err(failed(how, what, &said))
}

/// The file's name alone: the arguments can hold what no log should.
fn name_of(program: &str) -> String {
    let name = std::path::Path::new(program).file_name().map(|name| name.to_string_lossy().into_owned());
    podssh_ws::text::one_line(name.as_deref().unwrap_or(program))
}

/// The bytes of the way; with them the program ends.
struct Carried {
    io: Join<Reader, Writer>,
    _life: Life,
}

impl AsyncRead for Carried {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl AsyncWrite for Carried {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.io).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

/// The stderr of a program: shown as it comes, or held until somebody says
/// whether it is news ([`Said::show`]).
#[derive(Clone)]
pub(crate) struct Said(Arc<Mutex<Heard>>);

#[derive(Default)]
struct Heard {
    shown: bool,
    held: Vec<u8>,
    /// The line that has no end yet.
    line: Vec<u8>,
    last: Option<(String, Instant)>,
}

impl Heard {
    /// Take `bytes`; what of them goes out now.
    fn take(&mut self, bytes: &[u8]) -> Vec<u8> {
        for &byte in bytes {
            if byte == b'\n' || byte == b'\r' {
                self.ends();
            } else if self.line.len() < LINE_MOST {
                self.line.push(byte);
            }
        }
        if self.shown {
            return bytes.to_vec();
        }
        self.held.extend_from_slice(bytes);
        let over = self.held.len().saturating_sub(HELD_MOST);
        self.held.drain(..over);
        Vec::new()
    }

    fn ends(&mut self) {
        let line = podssh_ws::text::one_line(&String::from_utf8_lossy(&std::mem::take(&mut self.line)));
        if !line.is_empty() {
            self.last = Some((line, Instant::now()));
        }
    }
}

impl Said {
    pub(crate) fn new(shown: bool) -> Said {
        Said(Arc::new(Mutex::new(Heard { shown, ..Heard::default() })))
    }

    fn heard(&self) -> std::sync::MutexGuard<'_, Heard> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn hear(self, mut errors: impl AsyncRead + Unpin) {
        let mut buf = vec![0u8; 4096];
        while let Ok(n @ 1..) = errors.read(&mut buf).await {
            let out = self.heard().take(&buf[..n]);
            if !out.is_empty() {
                let mut stderr = tokio::io::stderr();
                let _ = stderr.write_all(&out).await;
                let _ = stderr.flush().await;
            }
        }
        // A last line with no end is a line too.
        self.heard().ends();
    }

    /// Show what was held, and from now on each byte as it comes.
    pub(crate) fn show(&self) {
        let held = {
            let mut heard = self.heard();
            heard.shown = true;
            std::mem::take(&mut heard.held)
        };
        let _ = std::io::stderr().write_all(&held);
    }

    /// The last line that says anything.
    fn last(&self) -> Option<String> {
        self.heard().last.as_ref().map(|(line, _)| line.clone())
    }

    /// The last line, where it came within `age`: the program's word on an
    /// end that was just seen, not on something of long ago.
    pub(crate) fn lately(&self, age: Duration) -> Option<String> {
        self.heard().last.as_ref().filter(|(_, at)| at.elapsed() <= age).map(|(line, _)| line.clone())
    }
}

pub(super) fn check(args: &super::args::SshArgs, transport: &super::resolve::Transport) -> Result<(), String> {
    if (!args.dial_env.is_empty() || args.dial_env_file.is_some())
        && !matches!(transport, super::resolve::Transport::Exec(_))
    {
        return Err("--dial-env and --dial-env-file need an exec: program".into());
    }
    if args.share_carrier && (!args.pinned || args.jump_proxy.is_none()) {
        return Err("--share-carrier needs a mux home machine with --jump-proxy".into());
    }
    environment::validate(&args.dial_env, args.dial_env_file.as_deref())
}
