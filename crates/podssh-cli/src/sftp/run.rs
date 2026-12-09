//! Each command of `podssh sftp` against one SFTP session. `get` and `put`
//! copy as `podssh cp` does (a temporary name, the digests, a rename), and
//! with `-r` a directory as `cp -r` does (T-298); `ls` lists as OpenSSH's
//! sftp does ([`super::listing`], T-471); the others are one SFTP request
//! each, on paths that the session's directories complete.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use podssh_ssh::sftp::{FileAttributes, Sftp, SftpError};
use podssh_ssh::Log;

use super::commands::{self, Command};
use super::kept::{self, Server};
use super::listing;
use crate::cp::bysftp;
use crate::cp::link::{Link, Road};
use crate::cp::pipe::Shape;
use crate::cp::transfer::{self, Failed, Side};
use crate::cp::tree_conn;
use crate::exitmap::Fault;

/// What a command leaves the session to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Next,
    Bye,
}

/// The session's state: its directory there, and its directory here.
pub struct State<'a> {
    link: &'a Link,
    sftp: &'a Sftp,
    pub cwd: String,
    pub lcwd: PathBuf,
    home: String,
    log: &'a Arc<Log>,
    /// The requests in flight of each get and put (T-140), and whether `-p`
    /// keeps the times of each (T-146).
    shape: Shape,
    /// `sftp -r`: each get and put of a directory copies it (T-298).
    recursive: bool,
    /// The server, for the record of each get and put (T-1131).
    server: Server,
}

fn failed(fault: Fault, message: String) -> Failed {
    Failed::new(fault, message)
}

