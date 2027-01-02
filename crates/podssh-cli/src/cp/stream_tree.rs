//! What a copy between two servers does around its files (T-1425): where the
//! source goes, the folders, the links and their stamps, what `--delete`,
//! `--dry-run` and `mv` ask, in the order and with the words of a folder up
//! (`tree_copy`).

use std::sync::Arc;

use podssh_ssh::Log;

use super::dry::{self, Planned};
use super::journal::Journal;
use super::mirror::{finish_deletes, note_unnamed, refused_root, Pending};
use super::moving::{self, After};
use super::operand::{Operand, Remote};
use super::plan::Plan;
use super::session::shown;
use super::stream::{count, open, Both, Job};
use super::transfer::{self, Failed, Side};
use super::tree::{self, Item, Tree};
use super::tree_copy::{far_dir_failed, kept, left_out, remote_join, skipped, under};
use super::tree_items::{far_dir, remove_far};
use super::{clobber, special, tree_dirs, tree_walk, Outcome};
use crate::exitmap::Fault;
use crate::ssh::resolve::Resolved;

/// The copy or the move of `plan`; `None` when it needs the road over a local
/// file, before anything was written.
pub(super) async fn through(plan: &Plan, resolved: &[Resolved], log: &Arc<Log>, after: After) -> Option<Outcome> {
    let shape = plan.shape;
    if shape.delta || shape.inplace {
        return None;
    }
    let (Operand::Remote(from), Operand::Remote(to)) = (&plan.sources[0], &plan.destination) else { return None };
    let mut outcome = Outcome { through: true, ..Outcome::default() };
    let both = match open(resolved, log).await {
        Ok(Some(both)) => both,
        Ok(None) => {
            log.verbose("one server has no SFTP: the copy goes over a file here");
            return None;
        }
        Err((side, failed)) => {
            let name = if side == 0 { shown(&plan.sources[0]) } else { shown(&plan.destination) };
            outcome.fail(log, name, failed);
            return Some(outcome);
        }
    };
    let (sftp, _) = both.sftp();
    let looked = if plan.tree.as_ref().is_none_or(|tree| tree.follow) {
        sftp.stat(&from.path).await
    } else {
        sftp.lstat(&from.path).await
    };
    let dir = looked.is_ok_and(|attrs| attrs.is_dir());
    let mut both = Some(both);
    match (&plan.tree, dir) {
        (Some(tree), true) => folder(&mut both, from, to, tree, plan, resolved, log, after, &mut outcome).await,
        _ => {
            let done = single(&mut both, from, to, plan, resolved, log, after, &mut outcome).await;
            if !done {
                if let Some(both) = both {
                    both.close().await;
                }
                return None;
            }
        }
    }
    if let Some(both) = both {
        both.close().await;
    }
    Some(outcome)
}

fn journal(resolved: &[Resolved], from: &Remote, to: &Remote, plan: &Plan) -> Journal {
    let of = |r: &Resolved| {
        let to = &r.options.destination;
        format!("{}@{}:{}", r.options.user, to.host, to.port)
    };
    let keeps = format!("{:?} {:?}", plan.shape.keep, plan.shape.clobber);
    Journal::open(&[&of(&resolved[0]), &of(&resolved[1]), &from.path, &to.path, &keeps])
}

