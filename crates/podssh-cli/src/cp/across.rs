//! A copy or a move from one server to another, or within one server: a
//! module of its own so that `cp/mod.rs` stays short. Within one server a
//! move is the server's rename, and a copy on a server with `copy-data`
//! stays there; else its bytes go through this process, over a connection to
//! each server at once ([`super::stream`], T-1425). Where a server has no SFTP,
//! or a flag asks it, they go down to a local temporary file, then up from it,
//! one connection at a time, each copy verified; a move then removes the source
//! in a third. `--no-clobber` and `--update` look
//! at the second server, before any byte goes there (T-473). A directory
//! needs SFTP on both servers: without it `-r` refuses one after a look
//! (T-1128).

use std::sync::Arc;

use podssh_ssh::Log;

use super::byexec::Kind;
use super::clobber::{Clobber, Mode};
use super::dry::Planned;
use super::link::{self, Road};
use super::meta::Keep;
use super::moving::{self, After};
use super::operand::{Operand, Remote};
use super::pipe::Shape;
use super::plan::{Direction, Plan};
use super::resume::Before;
use super::session::session;
use super::transfer::{Done, Failed};
use super::Outcome;
use crate::exitmap::Fault;
use crate::ssh::resolve::Resolved;

/// Server to server, or within one server.
pub(super) async fn across(plan: &Plan, resolved: &[Resolved], log: &Arc<Log>, after: After) -> Outcome {
    let (Operand::Remote(from), Operand::Remote(to)) = (&plan.sources[0], &plan.destination) else {
        unreachable!("a copy across has a remote source and a remote destination")
    };
    let moving = after == After::Remove;
    // --dry-run: the plan of the copy or the move, and nothing changed:
    // no rename, no copy and no delete (T-924, T-1128).
    // A folder's plan needs a look at both servers.
    if plan.dry_run && plan.tree.is_none() {
        let mut outcome = Outcome::default();
        let (a, b) = (from.path.clone(), to.path.clone());
        match (moving, from.same_server(to)) {
            (true, true) => outcome.planned.push(Planned::step("rename", a, b)),
            (true, false) => {
                outcome.planned.push(Planned::step("copy", a.clone(), b));
                outcome.planned.push(Planned::delete(a));
            }
            (false, _) => outcome.planned.push(Planned::step("copy", a, b)),
        }
        return outcome;
    }
    if from.same_server(to) {
        if moving && !plan.dry_run {
            // mv -r renames a directory too (T-933).
            let dirs = plan.tree.is_some();
            if let Some(outcome) = rename_session(from, to, &resolved[0], plan.shape.clobber, dirs, log).await {
                return outcome;
            }
            log.info(&format!(
                "{}: the server could not rename it, so this is a copy, a digest check, then a delete; \
                 it is not atomic",
                from.path
            ));
        }
        // A file with copy-data stays on the server; a folder goes by here.
        if plan.tree.is_none() {
            if let Some(outcome) = session(plan, &resolved[0], log, None, after).await {
                return outcome;
            }
            log.verbose("the server has no copy-data: the copy goes through this host");
        }
    }
    // The bytes of both servers pass this process, and no disk here (T-1425).
    if let Some(outcome) = super::stream_tree::through(plan, resolved, log, after).await {
        return outcome;
    }
    // -r: a directory goes up or down only, said before any byte goes, as
    // within one server (T-1128).
    if plan.tree.is_some() {
        if let Some(outcome) = no_tree_across(from, &resolved[0], log).await {
            return outcome;
        }
    }
    let name = from.path.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
    let dir = std::env::temp_dir().join(format!("podssh-cp-{:016x}", rand::random::<u64>()));
    if let Err(e) = std::fs::create_dir(&dir) {
        let failed = Failed::new(Fault::CantCreate, format!("{}: {e}", dir.display()));
        return Outcome { failed: Some((from.path.clone(), failed)), ..Outcome::default() };
    }
    let local = dir.join(if name.is_empty() { "file" } else { &name });
    // The local copy is new, so its leg replaces nothing; under --update it
    // keeps the source's time, which the second leg's look compares.
    let shape = plan.shape;
    let update = shape.clobber.mode == Mode::Update;
    let keep = Keep { times: shape.keep.times || update, ..shape.keep };
    let first_shape = Shape { clobber: Clobber::default(), keep, ..shape };
    let leg = |source: Operand, destination: Operand, direction, shape| Plan {
        direction,
        sources: vec![source],
        destination,
        shape,
        tree: None,
        dry_run: false,
    };
    let down =
        leg(Operand::Remote(from.clone()), Operand::Local(local.display().to_string()), Direction::Down, first_shape);
    let first = if moving { After::Record } else { After::Keep };
    let mut outcome = session(&down, &resolved[0], log, None, first).await.expect("a copy down needs no copy-data");
    let recorded = std::mem::take(&mut outcome.recorded);
    if outcome.failed.is_none() {
        // The local copy has the source's name, so a directory or an empty
        // path on the far side takes that name, as a copy up does. A host with
        // no modes hands on the source's: 0600 where none came, as elsewhere.
        let mode = outcome.done.last().map(|down| down.mode.unwrap_or(0o600));
        let shape = Shape { mode: mode.filter(|_| !super::bits::own_bits()), ..shape };
        let up = leg(Operand::Local(local.display().to_string()), Operand::Remote(to.clone()), Direction::Up, shape);
        outcome = session(&up, &resolved[1], log, Some(from.path.clone()), After::Keep)
            .await
            .expect("a copy up needs no copy-data");
    }
    let _ = std::fs::remove_dir_all(&dir);
    // Down to this host, then up: the record counts its bytes both ways.
    outcome.through = true;
    // A file that the look kept is no copy: its source stays.
    let copied = outcome.done.last().cloned();
    if let (true, true, Some(before), Some(copied)) = (moving, outcome.failed.is_none(), recorded.first(), copied) {
        let removed = remove_session(from, before, &copied, &resolved[0], log).await;
        if let Some(done) = outcome.done.last_mut() {
            done.removed = Some(removed.is_ok());
        }
        if let Err(failed) = removed {
            outcome.failed = Some((from.path.clone(), failed));
        }
    }
    outcome
}

