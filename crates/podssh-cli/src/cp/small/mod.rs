//! Many small files at once over the one SFTP session of a connection
//! (T-1309). A file costs some round trips whatever its size, so 2,000 files
//! one after the other take the sum of them: 30 minutes at 285 ms. Here the
//! steps of up to [`MOST`] files are in flight together, and the steps of one
//! file that need no answer go together too: three round trips up
//! ([`store`]), two down ([`fetch`]), whatever the count.
//!
//! **Only the plain case goes here**: a regular file of one write at most onto
//! a name that is missing or a regular file. For each other one, and for each
//! answer that is not the plain one, the file goes again by the road of one
//! file ([`super::bysftp`]), which says what is wrong in its own words. What
//! holds there holds here: a new private temporary name, the digest of both
//! sides compared, then the rename.
//!
//! **How many at once** follows the way ([`Width`]): it begins with few, and
//! grows while a file takes no longer than the first ones did, so that a slow
//! line never has more waiting than it carries within a reply's limit.

pub(super) mod fetch;
mod here;
pub(super) use here::modified;
pub(super) mod store;
mod sums;
mod width;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

use futures_util::stream::{FuturesUnordered, StreamExt};
use podssh_ssh::sftp::{Sftp, SftpError};

use super::clobber::Clobber;
use super::gauge::Gauge;
use super::journal::{Entry, Journal};
use super::lanes::{Ended, Run, Slot};
use super::link::{Link, Road};
use super::meta::{self, Stamp};
use super::operand::Operand;
use super::pipe::Shape;
use super::resume;
use super::transfer::{self, Done, Failed, Side};
use fetch::Fetched;
use width::Width;

/// The small files in flight at most, each with one open file there.
pub(super) const MOST: usize = 256;

/// The bytes of files that are here and wait for the far digest, at most.
const HELD: u64 = 32 << 20;

/// The local files written at once: each ends with a sync of the disk.
const STORING: usize = 16;

/// Why a small file has no answer here.
#[derive(Debug)]
pub(super) enum Not {
    /// Not the plain case, and why: the road of one file copies it.
    Plain(String),
    /// The connection broke, or its session is spent: the next one goes on.
    Again(Failed),
}

impl Not {
    pub(super) fn of(e: SftpError, side: Side) -> Not {
        match e {
            SftpError::Closed(_) | SftpError::Timeout { .. } => Not::Again(transfer::from_sftp(e, side)),
            e => Not::Plain(podssh_ws::text::said(&e)),
        }
    }

    pub(super) fn plain(why: impl std::fmt::Display) -> Not {
        Not::Plain(why.to_string())
    }
}

/// Whether the files of a run of `shape` may go here: no flag that asks a look
/// or a step of its own for each file.
pub(super) fn fits(shape: &Shape) -> bool {
    let keep = shape.keep;
    let plain = !shape.delta && !shape.inplace && shape.mode.is_none() && !keep.owner && !keep.sparse;
    shape.small > 1 && plain && shape.clobber == Clobber::default()
}

/// The largest small file over `sftp`: one write, and one read that would
/// show a byte more.
pub(super) fn largest(sftp: &Sftp) -> u64 {
    u64::from(sftp.write_len().min(sftp.read_len().saturating_sub(1)))
}

/// The files of `waiting` over `link`: what was done, and the files that are
/// left for the other road.
pub(super) async fn round(
    link: &Link,
    waiting: Vec<Slot>,
    run: &Run<'_>,
    shape: Shape,
) -> (Ended, Vec<Slot>) {
    let journal = run.journal;
    let Road::Sftp(sftp) = &link.road else { unreachable!("small files go over SFTP") };
    let (turned, queue): (Vec<Slot>, Vec<Slot>) = waiting.into_iter().partition(|slot| slot.odd);
    let mut ended = Ended { answers: Vec::new(), large: Vec::new(), again: Vec::new(), stop: None };
    let mut rest = turned;
    if queue.is_empty() {
        return (ended, rest);
    }
    let up = matches!(run.files[queue[0].at].0, Operand::Local(_));
    let room = super::chunks::share(shape.pipe, 1, link.meter.through_relay()).in_flight;
    let most = shape.small.min(sftp.open_files().map_or(64, |n| (n / 2).clamp(1, MOST as u64) as usize));
    let mut way = Width::new(most, u64::from(room.min(sftp.limits().in_flight)));
    let count = queue.len();
    let queue = VecDeque::from(queue);
    if up {
        upward(link, sftp, queue, run, shape, journal, &mut way, &mut ended, &mut rest).await;
    } else {
        downward(link, sftp, queue, run, shape, journal, &mut way, &mut ended, &mut rest).await;
    }
    run.log.verbose(&format!("{count} files, {} small ones at once at most", way.widest()));
    (ended, rest)
}

