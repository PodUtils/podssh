//! What a user allowed an `ssh_config` file to start (#462): for each file and
//! host the digest of the exact words of its `ProxyCommand` and of its
//! `KnownHostsCommand` (T-1351), and the words, to name what changed. The file
//! counts, as its `HostName` and `User` go into the words: the same line in
//! the file of a repository is another program call. The
//! record is `allowed-programs` beside podssh's settings, mode 0600. A file
//! never starts a program without it: the resolver, which each command goes
//! through, asks [`Consents::admit`], which has no way past the record.
//!
//! [`resolve`] is the resolver with the question, and with
//! `--allow-proxy-command`: both write the record, and then the resolver reads
//! it. A command that cannot ask refuses (78).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::args::SshArgs;
use super::resolve::{resolve_or_refuse, Env, Resolved};
use crate::node_install::lock::{try_hold, Tried};
use crate::relay_settings::Refusal;
use crate::snippets::{Asker, Prompt};
use podssh_ws::text::one_line;

const FILE: &str = "allowed-programs";
/// The largest record that is read.
const MOST: u64 = 1 << 20;
/// The programs that one run can name: two of the host, and two of each jump
/// host.
const PROGRAMS: usize = 64;
/// The most entries that are kept, the newest: a tool can write a new file for
/// each run.
const ENTRIES: usize = 500;
/// How long a run waits for another that writes the record.
const LOCK_WAIT: Duration = Duration::from_secs(5);

/// A program that a file would start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// The host as the command line, or a `ProxyJump`, names it.
    pub(in crate::ssh) host: String,
    /// `ProxyCommand` or `KnownHostsCommand`.
    pub(in crate::ssh) keyword: &'static str,
    /// The words of the file, unchanged.
    pub(in crate::ssh) command: String,
    /// `FILE:LINE`.
    pub(in crate::ssh) at: String,
    /// The program and its arguments, as they would start now.
    pub(in crate::ssh) starts: Vec<String>,
    /// `BatchMode`: no question.
    pub(in crate::ssh) batch: bool,
}

/// What the record says of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Verdict {
    Allowed,
    /// No word of this host in this file.
    Unknown,
    /// Other words were allowed, which these are.
    Changed(String),
    /// The record cannot be read, and why.
    Unreadable(String),
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    schema: u32,
    allowed: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    /// The file that names it, by its one path.
    #[serde(default)]
    file: String,
    host: String,
    keyword: String,
    sha256: String,
    command: String,
}

/// The digest of the words for one file, one host and one keyword, so that no
/// entry serves another.
fn digest(file: &str, host: &str, keyword: &str, command: &str) -> String {
    let mut hash = Sha256::new();
    for part in ["podssh allowed-programs 1", file, host, keyword, command] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    crate::net::token::hex(&hash.finalize())
}

/// The record of this user, and what the last resolve would have asked.
#[derive(Debug, Clone, Default)]
pub struct Consents {
    /// `None` where no directory keeps a setting: then nothing is allowed.
    path: Option<PathBuf>,
    owed: Arc<Mutex<Option<Owed>>>,
}

/// A program that did not start for want of a consent.
#[derive(Debug)]
struct Owed {
    asked: Asked,
    /// Its host has other words on record: nobody is asked in passing.
    changed: bool,
}

impl Consents {
    /// The record in `dir`, podssh's directory of settings.
    pub fn at(dir: Option<PathBuf>) -> Consents {
        Consents { path: dir.map(|dir| dir.join(FILE)), owed: Arc::default() }
    }

    /// The one gate of a program that a file names: the record, and nothing
    /// else, lets it start. `shown`: it is for `-G`, which starts none.
    pub(in crate::ssh) fn admit(&self, asked: Asked, shown: bool) -> Result<(), String> {
        let verdict = self.judge(&asked);
        if verdict == Verdict::Allowed || shown {
            return Ok(());
        }
        let why = asked.refusal(&verdict);
        let changed = matches!(verdict, Verdict::Changed(_));
        if changed || verdict == Verdict::Unknown {
            *self.owed.lock().unwrap_or_else(PoisonError::into_inner) = Some(Owed { asked, changed });
        }
        Err(why)
    }

