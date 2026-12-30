//! The steps of a copy by exec that move a file, up and down. Each writes
//! under a temporary name, compares the digests, then renames, as
//! `--no-clobber`, `--update` and `--backup` ask (T-473). A failure removes
//! the temporary file, except a broken connection's: the next attempt writes
//! on in it (T-136), up with `cat >>`, down with `tail -c`.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use podssh_ssh::exec;
use podssh_ssh::sftp::DATA_WAIT;
use podssh_ssh::{Connection, Log};
use sha2::{Digest, Sha256};

use super::{command, failed, step_failed, Far, Kind, Named};
use crate::cp::clobber::{self, Mode, Seen};
use crate::cp::delta::{self, Full};
use crate::cp::digest::{self, Sum};
use crate::cp::gauge;
use crate::cp::in_place;
use crate::cp::link::Meter;
use crate::cp::meta::{self, Stamp};
use crate::cp::pipe::Shape;
use crate::cp::resume::{self, Progress};
use crate::cp::special;
use crate::cp::transfer::{self, Cause, Done, Failed};
use crate::exitmap::Fault;

/// A piece of a copy up: a multiple of 3, so that base64 pads only the last.
const PIECE: usize = 24 * 1024;

/// The part of a script that makes the empty `$1` private. A server with no
/// `chmod`, or a file system with no modes, has what the umask gave.
const PRIVATE: &str = "chmod 600 \"$1\" 2>/dev/null; ";

/// Fill `buf` from `reader`, short only at the end.
fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match reader.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