impl Ended {
    /// The end of one small file: its answer, its turn on the other road, or
    /// the next connection.
    fn took(&mut self, run: &Run<'_>, rest: &mut Vec<Slot>, mut slot: Slot, got: Result<super::session::Answer, Not>) {
        match got {
            Ok(answer) => self.answers.push((slot.at, answer)),
            Err(Not::Plain(why)) => {
                let name = super::session::shown(&run.files[slot.at].0);
                run.log.verbose(&format!("{name}: goes by itself: {why}"));
                slot.odd = true;
                rest.push(slot);
            }
            Err(Not::Again(why)) => {
                self.stop.get_or_insert(why);
                self.again.push(slot);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn upward(
    link: &Link,
    sftp: &Sftp,
    mut queue: VecDeque<Slot>,
    run: &Run<'_>,
    shape: Shape,
    journal: &Journal,
    way: &mut Width,
    ended: &mut Ended,
    rest: &mut Vec<Slot>,
) {
    let largest = largest(sftp);
    let mut flying = FuturesUnordered::new();
    loop {
        while ended.stop.is_none() && way.free() {
            let Some(mut slot) = queue.pop_front() else { break };
            let (Operand::Local(from), Operand::Remote(to)) = &run.files[slot.at] else { unreachable!("files go up") };
            let len = match std::fs::metadata(from) {
                Ok(m) if m.is_file() && m.len() <= largest && !meta::is_sparse(&m) => m.len(),
                _ => {
                    slot.odd = true;
                    rest.push(slot);
                    continue;
                }
            };
            way.went(len);
            flying.push(async move {
                let began = Instant::now();
                let got = one_up(link, sftp, from, &to.path, run, shape, journal).await;
                (slot, len, began.elapsed(), got)
            });
        }
        let Some((slot, len, took, got)) = flying.next().await else { break };
        way.came(len, took, got.is_ok());
        ended.took(run, rest, slot, got);
    }
    // What nobody took waits for the next connection.
    ended.again.extend(queue);
}

/// One small local file `from` to the far `to`.
async fn one_up(
    link: &Link,
    sftp: &Sftp,
    from: &str,
    to: &str,
    run: &Run<'_>,
    shape: Shape,
    journal: &Journal,
) -> Result<super::session::Answer, Not> {
    let before = resume::local(from).map_err(|f| Not::Plain(f.message))?;
    let seen = std::fs::metadata(from).map_err(Not::plain)?;
    let data = std::fs::read(from).map_err(Not::plain)?;
    let target = match (run.many, std::path::Path::new(from).file_name().and_then(|n| n.to_str())) {
        (false, _) => to.to_string(),
        (true, Some(name)) => super::tree_copy::remote_join(to, name),
        (true, None) => return Err(Not::plain("its name is no text")),
    };
    // The bytes go up once and come back once at most.
    if let Some(spent) = link.meter.spent(2 * data.len() as u64) {
        return Err(Not::Again(spent));
    }
    super::rate::take(data.len() as u64).await;
    let mut bar = Gauge::new(from, seen.len(), 0);
    let (dir, leaf) = transfer::split_remote(&target);
    let goes = store::Goes {
        data: &data,
        stamp: Stamp::of_local(&seen),
        target: &target,
        temp: format!("{dir}{}", journal.temp(leaf)),
        left_before: journal.went_on(),
    };
    // The source as it was before its bytes were read, and after.
    let same = || resume::local(from).is_ok_and(|now| now == before) && seen.len() == data.len() as u64;
    let stored = store::store(sftp, &link.meter.new_files, &goes, shape.keep, same, run.log).await?;
    bar.set(data.len() as u64);
    let entry = Entry { size: data.len() as u64, mtime: stored.mtime.map(u128::from), sum: stored.sum };
    journal.add(&target, &before.key(), &entry);
    let done = Done {
        source: from.into(),
        destination: target,
        bytes: data.len() as u64,
        sum: Some(stored.sum),
        verified_by: stored.how.into(),
        not_atomic: stored.not_atomic,
        ..Done::default()
    };
    Ok(Ok((done, before)))
}

#[allow(clippy::too_many_arguments)]
async fn downward(
    link: &Link,
    sftp: &Sftp,
    mut queue: VecDeque<Slot>,
    run: &Run<'_>,
    shape: Shape,
    journal: &Journal,
    way: &mut Width,
    ended: &mut Ended,
    rest: &mut Vec<Slot>,
) {
    let largest = largest(sftp);
    let sums = sums::Far::new(link.handle(), sftp);
    let (mut flying, mut summing, mut storing) =
        (FuturesUnordered::new(), FuturesUnordered::new(), FuturesUnordered::new());
    // The files that are here and wait for the far digest, and for the disk.
    let (mut unsummed, mut ready): (Vec<(Slot, Fetched)>, VecDeque<(Slot, Fetched)>) = Default::default();
    let mut held = 0u64;
    loop {
        while ended.stop.is_none() && held < HELD && way.free() {
            let Some(slot) = queue.pop_front() else { break };
            let Operand::Remote(from) = &run.files[slot.at].0 else { unreachable!("files go down") };
            way.went(0);
            flying.push(async move {
                let began = Instant::now();
                let got = fetch::fetch(sftp, &from.path, largest, &link.meter).await;
                (slot, began.elapsed(), got)
            });
        }
        // One command gives the digests of all that wait, while the next
        // files come: the more wait, the more one command takes.
        if summing.is_empty() && !unsummed.is_empty() {
            let batch = std::mem::take(&mut unsummed);
            summing.push(sums.compare(batch));
        }
        // The disk here takes a few at once, a second server as many as it likes.
        while storing.len() < if run.to.is_some() { MOST } else { STORING } {
            let Some((slot, got)) = ready.pop_front() else { break };
            let file = &run.files[slot.at];
            storing.push(async move {
                let size = got.data.len() as u64;
                let stored = match (file, run.to) {
                    ((Operand::Remote(from), Operand::Local(to)), _) => {
                        one_here(&from.path, to, got, run, shape, journal).await
                    }
                    ((Operand::Remote(from), Operand::Remote(to)), Some(link)) => {
                        one_there(link, &from.path, &to.path, got, run, shape, journal).await
                    }
                    _ => unreachable!("files go down, or to a second server"),
                };
                (slot, size, stored)
            });
        }
        tokio::select! {
            Some((slot, took, got)) = flying.next(), if !flying.is_empty() => {
                way.came(0, took, got.is_ok());
                match got {
                    Ok(got) => {
                        held += got.data.len() as u64;
                        if got.how.is_some() { ready.push_back((slot, got)) } else { unsummed.push((slot, got)) }
                    }
                    Err(not) => ended.took(run, rest, slot, Err(not)),
                }
            }
            Some(batch) = summing.next(), if !summing.is_empty() => {
                for (slot, got, not) in batch {
                    match not {
                        None => ready.push_back((slot, got)),
                        Some(not) => {
                            held -= got.data.len() as u64;
                            ended.took(run, rest, slot, Err(not));
                        }
                    }
                }
            }
            Some((slot, size, stored)) = storing.next(), if !storing.is_empty() => {
                held -= size;
                ended.took(run, rest, slot, stored);
            }
            else => break,
        }
    }
    ended.again.extend(queue);
}

/// The bytes of one small file of a server onto their name on another
/// (T-1425): no byte of them on a disk here.
async fn one_there(
    link: &Link,
    from: &str,
    to: &str,
    got: Fetched,
    run: &Run<'_>,
    shape: Shape,
    journal: &Journal,
) -> Result<super::session::Answer, Not> {
    let sftp = super::tree_copy::sftp_on(link).ok_or_else(|| Not::plain("no SFTP there"))?;
    if got.data.len() as u64 > largest(sftp) {
        return Err(Not::plain("more than one write"));
    }
    if let Some(spent) = link.meter.spent(2 * got.data.len() as u64) {
        return Err(Not::Again(spent));
    }
    let (dir, leaf) = transfer::split_remote(to);
    let mut bar = Gauge::new(from, got.data.len() as u64, 0);
    let stamp = Stamp::of_far(&got.attrs, 0o777);
    let temp = format!("{dir}{}", journal.temp(leaf));
    let goes = store::Goes { data: &got.data, stamp, target: to, temp, left_before: journal.went_on() };
    let stored = store::store(sftp, &link.meter.new_files, &goes, shape.keep, || true, run.log).await?;
    let size = got.data.len() as u64;
    bar.set(size);
    let before = resume::Before::Sftp { size: Some(size), mtime: stamp.mtime };
    let entry = Entry { size, mtime: stored.mtime.map(u128::from), sum: stored.sum };
    journal.add(to, &before.key(), &entry);
    let done = Done {
        source: from.into(),
        destination: to.into(),
        bytes: size,
        sum: Some(stored.sum),
        verified_by: stored.how.into(),
        not_atomic: stored.not_atomic,
        mode: stamp.mode,
        ..Done::default()
    };
    Ok(Ok((done, before)))
}

/// The bytes of one small far file onto their local name.
async fn one_here(
    from: &str,
    to: &str,
    got: Fetched,
    run: &Run<'_>,
    shape: Shape,
    journal: &Journal,
) -> Result<super::session::Answer, Not> {
    let (_, name) = transfer::split_remote(from.trim_end_matches('/'));
    let target = match run.many {
        true => transfer::local_target(to, name, true).map_err(|f| Not::Plain(f.message))?,
        false => PathBuf::from(to),
    };
    let leaf = target.file_name().and_then(|n| n.to_str()).ok_or_else(|| Not::plain("its name is no text"))?;
    let temp = target.with_file_name(journal.temp(leaf));
    let (sum, how, size) = (got.sum, got.how.clone().unwrap_or_default(), got.data.len() as u64);
    let mut bar = Gauge::new(from, size, 0);
    let stamp = Stamp::of_far(&got.attrs, 0o777);
    let mtime = here::store(target.clone(), temp, got, stamp, shape.keep, journal.went_on(), run.log).await?;
    bar.set(size);
    let shown = target.display().to_string();
    let before = resume::Before::Sftp { size: Some(size), mtime: stamp.mtime };
    journal.add(&shown, &before.key(), &Entry { size, mtime, sum });
    let done = Done {
        source: from.into(),
        destination: shown,
        bytes: size,
        sum: Some(sum),
        verified_by: how,
        mode: stamp.mode,
        ..Done::default()
    };
    Ok(Ok((done, before)))
}

#[cfg(all(test, unix))]
mod tests;
