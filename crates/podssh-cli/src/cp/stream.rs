//! A copy from one server to another through this process (T-1425): the bytes
//! come over one connection and go over the other, and none is on a disk here.
//! A file goes as chunks, several at once, each end with a digest of its own;
//! small files go as `small` takes them; a folder goes with what it holds. After
//! a break, or a kill and the same command, the copy goes on: a large file by
//! its side file (`resume`), the files of a folder by the journal. Two
//! connections are open at once, one to each server, which a copy over a local
//! file never had.
//!
//! What only the road over a local file can do stays there: a server with no
//! SFTP, `--delta`, `--inplace`, and a device or a FIFO as the destination.

use std::sync::Arc;

use futures_util::stream::{self, StreamExt};
use podssh_ssh::sftp::{FileAttributes, OpenFlags, Sftp};
use podssh_ssh::Log;

use super::chunks::CHUNK;
use super::clobber::{self, Seen};
use super::journal::Journal;
use super::lanes::{Run, Slot};
use super::link::{self, Link};
use super::meta::{self, Stamp};
use super::operand::{Operand, Remote};
use super::patience::{Patience, Try};
use super::pipe::Shape;
use super::resume::{self, Progress};
use super::session::{named, Answer};
use super::transfer::{self, Cause, Done, Failed, Side};
use super::tree_copy::sftp_on;
use super::{bits, chunks, earlier, gauge, small, special};
use crate::exitmap::Fault;
use crate::ssh::resolve::Resolved;

/// The files of one chunk at most that go at once.
const MIDDLE: usize = 4;

/// The connections to both servers, each logged in.
pub(super) struct Both {
    pub from: Link,
    pub to: Link,
}

impl Both {
    pub(super) async fn close(self) {
        tokio::join!(self.from.close(), self.to.close());
    }

    pub(super) fn sftp(&self) -> (&Sftp, &Sftp) {
        let (Some(from), Some(to)) = (sftp_on(&self.from), sftp_on(&self.to)) else {
            unreachable!("both ends were opened for SFTP")
        };
        (from, to)
    }
}

/// Both connections, one login after the other, as each may ask a question;
/// `None` when a server has no SFTP. The failure names its server's operand.
pub(super) async fn open(resolved: &[Resolved], log: &Arc<Log>) -> Result<Option<Both>, (usize, Failed)> {
    let Some(from) = link::open(&resolved[0], log, false).await.map_err(|f| (0, f))? else { return Ok(None) };
    match link::open(&resolved[1], log, false).await {
        Ok(Some(to)) => Ok(Some(Both { from, to })),
        other => {
            from.close().await;
            other.map(|_| None).map_err(|f| (1, f))
        }
    }
}

/// What a copy needs besides its connections.
pub(super) struct Job<'a> {
    pub resolved: &'a [Resolved],
    pub log: &'a Arc<Log>,
    pub shape: Shape,
    pub journal: &'a Journal,
}

