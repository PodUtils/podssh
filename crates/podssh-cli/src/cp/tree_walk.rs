//! The walk of a far tree (T-143), many directories at once (T-1309): a
//! directory waits for its place, its listing and the look at its links, and
//! those of other directories go meanwhile. An entry's listing tells what it
//! is, as each server's `readdir` carries an `lstat` of it; only one that came
//! with none, or whose name is not text, is asked for.

use futures_util::future::join_all;
use futures_util::stream::{FuturesUnordered, StreamExt};
use podssh_ssh::sftp::{Entry, FileAttributes, Sftp, SftpError};

use super::meta::Stamp;
use super::tree::{check_name, join, Item, Special, Tree, LOOP, MOST_DEPTH, NOT_UTF8};

/// The directories listed at once: each holds one open directory there.
const DIRS: usize = 32;

/// The looks of one directory's entries at once.
const LOOKS: usize = 64;

/// One directory of the tree, once it is listed.
#[derive(Default)]
struct Seen {
    items: Vec<Item>,
    left: Vec<String>,
    /// The directories in it, by their place in the list of all.
    below: Vec<usize>,
}

/// A directory to list: its far path, its path in the tree, and the real paths
/// of the directories above it, where one of them again is a loop (T-926).
struct Ask {
    at: usize,
    dir: String,
    rel: String,
    depth: usize,
    above: Vec<String>,
}

/// What a listing gives: the directory itself, and those to list next, each
/// with its far path and its path in the tree.
struct Listed {
    seen: Seen,
    below: Vec<(String, String)>,
    above: Vec<String>,
    depth: usize,
    at: usize,
}

/// The items of the far directory `root`, in the order of a walk depth first
/// by name, and the paths that the excludes left out. `windows` checks each
/// name as Windows needs it. A far name is never trusted: one that would leave
/// the directory is refused.
pub async fn walk_far(sftp: &Sftp, root: &str, tree: &Tree, windows: bool) -> (Vec<Item>, Vec<String>) {
    let mut all: Vec<Seen> = vec![Seen::default()];
    let first = Ask { at: 0, dir: root.to_string(), rel: String::new(), depth: 0, above: Vec::new() };
    let mut waiting = vec![first];
    let mut flying = FuturesUnordered::new();
    loop {
        while flying.len() < DIRS {
            let Some(ask) = waiting.pop() else { break };
            flying.push(list(sftp, ask, tree, windows));
        }
        let Some(listed) = flying.next().await else { break };
        let Listed { mut seen, below, above, depth, at } = listed;
        for (dir, rel) in below {
            seen.below.push(all.len());
            waiting.push(Ask { at: all.len(), dir, rel, depth: depth + 1, above: above.clone() });
            all.push(Seen::default());
        }
        all[at] = seen;
    }
    let (mut items, mut left, mut stack) = (Vec::new(), Vec::new(), vec![0]);
    while let Some(at) = stack.pop() {
        let seen = std::mem::take(&mut all[at]);
        items.extend(seen.items);
        left.extend(seen.left);
        // The first name first: the stack takes them in reverse.
        stack.extend(seen.below.into_iter().rev());
    }
    (items, left)
}

/// What one entry is, as far as the copy asks.
enum Kind {
    File,
    Dir,
    Link(String),
    Special(Special),
    Not(String),
}