/// `-r` with a source that is a directory, through this host: refused with
/// the line of a copy within one server (64), after one look at the source
/// in a connection of its own. `None` for a source that is no directory, or
/// a server with no road to look; the leg then says its own failure.
async fn no_tree_across(from: &Remote, resolved: &Resolved, log: &Arc<Log>) -> Option<Outcome> {
    let failed = |failed| Some(Outcome { failed: Some((from.path.clone(), failed)), ..Outcome::default() });
    let link = match link::open(resolved, log, true).await {
        Ok(Some(link)) => link,
        Ok(None) => return None,
        Err(e) => return failed(e),
    };
    let dir = match &link.road {
        Road::Sftp(sftp) => sftp.stat(&from.path).await.is_ok_and(|a| a.is_dir()),
        Road::Exec(far) => far.kind(link.handle(), &from.path).await.is_ok_and(|k| matches!(k, Kind::Dir)),
    };
    link.close().await;
    if !dir {
        return None;
    }
    let why = format!("{}: a directory goes up or down, not from one server to another", from.path);
    failed(Failed::new(Fault::Usage, why))
}

/// A move within one server: the server renames. `None` when it could not,
/// for a copy and a delete instead.
async fn rename_session(
    from: &Remote,
    to: &Remote,
    resolved: &Resolved,
    clobber: Clobber,
    dirs: bool,
    log: &Arc<Log>,
) -> Option<Outcome> {
    let mut outcome = Outcome::default();
    let link = match link::connect(resolved, log).await {
        Ok(link) => link,
        Err(failed) => {
            outcome.failed = Some((from.path.clone(), failed));
            return Some(outcome);
        }
    };
    let result = moving::rename(&link, &from.path, &to.path, clobber, dirs, log).await;
    link.close().await;
    match result {
        Ok(Some(done)) => outcome.add(done),
        Ok(None) => return None,
        Err(failed) => outcome.failed = Some((from.path.clone(), failed)),
    }
    Some(outcome)
}

/// The last step of a move between servers: remove the source on its
/// server, when it is still what was copied.
async fn remove_session(
    from: &Remote,
    before: &Before,
    done: &Done,
    resolved: &Resolved,
    log: &Arc<Log>,
) -> Result<(), Failed> {
    let link = link::connect(resolved, log).await.map_err(|f| moving::not_removed(&from.path, &f.message))?;
    let removed = moving::remove_far(&link, &from.path, before, done).await;
    link.close().await;
    removed
}