/// One file. False when its destination takes bytes only from a file here.
#[allow(clippy::too_many_arguments)]
async fn single(
    both: &mut Option<Both>,
    from: &Remote,
    to: &Remote,
    plan: &Plan,
    resolved: &[Resolved],
    log: &Arc<Log>,
    after: After,
    outcome: &mut Outcome,
) -> bool {
    let Some(now) = both.as_ref() else { return true };
    if plan.dry_run {
        outcome.planned.push(Planned::step("copy", from.path.clone(), to.path.clone()));
        return true;
    }
    let name = from.path.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
    let dest = now.sftp().1;
    let target = match transfer::remote_target(dest, &to.path, &name, false).await {
        Ok(target) => target,
        Err(failed) => {
            outcome.fail(log, from.path.clone(), failed);
            return true;
        }
    };
    if dest.stat(&target).await.is_ok_and(|attrs| special::far(&attrs).is_some()) {
        return false;
    }
    count(1);
    let file = [(Operand::Remote(from.clone()), Operand::Remote(Remote { path: target, ..to.clone() }))];
    let journal = journal(resolved, from, to, plan);
    let job = Job { resolved, log, shape: plan.shape, journal: &journal };
    let answer = job.files(both, &file).await.pop().flatten();
    match answer {
        Some(Ok((mut done, before))) => {
            journal.finish();
            if let (After::Remove, None) = (after, done.skipped) {
                let removed = match both.as_ref() {
                    Some(now) => moving::remove_far(&now.from, &from.path, &before, &done).await,
                    None => Err(moving::not_removed(&from.path, "no connection was left")),
                };
                done.removed = Some(removed.is_ok());
                outcome.add(done);
                if let Err(failed) = removed {
                    outcome.fail(log, from.path.clone(), failed);
                }
            } else {
                outcome.add(done);
            }
        }
        Some(Err(failed)) => outcome.fail(log, from.path.clone(), failed),
        None => {}
    }
    true
}

#[allow(clippy::too_many_arguments)]
async fn folder(
    both: &mut Option<Both>,
    from: &Remote,
    to: &Remote,
    tree: &Tree,
    plan: &Plan,
    resolved: &[Resolved],
    log: &Arc<Log>,
    after: After,
    outcome: &mut Outcome,
) {
    let Some(now) = both.as_ref() else { return };
    let (source, dest) = now.sftp();
    let leaf = from.path.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
    // `DIR/.` copies what DIR holds (T-937), and so does the login directory.
    let contents = leaf == "." || leaf.is_empty();
    let there = dest.stat(&to.path).await;
    let saved = if tree.dry_run { Journal::default() } else { journal(resolved, from, to, plan) };
    let into = saved.use_subdirectory(to.path.is_empty() || there.is_ok_and(|attrs| attrs.is_dir()));
    let root = match (into, contents) {
        (true, false) => remote_join(&to.path, &leaf),
        (true, true) => to.path.clone(),
        (false, _) => to.path.trim_end_matches('/').to_string(),
    };
    if !root.is_empty() && dest.stat(&root).await.is_ok_and(|attrs| !attrs.is_dir()) {
        let why = format!("{root}: not a directory, so {} cannot be copied into it", from.path);
        return outcome.fail(log, root, Failed::new(Fault::CantCreate, why));
    }
    if tree.delete {
        let real = dest.realpath(if root.is_empty() { "." } else { &root }).await.unwrap_or_else(|_| root.clone());
        let home = dest.realpath(".").await.ok();
        if let Some(why) = refused_root(&real, home.as_deref()).or_else(|| refused_root(&root, None)) {
            return outcome.fail(log, root, Failed::new(Fault::Usage, why));
        }
    }
    let (items, left) = tree_walk::walk_far(source, &from.path, tree, false).await;
    left_out(outcome, log, tree, &left, |rel| remote_join(&from.path, rel));
    if tree.dry_run {
        say(now, &items, from, &root, plan, outcome).await;
    } else {
        let clean = copy(both, &items, from, to, &root, plan, resolved, log, outcome, saved).await;
        if let (true, After::Remove, Some(now)) = (clean, after, both.as_ref()) {
            let gone = remove_far(now.sftp().0, &from.path, &items, &outcome.left(), log).await;
            outcome.removed_in_tree(gone);
        }
    }
    if let (true, Some(now)) = (tree.delete, both.as_ref()) {
        let (mut target, _) =
            tree_walk::walk_far(now.sftp().1, &root, &Tree { follow: false, ..tree.clone() }, false).await;
        note_unnamed(&target, |rel| remote_join(&root, rel), log);
        clobber::protect(&mut target, plan.shape.clobber);
        for item in tree::to_delete(&items, &target) {
            let path = remote_join(&root, tree::rel_of(&item));
            match tree.dry_run {
                true => outcome.planned.push(Planned::delete(path)),
                false => {
                    outcome.pending.push(Pending { far: true, dir: matches!(item, Item::Dir { .. }), path });
                }
            }
        }
        // The deletes are of the second server.
        if let Some(Both { from, to }) = both.take() {
            let to = Some(to);
            finish_deletes(&to, outcome, log).await;
            *both = to.map(|to| Both { from, to });
        }
    }
}