async fn list(sftp: &Sftp, ask: Ask, tree: &Tree, windows: bool) -> Listed {
    let Ask { at, dir, rel, depth, mut above } = ask;
    let mut out = Listed { seen: Seen::default(), below: Vec::new(), above: Vec::new(), depth, at };
    let skip = |rel: String, why: String| Item::Skip { rel, why };
    if depth > MOST_DEPTH {
        out.seen.items.push(skip(rel, format!("deeper than {MOST_DEPTH} levels")));
        return out;
    }
    let (real, stat, entries) = tokio::join!(sftp.realpath(&dir), sftp.stat(&dir), sftp.read_dir(&dir));
    if let Ok(real) = real {
        if above.contains(&real) {
            out.seen.items.push(skip(rel, LOOP.into()));
            return out;
        }
        above.push(real);
    }
    out.above = above;
    let stamp = stat.map(|a| Stamp::of_far(&a, 0o7777)).unwrap_or_default();
    out.seen.items.push(Item::Dir { rel: rel.clone(), stamp });
    let mut entries = match entries {
        Ok(entries) => entries,
        Err(e) => {
            out.seen.items.push(skip(rel, format!("not listed: {}", podssh_ws::text::said(&e))));
            return out;
        }
    };
    // OpenSSH's sftp-server leaves out each name that it cannot look at, so a
    // directory that it may read and not enter looks empty (T-1373).
    if entries.is_empty() {
        if let Err(e) = sftp.lstat(&format!("{}/.", dir.trim_end_matches('/'))).await {
            out.seen.items.push(skip(rel, format!("not entered: {}", podssh_ws::text::said(&e))));
            return out;
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries.retain(|entry| entry.name != "." && entry.name != "..");
    for part in entries.chunks(LOOKS) {
        let looks = part.iter().map(|entry| async {
            let child = join(&rel, &entry.name);
            if let Err(why) = check_name(&entry.name, windows) {
                return (child, Some(Kind::Not(format!("refused: {why}"))));
            }
            if tree.excluded(&child) {
                return (child, None);
            }
            let path = format!("{}/{}", dir.trim_end_matches('/'), entry.name);
            (child, Some(kind(sftp, &path, entry, tree.follow).await))
        });
        for (entry, (child, kind)) in part.iter().zip(join_all(looks).await) {
            out.seen.items.push(match kind {
                None => {
                    out.seen.left.push(child);
                    continue;
                }
                Some(Kind::Dir) => {
                    out.below.push((format!("{}/{}", dir.trim_end_matches('/'), entry.name), child));
                    continue;
                }
                Some(Kind::File) => Item::File { rel: child },
                Some(Kind::Link(target)) => Item::Link { rel: child, target },
                Some(Kind::Special(kind)) => Item::Special { rel: child, kind },
                Some(Kind::Not(why)) => skip(child, why),
            });
        }
    }
    out
}

/// What `entry` at `path` is; with `follow`, what its link names.
async fn kind(sftp: &Sftp, path: &str, entry: &Entry, follow: bool) -> Kind {
    let not_text = entry.name.contains('\u{FFFD}');
    let told = entry.attrs.permissions.is_some_and(|bits| bits & 0o170_000 != 0) && !not_text;
    let attrs = if told { Ok(entry.attrs.clone()) } else { sftp.lstat(path).await };
    let attrs = match attrs {
        Ok(attrs) => attrs,
        // The SFTP library gives a name that is not UTF-8 with U+FFFD in place
        // of its bytes, so no request finds it (T-1129).
        Err(_) if not_text => return Kind::Not(NOT_UTF8.into()),
        Err(e) => return Kind::Not(format!("not read: {}", podssh_ws::text::said(&e))),
    };
    if !attrs.is_symlink() {
        return of(Ok(attrs));
    }
    if follow {
        return of(sftp.stat(path).await);
    }
    match sftp.readlink(path).await {
        Ok(target) => Kind::Link(target),
        Err(e) => Kind::Not(format!("the link is not read: {}", podssh_ws::text::said(&e))),
    }
}

fn of(attrs: Result<FileAttributes, SftpError>) -> Kind {
    match attrs {
        Ok(a) if a.is_dir() => Kind::Dir,
        Ok(a) if a.is_regular() => Kind::File,
        Ok(a) => Kind::Special(Special::of_mode(a.permissions.unwrap_or(0))),
        Err(e) => Kind::Not(format!("the link names nothing there: {}", podssh_ws::text::said(&e))),
    }
}
