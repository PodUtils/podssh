//! The far directories and links of a tree up, many at once (T-1309): one
//! after the other each costs its own round trips, 40 directories 23 s at
//! 285 ms. A directory goes after the one above it, as a server may take the
//! requests on two paths side by side.

use std::collections::HashMap;

use futures_util::future::join_all;
use futures_util::stream::{self, StreamExt};
use podssh_ssh::sftp::{FileAttributes, Sftp, SftpError};
use podssh_ssh::Log;

use super::clobber::{Clobber, Skip};
use super::meta::{self, Keep, Stamp};
use super::tree::{rel_of, Item};
use super::tree_copy::{local_join, remote_join};
use super::tree_items::{far_link, same_far};

/// The requests of one kind in flight.
const AT_ONCE: usize = 64;

fn depth(rel: &str) -> usize {
    if rel.is_empty() {
        0
    } else {
        1 + rel.matches('/').count()
    }
}

/// Each directory of `items` at `root`, made where it was not there: whether
/// it was, or why it cannot be made. What lies under a directory that failed
/// is not tried (T-1129).
pub(super) async fn make(sftp: &Sftp, root: &str, items: &[Item]) -> HashMap<String, Result<bool, SftpError>> {
    let mut levels: Vec<Vec<(&str, &Stamp)>> = Vec::new();
    for item in items {
        if let Item::Dir { rel, stamp } = item {
            let depth = depth(rel);
            if levels.len() <= depth {
                levels.resize(depth + 1, Vec::new());
            }
            levels[depth].push((rel, stamp));
        }
    }
    let mut made: HashMap<String, Result<bool, SftpError>> = HashMap::new();
    for level in levels {
        // A directory whose parent failed, or was not tried, is not tried.
        let fits = |rel: &str| {
            let above = if rel.contains('/') { rel.rsplit_once('/').map_or("", |(dir, _)| dir) } else { "" };
            rel.is_empty() || !matches!(made.get(above), Some(Err(_))) && (above.is_empty() || made.contains_key(above))
        };
        let tried: Vec<(&str, &Stamp)> = level.into_iter().filter(|(rel, _)| fits(rel)).collect();
        for part in tried.chunks(AT_ONCE) {
            let all = part.iter().map(|(rel, stamp)| one(sftp, remote_join(root, rel), stamp));
            let done = join_all(all).await;
            made.extend(part.iter().zip(done).map(|((rel, _), done)| (rel.to_string(), done)));
        }
    }
    made
}

/// Whether `target` was a directory already; else it is made.
async fn one(sftp: &Sftp, target: String, stamp: &Stamp) -> Result<bool, SftpError> {
    if matches!(sftp.lstat(&target).await, Ok(attrs) if attrs.is_dir()) {
        return Ok(true);
    }
    // One that is private is so from its first moment.
    let attrs = FileAttributes { permissions: stamp.while_filled(), ..FileAttributes::default() };
    sftp.mkdir(&target, attrs).await.map(|()| false)
}

/// What each directory keeps, after its files, the deepest first: one that
/// shuts its directory to the writer hides what is below it.
pub(super) async fn stamp(sftp: &Sftp, dirs: &[(String, Stamp)], keep: Keep, log: &Log) {
    let slashes = |dir: &str| dir.matches('/').count();
    let mut order: Vec<&(String, Stamp)> = dirs.iter().rev().collect();
    order.sort_by_key(|(dir, _)| std::cmp::Reverse(slashes(dir)));
    for level in order.chunk_by(|a, b| slashes(&a.0) == slashes(&b.0)) {
        for part in level.chunks(AT_ONCE) {
            let all = part.iter().map(|(dir, stamp)| meta::set_far(sftp, dir, stamp, keep, log));
            for failed in join_all(all).await.into_iter().filter_map(Result::err) {
                log.info(&failed.message);
            }
        }
    }
}

/// How the link of a tree, by its far path, ended.
pub(super) type Linked = (String, String, Result<Option<Skip>, SftpError>);

/// Each link of `links` (its path here, its far path, what it names), in order.
pub(super) async fn links(sftp: &Sftp, links: Vec<(String, String, String)>, clobber: Clobber) -> Vec<Linked> {
    let all = links.into_iter().map(|(from, target, names)| async move {
        let made = far_link(sftp, &target, &names, clobber).await;
        (from, target, made)
    });
    stream::iter(all).buffered(AT_ONCE).collect().await
}

/// The files of `items` that the far side has as they are here, for a run that
/// sends only what changed (T-192).
pub(super) async fn unchanged(sftp: &Sftp, src: &str, root: &str, items: &[Item]) -> Vec<String> {
    let files = items.iter().filter(|item| matches!(item, Item::File { .. })).map(rel_of);
    let all = files.map(|rel| async move {
        let from = local_join(std::path::Path::new(src), rel).display().to_string();
        same_far(Some(sftp), &from, &remote_join(root, rel)).await.then(|| rel.to_string())
    });
    stream::iter(all).buffer_unordered(4 * AT_ONCE).filter_map(std::future::ready).collect().await
}