impl<'a> State<'a> {
    /// A session at the login directory, and at this host's directory.
    pub async fn new(
        link: &'a Link,
        log: &'a Arc<Log>,
        shape: Shape,
        recursive: bool,
        server: Server,
    ) -> Result<State<'a>, Failed> {
        let Road::Sftp(sftp) = &link.road else {
            return Err(failed(Fault::RelayUnreachable, "the server has no SFTP subsystem".into()));
        };
        let home = sftp.realpath(".").await.map_err(|e| transfer::from_sftp(e, Side::Source))?;
        let lcwd = std::env::current_dir()
            .map_err(|e| failed(Fault::CantCreate, format!("this directory: {}", podssh_ws::text::said(&e))))?;
        Ok(State { link, sftp, cwd: home.clone(), lcwd, home, log, shape, recursive, server })
    }

    /// `path` under the directory there.
    pub fn there(&self, path: &str) -> String {
        if path.starts_with('/') {
            path.to_string()
        } else if self.cwd.ends_with('/') {
            format!("{}{path}", self.cwd)
        } else {
            format!("{}/{path}", self.cwd)
        }
    }

    /// `path` under the directory here.
    fn here(&self, path: &str) -> PathBuf {
        self.lcwd.join(path)
    }

    /// Whether `path` there is a directory.
    pub async fn is_dir(&self, path: &str) -> Result<bool, Failed> {
        let attrs = self.sftp.stat(path).await.map_err(|e| transfer::from_sftp(e, Side::Source))?;
        Ok(attrs.is_dir())
    }

    /// The paths there that `path` names: itself, or the names of its
    /// directory that its last name matches.
    async fn expand(&self, path: &str) -> Result<Vec<String>, Failed> {
        let full = self.there(path);
        if !commands::is_pattern(&full) {
            return Ok(vec![full]);
        }
        let (dir, pattern) = transfer::split_remote(&full);
        let listed = self.sftp.read_dir(dir).await.map_err(|e| transfer::from_sftp(e, Side::Source))?;
        let mut found: Vec<String> = listed
            .into_iter()
            // A name that starts with . only by a pattern that does, as
            // glob(3) of OpenSSH's sftp reads it (T-937).
            .filter(|e| e.name != "." && e.name != "..")
            .filter(|e| (!e.name.starts_with('.') || pattern.starts_with('.')) && commands::matches(pattern, &e.name))
            .map(|e| format!("{dir}{}", e.name))
            .collect();
        found.sort();
        if found.is_empty() {
            return Err(failed(Fault::NoInput, format!("{full}: no file matches")));
        }
        Ok(found)
    }

    /// The paths here that `path` names: itself, or the names of its
    /// directory that its last name matches, in order, as OpenSSH's sftp
    /// expands a local pattern of `put` (T-937); a name that starts with `.`
    /// only by a pattern that does.
    /// A match whose name is not UTF-8 is not copied: it is said as `cp -r`
    /// says it, and counted in the second value (T-1222).
    fn expand_here(&self, path: &str) -> Result<(Vec<PathBuf>, usize), Failed> {
        if !commands::is_pattern(path) {
            return Ok((vec![self.here(path)], 0));
        }
        let (dir, pattern) = transfer::split_remote(path);
        let base = self.here(if dir.is_empty() { "." } else { dir });
        let read = std::fs::read_dir(&base)
            .map_err(|e| failed(Fault::NoInput, format!("{}: {}", base.display(), crate::cp::words::said(&e))))?;
        let (mut found, mut skipped) = (Vec::new(), 0);
        for entry in read.flatten() {
            // A name that is not UTF-8 matches as the server's do: with
            // U+FFFD in place of its bytes.
            let name = entry.file_name();
            let lossy = name.to_string_lossy();
            if (lossy.starts_with('.') && !pattern.starts_with('.')) || !commands::matches(pattern, &lossy) {
                continue;
            }
            match name.to_str() {
                Some(text) => found.push(base.join(text)),
                None => {
                    self.log.error(&not_utf8(&base.join(&name).display().to_string()).message);
                    skipped += 1;
                }
            }
        }
        found.sort();
        if found.is_empty() && skipped == 0 {
            return Err(failed(Fault::NoInput, format!("{path}: no file matches")));
        }
        Ok((found, skipped))
    }

    /// Run one command.
    pub async fn run(&mut self, command: &Command, out: &mut dyn Write) -> Result<Flow, Failed> {
        let sftp = self.sftp;
        // An SFTP error names its step and its path already.
        // A path that is not there is a missing input (66), as in cd and ls;
        // another refusal is a destination that cannot be written (73).
        let gone = |e: SftpError| {
            let side = if e.is_missing() { Side::Source } else { Side::Destination };
            transfer::from_sftp(e, side)
        };
        match command {
            Command::Get { remote, local, preserve, recursive } => {
                // Each command's line counts its own files (T-828).
                crate::cp::gauge::new_run();
                let sources = self.expand(remote).await?;
                let many = sources.len() > 1;
                let dest = match local {
                    Some(l) => self.here(l),
                    None => self.lcwd.clone(),
                };
                let mut skipped = 0;
                for source in &sources {
                    // The library gives a name that is not UTF-8 with U+FFFD in
                    // place of its bytes, so no request finds it: said as cp -r
                    // says it, and the other matches go (T-1222).
                    if source.contains('\u{FFFD}') && sftp.lstat(source).await.is_err() {
                        if !many {
                            return Err(not_utf8(source));
                        }
                        self.log.error(&not_utf8(source).message);
                        skipped += 1;
                        continue;
                    }
                    let _ = writeln!(out, "Fetching {source} to {}", dest.display());
                    let shown = dest.display().to_string();
                    let mut shape = self.shape;
                    shape.keep.times |= *preserve;
                    // -r: a directory with what it holds, as cp -r copies it
                    // (T-298).
                    if (*recursive || self.recursive) && self.is_dir(source).await? {
                        tree_conn::over_session(self.link, false, &shown, source, many, self.log, shape).await?;
                        continue;
                    }
                    // The record of cp: a run again goes on in the same part (T-1131).
                    let mut progress = kept::for_get(sftp, &self.server, source, &shown).await;
                    let (handle, meter) = (self.link.handle(), &self.link.meter);
                    let done = bysftp::down(sftp, handle, source, &shown, many, self.log, &mut progress, meter, shape);
                    let done = done.await;
                    kept::after_get(&mut progress);
                    done.map_err(|f| kept::broke(f, &progress, "reget"))?;
                }
                not_all(remote, skipped, sources.len())?;
            }
            Command::Put { local, remote, preserve, recursive } => {
                // Each command's line counts its own files (T-828).
                crate::cp::gauge::new_run();
                // A local pattern, as the files that it matches (T-937).
                let (sources, skipped) = self.expand_here(local)?;
                let many = sources.len() + skipped > 1;
                let dest = match remote {
                    Some(r) => self.there(r),
                    None => format!("{}/", self.cwd.trim_end_matches('/')),
                };
                for source in &sources {
                    let _ = writeln!(out, "Uploading {} to {dest}", source.display());
                    let shown = source.display().to_string();
                    let mut shape = self.shape;
                    shape.keep.times |= *preserve;
                    if (*recursive || self.recursive) && source.is_dir() {
                        tree_conn::over_session(self.link, true, &shown, &dest, many, self.log, shape).await?;
                    } else {
                        let mut progress = kept::for_put(sftp, &self.server, &shown, &dest).await;
                        let (handle, meter) = (self.link.handle(), &self.link.meter);
                        let done = bysftp::up(sftp, handle, &shown, &dest, many, self.log, &mut progress, meter, shape);
                        let done = done.await;
                        kept::after_put(sftp, &mut progress).await;
                        done.map_err(|f| kept::broke(f, &progress, "reput"))?;
                    }
                }
                not_all(local, skipped, sources.len() + skipped)?;
            }
            Command::Rename { from, to } => {
                let (from, to) = (self.there(from), self.there(to));
                sftp.rename(&from, &to).await.map_err(gone)?;
            }
            Command::Rm(path) => {
                for each in self.expand(path).await? {
                    let _ = writeln!(out, "Removing {each}");
                    sftp.remove(&each).await.map_err(gone)?;
                }
            }
            Command::Mkdir { path, parents } => self.mkdir(&self.there(path), *parents).await?,
            Command::Rmdir(path) => {
                let path = self.there(path);
                sftp.rmdir(&path).await.map_err(gone)?;
            }
            Command::Ls { path, flags } => listing::ls(sftp, &self.cwd, path.as_deref(), *flags, out).await?,
            Command::Cd(path) => {
                let target = path.as_deref().map_or_else(|| self.home.clone(), |p| self.there(p));
                let real = sftp.realpath(&target).await.map_err(|e| transfer::from_sftp(e, Side::Source))?;
                if !self.is_dir(&real).await? {
                    return Err(failed(Fault::NoInput, format!("{real}: not a directory")));
                }
                self.cwd = real;
            }
            Command::Lcd(path) => {
                let target = match path {
                    Some(p) => self.here(p),
                    None => home_dir().ok_or_else(|| failed(Fault::Config, "lcd: this host has no home".into()))?,
                };
                // A missing directory says so, and a file is no directory
                // (T-937).
                match std::fs::metadata(&target) {
                    Ok(meta) if meta.is_dir() => {}
                    Ok(_) => return Err(failed(Fault::NoInput, format!("{}: not a directory", target.display()))),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return Err(failed(Fault::NoInput, format!("{}: no such directory", target.display())))
                    }
                    Err(e) => {
                        let why = format!("{}: {}", target.display(), crate::cp::words::said(&e));
                        return Err(failed(Fault::NoInput, why));
                    }
                }
                self.lcwd = std::fs::canonicalize(&target).unwrap_or(target);
            }
            Command::Pwd => {
                let _ = writeln!(out, "Remote working directory: {}", self.cwd);
            }
            Command::Lpwd => {
                let _ = writeln!(out, "Local working directory: {}", self.lcwd.display());
            }
            Command::Chmod { mode, path } => {
                let path = self.there(path);
                let attrs = FileAttributes { permissions: Some(*mode), ..FileAttributes::default() };
                sftp.setstat(&path, attrs).await.map_err(gone)?;
            }
            Command::Df { path, human, inodes } => self.df(path.as_deref(), *human, *inodes, out).await?,
            // The target as typed, the link under the directory there, as
            // OpenSSH's sftp makes a symbolic link (T-1051).
            Command::Symlink { target, link } => sftp.symlink(&self.there(link), target).await.map_err(gone)?,
            Command::Chown { id, path, group } => self.chown(&self.there(path), *id, *group).await?,
            Command::Lls(path) => self.lls(path.as_deref(), out)?,
            Command::Lmkdir(path) => {
                let dir = self.here(path);
                std::fs::create_dir(&dir).map_err(|e| {
                    failed(Fault::CantCreate, format!("{}: {}", dir.display(), crate::cp::words::said(&e)))
                })?;
            }
            Command::Help => {
                for (form, what) in commands::HELP {
                    let _ = writeln!(out, "{form:<26} {what}");
                }
            }
            Command::Version => {
                let _ = writeln!(out, "SFTP protocol version 3");
            }
            Command::Bye => return Ok(Flow::Bye),
        }
        Ok(Flow::Next)
    }

    /// The owner, or the group, of `path` set to `id`: SFTP version 3 sets
    /// both together, so the other stays as the server has it.
    async fn chown(&self, path: &str, id: u32, group: bool) -> Result<(), Failed> {
        let now = self.sftp.stat(path).await.map_err(|e| transfer::from_sftp(e, Side::Source))?;
        let (uid, gid) = if group { (now.uid, Some(id)) } else { (Some(id), now.gid) };
        let Some((uid, gid)) = uid.zip(gid) else {
            return Err(failed(Fault::NoInput, format!("{path}: the server names no owner and group of it")));
        };
        let attrs = FileAttributes { uid: Some(uid), gid: Some(gid), ..FileAttributes::default() };
        self.sftp.setstat(path, attrs).await.map_err(|e| transfer::from_sftp(e, Side::Destination))
    }

    /// The names of a directory here, sorted, one a line; a file, its name.
    fn lls(&self, path: Option<&str>, out: &mut dyn Write) -> Result<(), Failed> {
        let dir = self.here(path.unwrap_or("."));
        let said =
            |e: std::io::Error| failed(Fault::NoInput, format!("{}: {}", dir.display(), crate::cp::words::said(&e)));
        if !std::fs::metadata(&dir).map_err(said)?.is_dir() {
            let _ = writeln!(out, "{}", dir.display());
            return Ok(());
        }
        let entries = std::fs::read_dir(&dir).map_err(said)?;
        let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        for name in names {
            let _ = writeln!(out, "{name}");
        }
        Ok(())
    }

    async fn mkdir(&self, path: &str, parents: bool) -> Result<(), Failed> {
        let make = |p: String| async move {
            let attrs = FileAttributes { permissions: Some(0o777), ..FileAttributes::default() };
            self.sftp.mkdir(&p, attrs).await.map_err(|e| transfer::from_sftp(e, Side::Destination))
        };
        if !parents {
            return make(path.to_string()).await;
        }
        // Each directory on the way that is not there yet.
        let mut at = String::new();
        for part in path.split('/') {
            if part.is_empty() {
                at.push('/');
                continue;
            }
            at.push_str(part);
            if self.sftp.stat(&at).await.is_err() {
                make(at.clone()).await?;
            }
            at.push('/');
        }
        Ok(())
    }

    async fn df(&self, path: Option<&str>, human: bool, inodes: bool, out: &mut dyn Write) -> Result<(), Failed> {
        // A server with no statvfs@openssh.com lacks what df needs: 69, as
        // a copy that the server cannot serve, never 66 (T-936).
        if !self.sftp.has("statvfs@openssh.com") {
            let why = "df: the server has no statvfs@openssh.com, so it tells no space".to_string();
            return Err(failed(Fault::RelayUnreachable, why));
        }
        let full = path.map_or_else(|| self.cwd.clone(), |p| self.there(p));
        let fs = self.sftp.statvfs(&full).await.map_err(|e| transfer::from_sftp(e, Side::Source))?;
        if inodes {
            let used = fs.files.saturating_sub(fs.files_free);
            let _ =
                writeln!(out, "{:>12} {:>12} {:>12} {:>12} {:>11}", "Inodes", "Used", "Avail", "(root)", "%Capacity");
            let _ = writeln!(
                out,
                "{:>12} {:>12} {:>12} {:>12} {:>10}%",
                fs.files,
                used,
                fs.files_available,
                fs.files_free,
                percent(used, fs.files)
            );
            return Ok(());
        }
        let size = |blocks: u64| blocks.saturating_mul(fs.unit);
        let (total, free, avail) = (size(fs.blocks), size(fs.free), size(fs.available));
        let used = total.saturating_sub(free);
        let show = |bytes: u64| if human { human_size(bytes) } else { (bytes / 1024).to_string() };
        let _ = writeln!(out, "{:>12} {:>12} {:>12} {:>12} {:>11}", "Size", "Used", "Avail", "(root)", "%Capacity");
        let _ = writeln!(
            out,
            "{:>12} {:>12} {:>12} {:>12} {:>10}%",
            show(total),
            show(used),
            show(avail),
            show(free),
            percent(used, total)
        );
        Ok(())
    }
}

