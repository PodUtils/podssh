//! `podssh cp --inbox` (T-1172): one file, from a path or from stdin, goes
//! to a private directory of a session on the host, and the command prints
//! the file's path on the host, alone, on stdout. A terminal that pastes a
//! file calls the same command; a process on the host reads the path.
//!
//! **Only SFTP**: the inbox is a directory that this command makes and
//! checks (mode 0700, never through a link), which a copy by exec cannot
//! say. A host with none is refused (exit 69). **No resume, no digest**: the
//! upload is one stream into a side file and a rename, bounded by
//! `--inbox-max`; the server acknowledges each write, and a broken one
//! leaves nothing under the stored name.

mod name;
mod upload;

use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::outcome::Scope;
use podssh_ssh::Log;
use tokio::io::AsyncRead;

use super::link::{self, Road};
use super::operand::{self, Operand, Remote};
use super::result::{self, Did};
use super::transfer::Failed;
use super::{words, CpArgs};
use crate::exitmap::Fault;
use crate::ssh::resolve::{self, Env, Resolved};

/// The default bound of one file, `--inbox-max`: a screenshot or a log, not
/// a disk image.
pub const DEFAULT_MAX: u64 = 64 << 20;

/// The default bound of a session's inbox, `--inbox-total`.
pub const DEFAULT_TOTAL: u64 = 1 << 30;

/// Where the bytes come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    File(String),
    Stdin,
}

/// What `cp --inbox` asks for, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub session: String,
    /// The file's own name, which only its tail in the stored name uses.
    pub name: String,
    pub max: u64,
    pub total: u64,
    pub source: Source,
    pub remote: Remote,
}

/// A bound of bytes, `K`, `M` or `G` allowed, one or more.
fn bound(flag: &str, text: Option<&str>, default: u64) -> Result<u64, (i32, String)> {
    let Some(text) = text else { return Ok(default) };
    match super::pipe::size(text) {
        Some(n) if n >= 1 => Ok(n),
        _ => Err((Fault::Usage.code(), format!("{flag} {text}: give a number of bytes, 1 or more, with K, M or G"))),
    }
}

impl Request {
    /// The request of `args`; `None` without `--inbox`. Each refusal is a
    /// usage error, before anything connects.
    pub fn of(args: &CpArgs, windows: bool) -> Result<Option<Request>, (i32, String)> {
        let usage = |why: String| (Fault::Usage.code(), why);
        if !args.inbox {
            let alone = [
                (args.session.is_some(), "--session"),
                (args.stdin_name.is_some(), "--stdin-name"),
                (args.inbox_max.is_some(), "--inbox-max"),
                (args.inbox_total.is_some(), "--inbox-total"),
            ];
            return match alone.iter().find(|(set, _)| *set) {
                Some((_, flag)) => Err(usage(format!("{flag} goes with --inbox"))),
                None => Ok(None),
            };
        }
        if args.moving {
            return Err(usage("mv has no inbox: --inbox is a copy".into()));
        }
        // One file, as it is: none of the copy's other rules apply.
        let other = [
            (args.recursive, "-r"),
            (args.delete, "--delete"),
            (!args.excludes.is_empty() || args.exclude_from.is_some(), "--exclude"),
            (args.dry_run, "--dry-run"),
            (args.delta, "--delta"),
            (args.inplace, "--inplace"),
            (args.no_clobber || args.update || args.backup || args.suffix.is_some(), "-n, -u and -b"),
            (args.preserve || args.owner || args.sparse, "-p, --owner and --sparse"),
            (args.limit.is_some(), "-l"),
            (args.parallel.is_some(), "--parallel"),
        ];
        if let Some((_, flag)) = other.iter().find(|(set, _)| *set) {
            return Err(usage(format!("{flag} does not go with --inbox: it puts one file in the inbox")));
        }
        let session = name::session(args.session.as_deref().unwrap_or(name::DEFAULT_SESSION)).map_err(usage)?;
        let (max, total) = (
            bound("--inbox-max", args.inbox_max.as_deref(), DEFAULT_MAX)?,
            bound("--inbox-total", args.inbox_total.as_deref(), DEFAULT_TOTAL)?,
        );
        let host = |path: &str| match operand::parse(path, windows) {
            Ok(Operand::Remote(r)) if r.path.is_empty() => Ok(r),
            Ok(Operand::Remote(_)) => {
                Err(usage(format!("{path}: name the host alone, HOST:; the inbox has its own path")))
            }
            Ok(Operand::Local(_)) => Err(usage(format!("{path}: the host of the inbox is [user@]host:"))),
            Err(why) => Err(usage(why)),
        };
        let (source, name, remote) = match (&args.stdin_name, args.paths.as_slice()) {
            (Some(given), [to]) => (Source::Stdin, given.clone(), host(to)?),
            (Some(_), _) => {
                return Err(usage("--stdin-name takes the host alone, HOST:; the bytes come on stdin".into()))
            }
            (None, [from, to]) => {
                let Some(base) = Path::new(from).file_name().and_then(|n| n.to_str()) else {
                    return Err(usage(format!("{from}: names no file; --stdin-name NAME takes bytes on stdin")));
                };
                (Source::File(from.clone()), base.to_string(), host(to)?)
            }
            (None, _) => return Err(usage("give a file and the host, SRC HOST:, or --stdin-name NAME HOST:".into())),
        };
        Ok(Some(Request { session: session.to_string(), name, max, total, source, remote }))
    }
}