    fn judge(&self, asked: &Asked) -> Verdict {
        let record = match self.read() {
            Ok(record) => record,
            Err(why) => return Verdict::Unreadable(why),
        };
        let file = asked.file();
        match record.allowed.into_iter().find(|entry| asked.is_of(&file, entry)) {
            Some(entry) if entry.sha256 == digest(&file, &asked.host, asked.keyword, &asked.command) => {
                Verdict::Allowed
            }
            Some(entry) => Verdict::Changed(entry.command),
            None => Verdict::Unknown,
        }
    }

    /// What waits for an answer, or for its place in the record.
    fn take(&self) -> Option<Owed> {
        self.owed.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    fn read(&self) -> Result<Record, String> {
        match &self.path {
            Some(path) if path.symlink_metadata().is_ok() => read(path),
            _ => Ok(Record::default()),
        }
    }

    /// Allow `asked` from now on, in the place of what its host had.
    fn allow(&self, asked: &Asked) -> Result<(), String> {
        let path = self.path.as_ref().ok_or("no directory of settings is known, so nothing is recorded")?;
        let said = |e: std::io::Error| format!("{}: {}", path.display(), podssh_ws::text::said(&e));
        if let Some(dir) = path.parent() {
            podssh_relay::cache::make_dirs(dir).map_err(said)?;
        }
        let _lock = hold(&path.with_extension("lock"))?;
        // Read under the lock: a run beside this one may have added its own.
        let mut record = self.read()?;
        record.schema = 1;
        let file = asked.file();
        record.allowed.retain(|entry| !asked.is_of(&file, entry));
        let over = (record.allowed.len() + 1).saturating_sub(ENTRIES);
        record.allowed.drain(..over);
        let sha256 = digest(&file, &asked.host, asked.keyword, &asked.command);
        let (host, keyword, command) = (asked.host.clone(), asked.keyword.to_string(), asked.command.clone());
        record.allowed.push(Entry { file, host, keyword, sha256, command });
        let text = serde_json::to_vec_pretty(&record).map_err(|e| podssh_ws::text::said(&e))?;
        podssh_relay::cache::replace_private(path, &text, 0o600, false).map(|_| ()).map_err(said)
    }
}

fn read(path: &Path) -> Result<Record, String> {
    let text = podssh_relay::cache::read_private_up_to(path, MOST)?;
    let record: Record = serde_json::from_str(&text)
        .map_err(|e| format!("{} is no record of podssh: {}", path.display(), podssh_ws::text::said(&e)))?;
    match record.schema {
        1 => Ok(record),
        other => Err(format!("{} is of version {other}, which this podssh does not know", path.display())),
    }
}

fn hold(path: &Path) -> Result<Option<pod_core::lock::FileLock>, String> {
    let end = Instant::now() + LOCK_WAIT;
    loop {
        match try_hold(path) {
            Ok(Tried::Held(lock)) => return Ok(Some(lock)),
            Ok(Tried::Taken(_)) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Ok(Tried::Taken(_)) => return Err(format!("{}: another podssh holds it", path.display())),
            // A file system with no lock: the rename alone keeps it whole.
            Err(_) => return Ok(None),
        }
    }
}

impl Asked {
    /// The file of `at` by its one path, so that a name from the working
    /// directory is not another file's; as it was named, where it has none.
    fn file(&self) -> String {
        let named = self.at.rsplit_once(':').map_or(self.at.as_str(), |(file, _)| file);
        std::fs::canonicalize(named).map_or_else(|_| named.to_string(), |path| path.display().to_string())
    }

