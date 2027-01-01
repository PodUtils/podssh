//! The files that an earlier run of the same command did (T-1309), by its
//! journal: each is looked at, both its source and its destination, many at
//! once, and one that is as the copy left it does not go again.

use futures_util::stream::{self, StreamExt};
use podssh_ssh::sftp::Sftp;

use super::journal::{Entry, Journal};
use super::lanes::{Run, Slot};
use super::link::{Link, Road};
use super::operand::Operand;
use super::session::{shown, Answer};
use super::small::modified;
use super::transfer::{self, Done, Side};
use super::{digest, gauge, resume, tree_copy};

/// The looks in flight.
// Reserve two channels for SFTP. OpenSSH permits ten sessions by default.
const AT_ONCE: usize = 8;

/// How a file that stays is checked, as `done` says it.
const BY: &str = "an earlier run";

/// The name that the copy of `source` to `dest` has in the journal.
fn named(source: &Operand, dest: &Operand, many: bool) -> Option<String> {
    match (source, dest) {
        (_, Operand::Local(to)) if !many => Some(to.clone()),
        (_, Operand::Remote(to)) if !many => Some(to.path.clone()),
        (Operand::Local(from), Operand::Remote(to)) => {
            let name = std::path::Path::new(from).file_name()?.to_str()?;
            Some(tree_copy::remote_join(&to.path, name))
        }
        (Operand::Remote(from), Operand::Local(to)) => {
            let (_, name) = transfer::split_remote(from.path.trim_end_matches('/'));
            Some(std::path::Path::new(to).join(name).display().to_string())
        }
        (Operand::Remote(from), Operand::Remote(to)) => {
            let (_, name) = transfer::split_remote(from.path.trim_end_matches('/'));
            Some(tree_copy::remote_join(&to.path, name))
        }
        _ => None,
    }
}

/// `answer` into the journal, as the road of one file gives it.
pub(super) fn keep(journal: &Journal, answer: &Answer, down: bool) {
    let Ok((done, before)) = answer else { return };
    if let (Some(sum), None) = (done.sum, done.skipped) {
        // The far time of change is not known here: the digest then decides.
        let mtime = down.then(|| modified(std::path::Path::new(&done.destination))).flatten();
        journal.add(&done.destination, &before.key(), &Entry { size: done.bytes, mtime, sum });
    }
}

/// The answers of the files that are done, and the others.
pub(super) async fn done(link: &Link, waiting: Vec<Slot>, run: &Run<'_>) -> (Vec<(usize, Answer)>, Vec<Slot>) {
    let Road::Sftp(sftp) = &link.road else { return (Vec::new(), waiting) };
    if !run.journal.any() {
        return (Vec::new(), waiting);
    }
    let looks = waiting.into_iter().map(|slot| async move {
        let found = one(link, sftp, &run.files[slot.at], run).await;
        (slot, found)
    });
    let found: Vec<(Slot, Option<Answer>)> = stream::iter(looks).buffer_unordered(AT_ONCE).collect().await;
    let (mut answers, mut left) = (Vec::new(), Vec::new());
    for (slot, answer) in found {
        match answer {
            Some(answer) => {
                gauge::passed();
                answers.push((slot.at, answer));
            }
            None => left.push(slot),
        }
    }
    left.sort_by_key(|slot| slot.at);
    if !answers.is_empty() {
        run.log.info(&format!("{} files are there from an earlier run of this copy", answers.len()));
    }
    (answers, left)
}

async fn one(link: &Link, sftp: &Sftp, (source, dest): &(Operand, Operand), run: &Run<'_>) -> Option<Answer> {
    let target = named(source, dest, run.many)?;
    if !run.journal.knows(&target) {
        return None;
    }
    let before = match source {
        Operand::Local(path) => resume::local(path).ok()?,
        Operand::Remote(far) => resume::far_over(sftp, &far.path).await.ok()?,
    };
    let entry = run.journal.done(&target, &before.key())?;
    // SFTP times have only second resolution. A rewrite of the same size
    // can match both stamps, so neither stamp proves that the bytes stayed.
    let local = |path: std::path::PathBuf| async move {
        tokio::task::spawn_blocking(move || digest::of_file(&path)).await.ok()?.ok()
    };
    let source_sum = match source {
        Operand::Local(path) => local(path.into()).await?,
        Operand::Remote(far) => {
            transfer::far_digest(link.handle(), sftp, &far.path, entry.size, Side::Source).await.ok()?.0
        }
    };
    if source_sum != entry.sum {
        return None;
    }
    let same = match dest {
        Operand::Remote(_) => {
            // Between two servers the destination is on the second one.
            let (link, sftp) = match run.to {
                None => (link, sftp),
                Some(to) => (to, tree_copy::sftp_on(to)?),
            };
            let now = sftp.lstat(&target).await.ok()?;
            now.is_regular()
                && now.size == Some(entry.size)
                && entry.mtime.is_none_or(|time| now.mtime.map(u128::from) == Some(time))
                && transfer::far_digest(link.handle(), sftp, &target, entry.size, Side::Destination)
                    .await
                    .is_ok_and(|(sum, _)| sum == entry.sum)
        }
        Operand::Local(_) => {
            let path = std::path::Path::new(&target);
            let now = std::fs::symlink_metadata(path).ok()?;
            now.is_file()
                && now.len() == entry.size
                && entry.mtime.is_none_or(|time| modified(path) == Some(time))
                && local(path.into()).await? == entry.sum
        }
    };
    same.then(|| {
        let (bytes, sum, kept) = (entry.size, Some(entry.sum), entry.size);
        let (source, destination, verified_by) = (shown(source), target, BY.to_string());
        Ok((Done { source, destination, bytes, sum, verified_by, kept, ..Done::default() }, before))
    })
}