/// A stream of the bytes to send, and their count when it is known.
type Opened = (Box<dyn AsyncRead + Unpin + Send>, Option<u64>);

/// The bytes to send, and their count when it is known. A file is opened
/// and measured here, before anything connects, and its size is checked
/// against `--inbox-max`.
fn open_source(req: &Request) -> Result<Opened, (i32, String)> {
    match &req.source {
        Source::Stdin => {
            if std::io::stdin().is_terminal() {
                return Err((Fault::Usage.code(), "stdin is a terminal: pipe the bytes in".into()));
            }
            Ok((Box::new(tokio::io::stdin()), None))
        }
        Source::File(path) => {
            let said = |e: std::io::Error| (Fault::NoInput.code(), format!("{path}: {}", podssh_ws::text::said(&e)));
            let not_file = || (Fault::NoInput.code(), format!("{path}: not a file; the inbox takes one file"));
            // Windows refuses to open a directory ("Access is denied"): say what it is, as Unix's fstat does.
            let file = std::fs::File::open(path).map_err(|e| {
                if std::fs::metadata(path).is_ok_and(|m| m.is_dir()) {
                    not_file()
                } else {
                    said(e)
                }
            })?;
            let meta = file.metadata().map_err(said)?;
            if !meta.is_file() {
                return Err(not_file());
            }
            if meta.len() > req.max {
                return Err((
                    Fault::Usage.code(),
                    format!("{path}: {} bytes, past --inbox-max {}", meta.len(), req.max),
                ));
            }
            Ok((Box::new(tokio::fs::File::from_std(file)), Some(meta.len())))
        }
    }
}

/// The login and the upload, on one connection.
async fn go(
    resolved: &Resolved,
    log: &Arc<Log>,
    req: &Request,
    mut from: Box<dyn AsyncRead + Unpin + Send>,
    known: Option<u64>,
) -> Result<upload::Stored, Failed> {
    let host = &resolved.options.destination.host;
    let link = link::open(resolved, log, false).await?.ok_or_else(|| {
        Failed::new(Fault::RelayUnreachable, format!("{host} has no SFTP subsystem, which the inbox needs"))
    })?;
    let stored = match &link.road {
        Road::Sftp(sftp) => upload::put(sftp, req, &mut *from, known, log).await,
        Road::Exec(_) => {
            Err(Failed::new(Fault::RelayUnreachable, format!("{host} has no SFTP subsystem, which the inbox needs")))
        }
    };
    link.close().await;
    stored
}

/// Run `podssh cp --inbox` for a request: the exit code. The path goes to
/// `out` alone, or with `--jsonl` as one object.
#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    args: &CpArgs,
    req: &Request,
    deadline: Option<Duration>,
    jsonl: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    scope: &Scope,
    did: &mut Did,
) -> i32 {
    let verb = args.verb;
    let (from, known) = match open_source(req) {
        Ok(pair) => pair,
        Err(refusal) => return super::refuse_as(verb, refusal, err, did),
    };
    if let Err(refusal) = crate::pins::apply(args.ssh.relay_addr.as_deref()) {
        return super::refused(verb, &refusal, err, did);
    }
    crate::no_resume::ask(args.ssh.no_resume);
    let mut ssh = args.ssh.clone();
    ssh.destination = Some(req.remote.destination());
    if let Some(port) = req.remote.port {
        ssh.port = Some(port.to_string());
    }
    let mut resolved = match resolve::resolve_or_refuse(&ssh, &Env::from_process()) {
        Ok(r) => r,
        Err(refusal) => return super::refused(verb, &refusal, err, did),
    };
    // Nothing here runs a program that would use the agent.
    resolved.options.forward_agent = podssh_ssh::Agent::Off;
    let log = Arc::new(Log::new(resolved.options.log_level));
    for note in &resolved.notes {
        log.verbose(note);
    }
    for warning in &resolved.warnings {
        log.warning(warning);
    }
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let why = format!("could not start the async runtime: {}", podssh_ws::text::said(&e));
            log.error(&why);
            (did.failure, did.error) = (Some("session"), Some(why));
            return Fault::SessionFault.code();
        }
    };
    let ended = runtime.block_on(crate::ssh::transport::settled(async {
        let work = Box::pin(scope.run(go(&resolved, &log, req, from, known)));
        let work = async {
            match deadline {
                Some(limit) => tokio::time::timeout(limit, work).await.unwrap_or_else(|_| {
                    Err(Failed::new(Fault::TimedOut, format!("the --timeout of {} passed", words::limit(limit))))
                }),
                None => work.await,
            }
        };
        tokio::select! {
            result = work => Ok(result),
            code = super::signalled() => Err(code),
        }
    }));
    runtime.shutdown_background();
    match ended {
        Err(code) => {
            let _ = writeln!(err, "podssh {verb}: interrupted; nothing is left in the inbox");
            (did.failure, did.error) = (Some("interrupted"), Some("interrupted".into()));
            code
        }
        Ok(Err(failed)) => {
            log.error(&failed.message);
            (did.failure, did.error) =
                (Some(result::class(&failed, &scope.record().facts)), Some(failed.message.clone()));
            failed.fault.code()
        }
        Ok(Ok(stored)) => {
            let line = if jsonl {
                serde_json::json!({"event": "inbox", "path": stored.path, "bytes": stored.bytes}).to_string()
            } else {
                stored.path
            };
            // A write that fails is `deliver`'s to say (T-1130).
            let _ = writeln!(out, "{line}");
            0
        }
    }
}

#[cfg(test)]
mod tests;