    fn is_of(&self, file: &str, entry: &Entry) -> bool {
        entry.file == file && entry.host == self.host && entry.keyword == self.keyword
    }

    /// The program and its arguments, each in quotes, so that a space or a
    /// control character shows.
    fn shown(&self) -> String {
        self.starts.iter().map(|word| format!("{word:?}")).collect::<Vec<_>>().join(" ")
    }

    /// Why it does not start, by `verdict`.
    fn refusal(&self, verdict: &Verdict) -> String {
        let host = &self.host;
        let allow = format!("--allow-proxy-command with {host} shows it and allows it");
        match verdict {
            Verdict::Changed(before) => format!(
                "it is not the one that was allowed for {host}, so it does not start: {}; {allow}",
                difference(before, &self.command)
            ),
            Verdict::Unreadable(why) => format!("what was allowed cannot be read, so it does not start: {why}"),
            Verdict::Unknown | Verdict::Allowed => {
                format!("it would start {}, which nobody allowed for {host} in this file; {allow}", self.shown())
            }
        }
    }

    /// The lines of what starts, for the one who allows it.
    fn lines(&self) -> String {
        format!(
            "{} of {} ({}) starts this program at each connection:\n  {}\n",
            self.keyword,
            one_line(&self.host),
            // A file's name must not hide the program from the one who answers.
            one_line(&self.at),
            self.shown()
        )
    }
}

/// The first word that differs.
fn difference(before: &str, now: &str) -> String {
    let split = |text: &str| text.split_whitespace().map(str::to_string).collect::<Vec<_>>();
    let (old, new) = (split(before), split(now));
    let at = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    match (old.get(at), new.get(at)) {
        (Some(a), Some(b)) => format!("word {} was {a:?} and is {b:?}", at + 1),
        (None, Some(b)) => format!("{b:?} was added as word {}", at + 1),
        (Some(a), None) => format!("word {}, {a:?}, is gone", at + 1),
        (None, None) => "its spaces changed".to_string(),
    }
}

/// [`resolve_or_refuse`], with the consents that it may need: with
/// `--allow-proxy-command` each program is shown and recorded; else, where a
/// person can answer and its host has no other words on record, it is asked.
/// Each other end is the refusal of the resolver. Nothing has started and
/// nothing connected. The run in the `background` has the record alone: the one
/// before it showed what starts and asked, and a file that changed since, also
/// before a start again (`--restart`), was shown to nobody.
pub fn resolve(verb: &str, args: &SshArgs, env: &Env, err: &mut dyn Write) -> Result<Resolved, Refusal> {
    resolve_with(verb, args, env, crate::detach::is_child(), &mut Prompt, err)
}

fn resolve_with(
    verb: &str,
    args: &SshArgs,
    env: &Env,
    background: bool,
    asker: &mut dyn Asker,
    err: &mut dyn Write,
) -> Result<Resolved, Refusal> {
    for _ in 0..PROGRAMS {
        env.consents.take();
        let got = resolve_or_refuse(args, env);
        let (Err(_), Some(Owed { asked, changed })) = (&got, env.consents.take()) else { return got };
        if background {
            return got;
        }
        if args.allow_proxy_command {
            if args.quiet == 0 {
                for line in asked.lines().lines() {
                    let _ = writeln!(err, "podssh {verb}: {line}");
                }
            }
        } else if changed || asked.batch || !asker.can_ask() {
            return got;
        } else {
            let answer = asker.ask(&format!("podssh: {}Allow it, now and later? [y/N] ", asked.lines()));
            let yes = answer.is_ok_and(|answer| matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes"));
            if !yes {
                return got;
            }
        }
        let kept = env.consents.allow(&asked);
        kept.map_err(|why| Refusal::config(format!("{} of {}: {why}", asked.keyword, asked.host)))?;
    }
    resolve_or_refuse(args, env)
}

#[cfg(test)]
#[path = "consent_tests.rs"]
mod tests;