/// What a dry run says: only what would change (T-934).
async fn say(now: &Both, items: &[Item], from: &Remote, root: &str, plan: &Plan, outcome: &mut Outcome) {
    let (source, dest) = now.sftp();
    for item in items {
        let rel = tree::rel_of(item);
        let (path, target) = (remote_join(&from.path, rel), remote_join(root, rel));
        match item {
            Item::Dir { .. } if far_dir(Some(dest), &target).await => {}
            Item::Dir { .. } => outcome.planned.push(Planned::step("mkdir", path, target)),
            Item::File { .. } => {
                let seen = source.stat(&path).await.ok().map(|attrs| clobber::Seen::of_far(&attrs));
                let there = dest.lstat(&target).await.ok().map(|attrs| clobber::Seen::of_far(&attrs));
                outcome.planned.extend(clobber::planned(path, target, seen, there, plan.shape.clobber));
            }
            Item::Link { target: names, .. } => {
                let there = dry::far_there(Some(dest), &target, names).await;
                outcome.planned.extend(dry::link_plan(path, target, names.clone(), there, plan.shape.clobber));
            }
            Item::Special { kind, .. } => outcome.planned.push(Planned::skip(path, kind.noun())),
            Item::Skip { why, .. } => outcome.planned.push(Planned::skip(path, why.clone())),
        }
    }
}

/// The folders, the files, the links, then the stamps. Whether all went well.
#[allow(clippy::too_many_arguments)]
async fn copy(
    both: &mut Option<Both>,
    items: &[Item],
    from: &Remote,
    to: &Remote,
    root: &str,
    plan: &Plan,
    resolved: &[Resolved],
    log: &Arc<Log>,
    outcome: &mut Outcome,
    journal: Journal,
) -> bool {
    let Some(now) = both.as_ref() else { return false };
    let (_, dest) = now.sftp();
    let shape = plan.shape;
    let mut made = tree_dirs::make(dest, root, items).await;
    let (mut dirs, mut links, mut files, mut lost) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut clean = true;
    for item in items {
        let rel = tree::rel_of(item);
        if under(&lost, rel) {
            continue;
        }
        let (path, target) = (remote_join(&from.path, rel), remote_join(root, rel));
        match item {
            Item::Dir { stamp, .. } => match made.remove(rel) {
                Some(Ok(there)) => dirs.push((target, if there { stamp.for_present(shape.keep) } else { *stamp })),
                Some(Err(e)) => {
                    clean = false;
                    let failed = far_dir_failed(dest, &target, e).await;
                    outcome.fail(log, target, failed);
                    lost.push(rel.to_string());
                }
                None => {}
            },
            Item::File { .. } => files.push((
                Operand::Remote(Remote { path, ..from.clone() }),
                Operand::Remote(Remote { path: target, ..to.clone() }),
            )),
            Item::Link { target: names, .. } => links.push((path, target, names.clone())),
            Item::Special { kind, .. } => skipped(outcome, log, path, *kind, false),
            Item::Skip { why, .. } => {
                clean = false;
                let fault = if why.starts_with("refused") { Fault::SessionFault } else { Fault::NoInput };
                let why = format!("{path}: not copied: {why}");
                outcome.fail(log, path, Failed::new(fault, why));
            }
        }
    }
    for (path, target, made) in tree_dirs::links(dest, links, shape.clobber).await {
        match made {
            Ok(None) => {}
            Ok(Some(skip)) => kept(outcome, log, path, &target, skip),
            Err(e) => {
                clean = false;
                outcome.fail(log, target, transfer::from_sftp(e, Side::Destination));
            }
        }
    }
    count(files.len());
    let job = Job { resolved, log, shape, journal: &journal };
    for ((source, _), answer) in files.iter().zip(job.files(both, &files).await) {
        match answer {
            Some(Ok((done, _))) => outcome.add(done),
            Some(Err(failed)) => {
                clean = false;
                outcome.fail(log, shown(source), failed);
            }
            None => clean = false,
        }
    }
    if clean {
        journal.finish();
    }
    if let Some(now) = both.as_ref() {
        tree_dirs::stamp(now.sftp().1, &dirs, shape.keep, log).await;
    }
    clean
}