impl Far {
    /// Copy the local file `source` to `dest` on the server, or write on in
    /// the copy that `progress` holds.
    #[allow(clippy::too_many_arguments)]
    pub async fn up(
        &self,
        handle: &Connection,
        source: &str,
        dest: &str,
        many: bool,
        log: &Log,
        progress: &mut Progress,
        meter: &Meter,
        shape: Shape,
    ) -> Result<Done, Failed> {
        let (keep, inplace) = (shape.keep, shape.inplace);
        let local = Path::new(source);
        let said =
            |e: std::io::Error| failed(Fault::NoInput, format!("{source}: {}", crate::cp::words::source_said(&e)));
        let before = std::fs::metadata(local).map_err(said)?;
        if !before.is_file() {
            return Err(failed(Fault::NoInput, format!("{source}: not a regular file; podssh cp copies files")));
        }
        let name = local
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| failed(Fault::NoInput, format!("{source}: the name is not UTF-8")))?;
        let target = match &progress.target {
            Some(target) => target.clone(),
            None => self.target(handle, dest, name, many).await?,
        };
        // --inplace: into the destination itself, never through a link
        // (T-147).
        if inplace && (self.is_link(handle, &target).await? || self.kind(handle, &target).await? == Kind::Dir) {
            let why = format!("{target}: a symbolic link or a directory; --inplace writes into a file");
            return Err(failed(Fault::Usage, why));
        }
        // --no-clobber and --update look before any byte goes (T-473).
        if shape.clobber.mode != Mode::Replace && progress.temp.is_none() {
            let dest = self.seen(handle, &target, shape.clobber.mode == Mode::Update).await?;
            if let Some(skip) = clobber::judged(shape.clobber, &target, Seen::of_local(&before), dest, log) {
                return Ok(clobber::skipped(source, &target, skip));
            }
        }
        // A device or a FIFO there takes the bytes into itself: no rename
        // replaces it, and no digest can read them back (T-1038).
        let there = if progress.temp.is_none() { Some(self.kind(handle, &target).await?) } else { None };
        let device = there == Some(Kind::Other);
        // --delta: the copy by exec sends the whole file, and says so (T-470).
        let said = if shape.delta {
            let old = matches!(self.kind(handle, &target).await?, Kind::File(n) if n > 0);
            Some(delta::full(source, if old { Full::ByExec } else { Full::NoOld }, progress, log))
        } else {
            None
        };
        // What came before the break is what the far file holds once its
        // writer, which the break may have left running, stops adding to it.
        let mut kept = None;
        if let Some(temp) = progress.temp.clone() {
            match self.settled(handle, &temp).await? {
                Some(size) if size <= before.len() => kept = Some((temp, size)),
                _ if !resume::is_temp(&temp) => {}
                _ => self.remove(handle, &temp).await,
            }
        }
        let (temp, start) = match kept {
            Some((temp, size)) => {
                progress.offset = size;
                log.verbose(&format!("{source}: continuing {temp} at byte {size} by exec"));
                (temp, size)
            }
            None => {
                let (dir, leaf) = transfer::split_remote(&target);
                let into = inplace || device;
                let temp = if into { target.clone() } else { format!("{dir}{}", transfer::temp_name(leaf)) };
                progress.begin(&target, &temp);
                progress.made = inplace && there == Some(Kind::Missing);
                log.verbose(&format!("{source}: writing {temp} by exec"));
                (temp, 0)
            }
        };
        // A new temporary file only (set -C); the destination itself is cut
        // where it is, so that its inode stays (T-147); a device is not cut.
        // A new file is private before its first byte: a default ACL of the
        // directory goes before the umask.
        let make = match (start, inplace || device) {
            (0, false) => format!("umask 077; set -C; : > \"$1\" || exit 1; {PRIVATE}"),
            (0, true) if progress.made => format!("umask 077; : > \"$1\" || exit 1; {PRIVATE}"),
            _ => String::new(),
        };
        let fill = match (start == 0 && make.is_empty(), self.raw) {
            (true, true) => "exec cat > \"$1\"",
            (true, false) => "exec base64 -d > \"$1\"",
            (false, true) => "exec cat >> \"$1\"",
            (false, false) => "exec base64 -d >> \"$1\"",
        };
        let cmd = command(&format!("{make}{fill}"), &[&temp]).map_err(|why| failed(Fault::Usage, why))?;
        let copied = async {
            let mut file = std::fs::File::open(local).map_err(|e| failed(Fault::NoInput, format!("{source}: {e}")))?;
            let mut hasher = Sha256::new();
            resume::hash_prefix(&mut file, &mut hasher, start)
                .map_err(|e| failed(Fault::NoInput, format!("{source}: {e}")))?;
            let mut sent = start;
            let raw = self.raw;
            let mut spent = None;
            let mut grew = false;
            // The bytes as the command takes them feed the run's gauge (T-472).
            let mut bar = gauge::Gauge::new(source, before.len(), start);
            let mut fill = |piece: &mut Vec<u8>| {
                let mut buf = vec![0u8; PIECE];
                let n = read_full(&mut file, &mut buf)?;
                if sent + n as u64 > before.len() {
                    grew = true;
                    return Err(std::io::Error::other("the file changed while it was read"));
                }
                // Before the relay's limits, a new session goes on (T-137).
                if n > 0 {
                    if let Some(f) = meter.spent(n as u64) {
                        spent = Some(f);
                        return Err(std::io::Error::other("the relay session is near its limits"));
                    }
                }
                hasher.update(&buf[..n]);
                sent += n as u64;
                // Sent, not yet known to be written: a break counts the far
                // file again before it goes on.
                progress.advance(sent);
                bar.set(sent);
                if raw {
                    piece.extend_from_slice(&buf[..n]);
                } else if n > 0 {
                    piece.extend_from_slice(base64::engine::general_purpose::STANDARD.encode(&buf[..n]).as_bytes());
                }
                Ok(())
            };
            let got = exec::send(handle, &cmd, DATA_WAIT, 4096, &mut fill, &mut |_| Ok(())).await;
            bar.finish();
            let got = got.map_err(|e| {
                spent
                    .take()
                    .or_else(|| grew.then(|| transfer::changed(source)))
                    .unwrap_or_else(|| step_failed(&temp, e))
            })?;
            if got.status != Some(0) {
                let why = String::from_utf8_lossy(&got.stderr);
                let (dir, _) = transfer::split_remote(&target);
                // dash says "Directory nonexistent" for each ENOENT, also in a
                // directory that is there and refuses the name (/proc), T-1039.
                let there = self.kind(handle, if dir.is_empty() { "." } else { dir }).await.ok() == Some(Kind::Dir);
                let missing = transfer::says_no_directory(&why) && !there;
                return Err(failed(Fault::CantCreate, transfer::not_made(&target, dir, missing, why.trim())));
            }
            let after = std::fs::metadata(local).map_err(|e| failed(Fault::NoInput, format!("{source}: {e}")))?;
            if after.len() != sent || after.modified().ok() != before.modified().ok() {
                return Err(transfer::changed(source));
            }
            let sum: Sum = hasher.finalize().into();
            if device {
                let how = special::NOT_READ_BACK.to_string();
                return Ok(Done { delta: said, ..special::done(source, &target, sent, sum, how) });
            }
            let (far, how) = self.digest(handle, &temp, sent).await?;
            transfer::compare(&sum, &far, &how, source)?;
            // The source's mode, or the far file's that `podssh edit` keeps;
            // from Windows that of the file there, else the far side's own.
            let mut stamp = Stamp::of_local(&before);
            stamp.mode = shape.mode.or(stamp.mode);
            let mut named = Named::Copy;
            if stamp.mode.is_none() {
                named = if !inplace || progress.made { Named::NewCopy } else { Named::Copy };
                stamp.mode = if progress.made { None } else { self.mode_there(handle, &target).await? };
            }
            let placed = self.rename(handle, &temp, &target, &stamp, keep, shape.clobber, named, log).await?;
            // A name that came during the copy stays as it is (T-473).
            if let Some(skip) = placed.skipped {
                return Ok(clobber::skipped(source, &target, skip));
            }
            Ok(Done {
                source: source.into(),
                destination: target.clone(),
                bytes: sent,
                sum: Some(sum),
                verified_by: how,
                delta: said,
                backup: placed.backup,
                ..Done::default()
            })
        }
        .await;
        let copied = copied.map_err(|f| match (device, inplace) {
            (true, _) => special::failed(f, &target, special::DEVICE_OR_FIFO),
            (false, true) => in_place::damaged(f, &target),
            (false, false) => f,
        });
        match &copied {
            // Only what the far file held at the start is known to be there;
            // the next attempt counts it again.
            Err(f) if matches!(f.cause, Cause::Broke | Cause::Spent) => {
                progress.offset = start;
                progress.save();
            }
            Err(_) => {
                if temp != target {
                    self.remove(handle, &temp).await;
                }
                progress.clear();
            }
            Ok(_) => progress.clear(),
        }
        copied
    }

    /// Copy `source` on the server to the local `dest`, or write on in the
    /// copy that `progress` holds.
    #[allow(clippy::too_many_arguments)]
    pub async fn down(
        &self,
        handle: &Connection,
        source: &str,
        dest: &str,
        many: bool,
        log: &Log,
        progress: &mut Progress,
        meter: &Meter,
        shape: Shape,
    ) -> Result<Done, Failed> {
        let (keep, inplace) = (shape.keep, shape.inplace);
        // What -p and --owner keep, read before anything reads the file and
        // so changes its access time: BusyBox's `wc -c` of `kind` reads it
        // (T-146).
        let stamp = if keep.times || keep.owner { self.stamp(handle, source).await? } else { None };
        let size = match self.kind(handle, source).await? {
            Kind::File(n) => n,
            Kind::Missing => return Err(failed(Fault::NoInput, format!("{source}: no such file or directory"))),
            Kind::Unreadable => return Err(failed(Fault::NoInput, format!("{source}: permission denied"))),
            Kind::Dir | Kind::Other => {
                return Err(failed(Fault::NoInput, format!("{source}: not a regular file; podssh cp copies files")))
            }
        };
        let (_, name) = transfer::split_remote(source.trim_end_matches('/'));
        if name.is_empty() || name == "." || name == ".." {
            return Err(failed(Fault::NoInput, format!("{source}: names no file")));
        }
        let target = match &progress.target {
            Some(target) => PathBuf::from(target),
            None => transfer::local_target(dest, name, many)?,
        };
        // --no-clobber and --update look before any byte goes (T-473): the
        // far time from `stat`, which -p read already.
        if shape.clobber.mode != Mode::Replace && progress.temp.is_none() {
            let mtime = match (&stamp, shape.clobber.mode) {
                (Some(stamp), _) => stamp.mtime,
                (None, Mode::Update) => self.stamp(handle, source).await?.and_then(|s| s.mtime),
                (None, _) => None,
            };
            let seen = Seen { mtime, size };
            if let Some(kept) = clobber::before_local(source, &target, seen, shape.clobber, false, log)? {
                return Ok(kept);
            }
        }
        // --delta: the copy by exec sends the whole file, and says so (T-470).
        let said = shape.delta.then(|| {
            let old = std::fs::metadata(&target).is_ok_and(|m| m.is_file() && m.len() > 0);
            delta::full(source, if old { Full::ByExec } else { Full::NoOld }, progress, log)
        });
        // Without `tail` no read starts past the first byte: start over.
        if !self.tools.contains("tail") {
            progress.offset = 0;
        }
        progress.begin_sequential();
        if inplace {
            in_place::check_local(&target)?;
        }
        // A device or a FIFO here takes the bytes into itself (T-1038).
        let device = special::local(&target);
        let (temp, file, start) = match (device, inplace) {
            (Some(kind), _) => {
                progress.clear();
                (target.clone(), special::open_local(&target, kind)?, 0)
            }
            (None, true) => in_place::open_local(&target, progress)?,
            (None, false) => resume::local_temp(&target, size, progress, false)?,
        };
        let shown = temp.display().to_string();
        log.verbose(&match start {
            0 => format!("{source}: writing {shown} by exec"),
            n => format!("{source}: continuing {shown} at byte {n} by exec"),
        });
        let mut out = Some(file);
        let copied = async {
            let mut hasher = Sha256::new();
            if let Some(f) = out.as_mut() {
                resume::hash_prefix(f, &mut hasher, start)
                    .map_err(|e| failed(Fault::CantCreate, format!("{shown}: {e}")))?;
            }
            let mut came = start;
            let mut spent = None;
            let mut grew = false;
            // The bytes as they come feed the run's gauge (T-472).
            let mut bar = gauge::Gauge::new(source, size, start);
            let read = self
                .read(handle, source, start, &mut |bytes| {
                    // More than `wc -c` gave: the far file grows (T-267).
                    if came + bytes.len() as u64 > size {
                        grew = true;
                        return Err(std::io::Error::other("the file changed while it was read"));
                    }
                    // Before the relay's limits, a new session goes on (T-137).
                    if let Some(f) = meter.spent(bytes.len() as u64) {
                        spent = Some(f);
                        return Err(std::io::Error::other("the relay session is near its limits"));
                    }
                    hasher.update(bytes);
                    out.as_mut().map_or(Ok(()), |f| f.write_all(bytes))?;
                    came += bytes.len() as u64;
                    progress.advance(came);
                    bar.set(came);
                    Ok(())
                })
                .await;
            bar.finish();
            read.map_err(|e| spent.take().or_else(|| grew.then(|| transfer::changed(source))).unwrap_or(e))?;
            if came != size {
                return Err(failed(Fault::SessionFault, format!("{source}: {came} bytes came, and wc -c gave {size}")));
            }
            // Into a device: nothing to cut, to read back, or to stamp.
            if let Some(kind) = device {
                let f = out.take().ok_or_else(|| failed(Fault::CantCreate, format!("{shown}: not open")))?;
                special::ended(f, &target, kind)?;
                let sum: Sum = hasher.finalize().into();
                let (far, how) = self.digest(handle, source, size).await?;
                transfer::compare(&sum, &far, &how, source)?;
                return Ok(Done { delta: said, ..special::done(source, &shown, came, sum, how) });
            }
            if let Some(f) = out.take() {
                // Into the destination itself: its old bytes past the end go.
                let cut = if inplace { f.set_len(came) } else { Ok(()) };
                cut.and_then(|()| f.sync_all()).map_err(|e| failed(Fault::CantCreate, format!("{shown}: {e}")))?;
            }
            let sum: Sum = hasher.finalize().into();
            let on_disk = digest::of_file(&temp).map_err(|e| failed(Fault::CantCreate, format!("{shown}: {e}")))?;
            transfer::compare(&sum, &on_disk, "this disk", &shown)?;
            let (far, how) = self.digest(handle, source, size).await?;
            transfer::compare(&sum, &far, &how, source)?;
            match &stamp {
                Some(stamp) => meta::set_local(&temp, stamp, keep, log)?,
                None if keep.times || keep.owner => meta::note(
                    log,
                    "stat",
                    "the server has no stat that podssh reads: the copy by exec kept no times and no owner",
                ),
                None => {}
            }
            let done = clobber::done_here(source, &temp, &target, came, sum, how, shape, log)?;
            Ok(Done { delta: said, ..done })
        }
        .await;
        drop(out);
        let copied = copied.map_err(|f| match device {
            Some(kind) => special::failed(f, &shown, kind.what()),
            None if inplace => in_place::damaged(f, &shown),
            None => f,
        });
        match &copied {
            Err(f) if matches!(f.cause, Cause::Broke | Cause::Spent) => progress.save(),
            Err(_) => {
                if temp != target {
                    let _ = std::fs::remove_file(&temp);
                }
                progress.clear();
            }
            Ok(_) => progress.clear(),
        }
        copied
    }
}