impl Job<'_> {
    /// Both servers, for the name of a side file.
    fn servers(&self) -> String {
        let of = |r: &Resolved| {
            let to = &r.options.destination;
            format!("{}@{}:{}", r.options.user, to.host, to.port)
        };
        format!("{} {}", of(&self.resolved[0]), of(&self.resolved[1]))
    }

    /// Each of `files`, many at once, over `both` and over new connections after
    /// a break: the answer of each, or `None` for one that nothing was left to
    /// try. `both` is `None` when the last connections broke.
    pub(super) async fn files(&self, both: &mut Option<Both>, files: &[(Operand, Operand)]) -> Vec<Option<Answer>> {
        let mut answers: Vec<Option<Answer>> = files.iter().map(|_| None).collect();
        let mut waiting: Vec<Slot> = (0..files.len()).map(Slot::new).collect();
        let (mut patience, mut looked, mut best) = (Patience::new(), false, 0);
        let warm = self.resolved.iter().any(|plan| plan.warm.is_some());
        let mut bulk = None;
        while !waiting.is_empty() {
            let now = match both.take() {
                Some(now) => now,
                None => match open(bulk.as_deref().unwrap_or(self.resolved), self.log).await {
                    Ok(Some(now)) => now,
                    Ok(None) => {
                        let why = Failed::new(Fault::RelayUnreachable, "SFTP is no longer available".into());
                        self.give_up(files, &waiting, &why, &mut answers);
                        break;
                    }
                    Err((_, mut f)) => {
                        if f.fault == Fault::RelayUnreachable {
                            if let Some(next) = patience.next() {
                                self.pause(waiting.len(), &f.message, next).await;
                                continue;
                            }
                            f = patience.over(f);
                        }
                        self.give_up(files, &waiting, &f, &mut answers);
                        break;
                    }
                },
            };
            let run = Run {
                files,
                many: false,
                log: self.log,
                journal: self.journal,
                server: self.servers(),
                port: 0,
                to: Some(&now.to),
            };
            if !std::mem::replace(&mut looked, true) {
                let (done, left) = earlier::done(&now.from, std::mem::take(&mut waiting), &run).await;
                done.into_iter().for_each(|(at, answer)| answers[at] = Some(answer));
                waiting = left;
            }
            let (stop, left) =
                self.round(&now, std::mem::take(&mut waiting), &run, &mut answers, warm && bulk.is_none()).await;
            waiting = left;
            let Some(why) = stop else {
                if !waiting.is_empty() {
                    // Only large files remain. Keep command channels on the warm connections.
                    now.close().await;
                    let plans: Result<Vec<_>, _> = self
                        .resolved
                        .iter()
                        .map(|plan| match &plan.warm {
                            Some(login) => login.own(),
                            None => Ok(plan.clone()),
                        })
                        .collect();
                    match plans {
                        Ok(plans) => bulk = Some(plans),
                        Err(why) => {
                            self.give_up(files, &waiting, &Failed::new(Fault::Config, why), &mut answers);
                            break;
                        }
                    }
                    continue;
                }
                *both = Some(now);
                continue;
            };
            self.journal.broken();
            now.close().await;
            // A file more, or a byte more of one in chunks: the way is good.
            let moved = answers.iter().flatten().count() as u64 * CHUNK + resume::bytes_in_parts();
            let advanced = moved > best;
            if advanced {
                best = moved;
                patience.moved();
            }
            if why.cause == Cause::Spent && advanced {
                continue;
            }
            let Some(next) = patience.next() else {
                self.give_up(files, &waiting, &patience.over(why), &mut answers);
                break;
            };
            self.pause(waiting.len(), &why.message, next).await;
        }
        answers
    }

    async fn pause(&self, files: usize, why: &str, next: Try) {
        let secs = next.pause.as_secs_f64();
        self.log.info(&format!("{files} files: {why}; new connections in {secs:.1} s ({})", next.said));
        tokio::time::sleep(next.pause).await;
    }

    /// No connection comes: each file that waits has this failure, with its part.
    fn give_up(&self, files: &[(Operand, Operand)], waiting: &[Slot], why: &Failed, answers: &mut [Option<Answer>]) {
        for slot in waiting {
            let (from, to) = pair(&files[slot.at]);
            let part = resume::part_of(&resume::side_name(&self.servers(), 0, &from.path, &to.path));
            let mut failed = named(why.clone(), None, false);
            if let Some(part) = part {
                failed.message.push_str(&super::words::kept(&[part]));
            }
            answers[slot.at] = Some(Err(failed));
        }
    }

    /// One pair of connections: the small files, then those of one chunk some at
    /// once, then each large one. Why it ended early, and the files left.
    async fn round(
        &self,
        now: &Both,
        waiting: Vec<Slot>,
        run: &Run<'_>,
        answers: &mut [Option<Answer>],
        defer_large: bool,
    ) -> (Option<Failed>, Vec<Slot>) {
        let mut rest = waiting;
        if small::fits(&self.shape) {
            let (ended, left) = small::round(&now.from, rest, run, self.shape).await;
            ended.answers.into_iter().for_each(|(at, answer)| answers[at] = Some(answer));
            rest = left;
            if ended.stop.is_some() {
                rest.extend(ended.again);
                rest.sort_by_key(|slot| slot.at);
                return (ended.stop, rest);
            }
        }
        rest.sort_by_key(|slot| slot.at);
        let mut stop = None;
        // Those of one chunk go side by side; `one` gives a large one back.
        for (at_once, large) in [(MIDDLE.min(self.shape.files), false), (1, true)] {
            if large && defer_large {
                break;
            }
            let copies = std::mem::take(&mut rest).into_iter().map(|slot| async move {
                let (from, to) = pair(&run.files[slot.at]);
                let got = self.one(now, from, to, large).await;
                (slot, got)
            });
            let mut copies = stream::iter(copies).buffer_unordered(at_once);
            while let Some((slot, got)) = copies.next().await {
                match got {
                    Ok(Some(answer)) => {
                        earlier::keep(self.journal, &answer, false);
                        answers[slot.at] = Some(answer);
                    }
                    Ok(None) => rest.push(slot),
                    Err(broke) => {
                        stop.get_or_insert(broke);
                        rest.push(slot);
                    }
                }
            }
            rest.sort_by_key(|slot| slot.at);
            if stop.is_some() {
                break;
            }
        }
        (stop, rest)
    }

    /// One file: its answer; `None` for one of more than a chunk when `large`
    /// is false; the failure of a connection that broke, for the next to go on.
    async fn one(&self, now: &Both, from: &Remote, to: &Remote, large: bool) -> Result<Option<Answer>, Failed> {
        let (sftp, _) = now.sftp();
        let before = match sftp.stat(&from.path).await.map_err(|e| transfer::from_sftp(e, Side::Source)) {
            Ok(attrs) if attrs.is_dir() => {
                let why = format!("{}: a directory; -r copies it", from.path);
                return Ok(Some(Err(Failed::new(Fault::NoInput, why))));
            }
            Ok(attrs) if !attrs.is_regular() => {
                let why = format!("{}: not a regular file; podssh cp copies files", from.path);
                return Ok(Some(Err(Failed::new(Fault::NoInput, why))));
            }
            Ok(attrs) => attrs,
            Err(f) if f.cause == Cause::Broke => return Err(f),
            Err(f) => return Ok(Some(Err(f))),
        };
        if !large && before.size.unwrap_or(0) > CHUNK {
            return Ok(None);
        }
        let state = resume::Before::Sftp { size: before.size, mtime: before.mtime };
        let side = resume::side_name(&self.servers(), 0, &from.path, &to.path);
        // A digest that differs after a copy went on: once more from the start.
        for again in [false, true] {
            let (mut progress, stale) = Progress::load(side.clone(), state.key());
            if let Some(stale) = stale.filter(|temp| resume::is_temp(temp)) {
                let _ = now.sftp().1.remove(&stale).await;
            }
            let went_on = progress.offset > 0 || !progress.chunks.is_empty();
            let copied = self.copy(now, from, to, &before, &mut progress).await;
            match copied {
                Ok(mut done) => {
                    done.kept = progress.earlier.min(done.bytes);
                    progress.clear();
                    return Ok(Some(Ok((done, state))));
                }
                Err(f) if matches!(f.cause, Cause::Broke | Cause::Spent) => {
                    progress.save();
                    return Err(f);
                }
                Err(f) => {
                    if let Some(temp) = progress.temp.clone().filter(|temp| resume::is_temp(temp)) {
                        let _ = now.sftp().1.remove(&temp).await;
                    }
                    progress.clear();
                    if f.cause != Cause::Digests || !went_on || again {
                        return Ok(Some(Err(f)));
                    }
                    self.log.info(&format!("{}; the copy starts once more from the first byte", f.message));
                }
            }
        }
        unreachable!("the second copy gives its answer")
    }

    async fn copy(
        &self,
        now: &Both,
        from: &Remote,
        to: &Remote,
        before: &FileAttributes,
        progress: &mut Progress,
    ) -> Result<Done, Failed> {
        let ((source, dest), log, shape) = (now.sftp(), self.log, self.shape);
        let (path, size) = (from.path.as_str(), before.size.unwrap_or(0));
        let far = |e| transfer::from_sftp(e, Side::Destination);
        let target = to.path.clone();
        if let Some(kind) = dest.stat(&target).await.ok().as_ref().and_then(special::far) {
            return Err(special::no_rename(&target, kind.what()));
        }
        let resumed = progress.temp.is_some();
        let looked = clobber::before_far(dest, path, &target, Seen::of_far(before), shape.clobber, resumed, log);
        if let Some(kept) = looked.await? {
            return Ok(kept);
        }
        let mut stamp = Stamp::of_far(before, 0o777);
        let learn = stamp.mode.is_none().then_some(&now.to.meter.new_files);
        if shape.keep.sparse {
            // far_temp truncates at the saved prefix so an old write cannot fill a new hole.
            progress.begin_sequential();
        }
        let kept = super::again::far_temp(dest, progress, size, shape.keep.sparse, learn.is_some(), log).await;
        let (temp, file) = match kept {
            Some((temp, file)) => {
                log.verbose(&format!("{path}: continuing {temp} at byte {}", progress.offset));
                (temp, file)
            }
            None => {
                let (dir, leaf) = transfer::split_remote(&target);
                let temp = format!("{dir}{}", transfer::temp_name(leaf));
                progress.begin(&target, &temp);
                let flags = OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE;
                let (file, new_mode) = bits::open(dest, &temp, flags, learn, log).await.map_err(|e| {
                    let mut failed = far(e);
                    if failed.cause == Cause::Answer {
                        let missing = transfer::says_no_directory(&failed.message);
                        failed.message = transfer::not_made(&target, dir, missing, &failed.message);
                    }
                    failed
                })?;
                progress.new_mode = new_mode;
                log.verbose(&format!("{path}: writing {temp} on the second server"));
                (temp, file)
            }
        };
        // The source is whole, so its digest is taken while its bytes go.
        let (went, near) = tokio::join!(
            chunks::across(&now.from, &now.to, path, &target, &temp, size, shape, progress),
            transfer::far_digest(now.from.handle(), source, path, size, Side::Source)
        );
        went?;
        if shape.keep.sparse {
            // A trailing hole must be visible before the destination digest is read.
            dest.fsetstat(&file, FileAttributes { size: Some(size), ..Default::default() }).await.map_err(far)?;
        }
        let (near, _) = near?;
        let (synced, sum, after) = tokio::join!(
            async {
                dest.fsync(&file).await?;
                dest.close(&file).await
            },
            transfer::far_digest(now.to.handle(), dest, &temp, size, Side::Destination),
            source.stat(path)
        );
        synced.map_err(far)?;
        let after = after.map_err(|e| transfer::from_sftp(e, Side::Source))?;
        if (after.size, after.mtime) != (before.size, before.mtime) {
            return Err(transfer::changed(path));
        }
        let (sum, how) = sum?;
        transfer::compare(&near, &sum, &how, path)?;
        if stamp.mode.is_none() {
            stamp.mode = progress.new_mode;
        }
        meta::set_far(dest, &temp, &stamp, shape.keep, log).await?;
        let placed = clobber::place_far(dest, &temp, &target, shape.clobber, log).await?;
        if let Some(skip) = placed.skipped {
            return Ok(clobber::skipped(path, &target, skip));
        }
        meta::times_after_rename(dest, &target, &stamp, shape.keep).await;
        Ok(Done {
            source: path.into(),
            destination: target,
            bytes: size,
            sum: Some(sum),
            verified_by: how,
            not_atomic: placed.not_atomic,
            backup: placed.backup,
            mode: stamp.mode,
            ..Done::default()
        })
    }
}

/// The file of a copy between two servers.
fn pair(file: &(Operand, Operand)) -> (&Remote, &Remote) {
    match file {
        (Operand::Remote(from), Operand::Remote(to)) => (from, to),
        _ => unreachable!("a copy between two servers has two far paths"),
    }
}

/// The files of the run count for its progress line.
pub(super) fn count(files: usize) {
    gauge::more_files(files);
}