/// A match whose name is not UTF-8: not copied, in the words of `cp -r`.
fn not_utf8(path: &str) -> Failed {
    failed(Fault::NoInput, format!("{path}: not copied: {}", crate::cp::tree::NOT_UTF8))
}

/// The end of a get or a put whose pattern left `skipped` of its `total`
/// matches: each was said, and the command fails (66), as `cp -r` does.
fn not_all(pattern: &str, skipped: usize, total: usize) -> Result<(), Failed> {
    match skipped {
        0 => Ok(()),
        n => Err(failed(Fault::NoInput, format!("{pattern}: {n} of its {total} matches not copied"))),
    }
}

fn percent(part: u64, whole: u64) -> u64 {
    part.saturating_mul(100).checked_div(whole).unwrap_or(0)
}

/// A size in the largest unit that keeps it at 1 or more.
fn human_size(bytes: u64) -> String {
    let units = ["B", "K", "M", "G", "T", "P"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes}B")
    } else {
        format!("{value:.1}{}", units[unit])
    }
}

/// This user's home here.
fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from).filter(|p| Path::new(p).is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule for a get and a put (T-1222): a pattern with no match left
    /// out passes; one with some is 66 and counts them; the line of each is
    /// cp -r's.
    #[test]
    fn a_match_that_is_not_utf8_is_said_and_counted() {
        for (skipped, total, ends) in [
            (0, 3, None),
            (1, 3, Some("in/*: 1 of its 3 matches not copied")),
            (2, 2, Some("in/*: 2 of its 2 matches not copied")),
        ] {
            let got = not_all("in/*", skipped, total);
            match ends {
                None => assert!(got.is_ok(), "{skipped} of {total}"),
                Some(words) => {
                    let f = got.expect_err("a match left out fails");
                    assert_eq!((f.fault, f.message.as_str()), (Fault::NoInput, words));
                }
            }
        }
        let line = not_utf8("/srv/in/bad\u{FFFD}name").message;
        assert_eq!(line, format!("/srv/in/bad\u{FFFD}name: not copied: {}", crate::cp::tree::NOT_UTF8));
    }

    #[test]
    fn df_s_sizes_and_shares() {
        assert_eq!(human_size(512), "512B");
        assert_eq!(human_size(1536), "1.5K");
        assert_eq!(percent(1, 4), 25);
        assert_eq!(percent(1, 0), 0);
    }
}
