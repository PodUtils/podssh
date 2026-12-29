//! `podssh mv` (T-138): a copy, then the source removed, each step checked.
//!
//! **Within one server the server renames**, and no byte moves:
//! `posix-rename@openssh.com` (else T-134's rule), or `mv -f` by exec. A
//! rename that the server fails for a reason of its own (two file systems)
//! becomes a copy and a delete, said first.
//!
//! **Between hosts a move is not atomic**, and podssh says so before any byte
//! moves. **The source goes last**: after the digests matched and the rename
//! onto the destination succeeded, and only while it is still the file that
//! was copied: the same size and time of change, the same file where its
//! side can tell, and the same bytes where a digest command runs there. A
//! delete that fails leaves the data in two places, never in none.

use podssh_ssh::sftp::SftpError;
use podssh_ssh::Log;

use super::byexec::{Kind, Named};
use super::clobber::{self, Clobber};
use super::digest;
use super::link::{Link, Road};
use super::meta::{Keep, Stamp};
use super::operand::Operand;
use super::plan::Plan;
use super::resume::{far, local, Before};
use super::special;
use super::transfer::{self, Done, Failed, Side};
use crate::exitmap::Fault;

/// What a session does with each source once its copy is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    /// `cp`: nothing.
    Keep,
    /// `mv` up or down, or within one server: remove it.
    Remove,
    /// The first leg of a move between servers: keep what the source was, for
    /// the session that removes it after the second leg.
    Record,
}

/// The line that says, before any byte moves, that a move between hosts is
/// not atomic; `None` within one server, where the server renames.
pub fn notice(paths: &[String], plan: &Plan) -> Option<String> {
    if let (Operand::Remote(a), Operand::Remote(b)) = (&plan.sources[0], &plan.destination) {
        if a.same_server(b) {
            return None;
        }
    }
    // No source here is there: nothing will move, and the copy says why
    // with no notice before it (T-1224).
    let gone = |s: &Operand| matches!(s, Operand::Local(p) if std::fs::symlink_metadata(p).is_err());
    if plan.sources.iter().all(gone) {
        return None;
    }
    let (dest, sources) = paths.split_last()?;
    let (what, each) = match sources {
        [one] => (one.clone(), "the source"),
        many => (format!("the {} sources", many.len()), "each source"),
    };
    Some(format!(
        "{what} and {dest} are on different hosts: this is a copy, a digest check, then a delete of {each}; \
         it is not atomic"
    ))
}

/// One file named twice on one server, as typed: a usage error before
/// anything connects. A spelling that differs more is the server's to tell.
pub fn same_text(plan: &Plan) -> Option<String> {
    let (Operand::Remote(a), Operand::Remote(b)) = (&plan.sources[0], &plan.destination) else {
        return None;
    };
    (a.same_server(b) && plain(&a.path) == plain(&b.path))
        .then(|| format!("{} and {} name one file on {}", a.path, b.path, a.destination()))
}

/// Each refusal of a move before anything connects: one file named twice,
/// or the login directory.
pub fn refusal(plan: &Plan) -> Option<String> {
    same_text(plan).or_else(|| named_twice(plan)).or_else(|| login_dir(plan))
}

/// Two sources that are one file: a usage error before any copy (T-1221),
/// as the first move would remove what the second then reads. Here by the
/// device and inode, so a hard link and each spelling count; on the server
/// as typed. A source that is not there is its copy's to say.
pub fn named_twice(plan: &Plan) -> Option<String> {
    let mut seen: Vec<(Key, &str)> = Vec::new();
    for source in &plan.sources {
        let (key, path) = match source {
            Operand::Local(path) => match local_key(path) {
                Some(key) => (Key::Here(key), path.as_str()),
                None => continue,
            },
            Operand::Remote(r) => (Key::There(plain(&r.path)), r.path.as_str()),
        };
        if let Some((_, first)) = seen.iter().find(|(k, _)| *k == key) {
            return Some(format!("{first} and {path} name one file"));
        }
        seen.push((key, path));
    }
    None
}

/// Which file a source names, for [`named_twice`].
#[derive(PartialEq, Eq)]
enum Key {
    Here(LocalKey),
    There(String),
}

/// A path as typed, without `./` before it and `/` after it.
fn plain(path: &str) -> String {
    path.trim_start_matches("./").trim_end_matches('/').to_string()
}

#[cfg(unix)]
type LocalKey = (u64, u64);

/// The device and inode of the name itself: a link is a file of its own,
/// which its move removes, not the file it names.
#[cfg(unix)]
fn local_key(path: &str) -> Option<LocalKey> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).ok().map(|meta| (meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
type LocalKey = std::path::PathBuf;

/// The canonical path where no inode is read portably.
#[cfg(not(unix))]
fn local_key(path: &str) -> Option<LocalKey> {
    std::fs::canonicalize(path).ok()
}

/// A move of the login directory, `host:` or `host:.`: a usage error before
/// anything connects (T-1128). Its move would rename the home, or empty it
/// file by file; `podssh cp -r` copies it.
pub fn login_dir(plan: &Plan) -> Option<String> {
    plan.sources.iter().find_map(|source| match source {
        Operand::Remote(r) if matches!(r.path.as_str(), "" | "." | "./") => {
            Some(format!("{}: the login directory does not move; podssh cp -r copies it", r.destination()))
        }
        _ => None,
    })
}

/// Remove the source of a copy that is done, when it is still what was
/// copied: 66 when it changed (it stays, and the copy holds it as it was
/// read), 70 when the delete fails (the data is then in both places).
pub async fn finish(link: &Link, source: &Operand, before: &Before, done: &Done) -> Result<(), Failed> {
    match source {
        Operand::Local(path) => remove_local(path, before),
        Operand::Remote(r) => remove_far(link, &r.path, before, done).await,
    }
}

/// [`finish`] for a local source.
pub fn remove_local(path: &str, before: &Before) -> Result<(), Failed> {
    let now = local(path).map_err(|f| unchecked(path, &f.message))?;
    if &now != before {
        return Err(changed(path, "its size, time of change or file is not the one copied"));
    }
    std::fs::remove_file(path).map_err(|e| not_removed(path, &podssh_ws::text::said(&e)))
}

/// [`finish`] for a far source.
pub async fn remove_far(link: &Link, path: &str, before: &Before, done: &Done) -> Result<(), Failed> {
    let now = far(link, path).await.map_err(|f| unchecked(path, &f.message))?;
    if &now != before {
        return Err(changed(path, "its size or time of change is not the one copied"));
    }
    // The bytes too, where podssh's own request (T-150) or a digest command
    // runs: a write in the same second keeps the size and the time.
    if let Some(sum) = &done.sum {
        let asked = match &link.road {
            Road::Sftp(sftp) => digest::by_request(sftp, path, done.bytes).await,
            Road::Exec(_) => None,
        };
        let now = match asked {
            Some(now) => Some(now),
            None => {
                let named = if path.starts_with('/') { path.to_string() } else { format!("./{path}") };
                digest::by_command(link.handle(), &named, done.bytes).await.map(|(now, _)| now)
            }
        };
        if now.is_some_and(|now| &now != sum) {
            return Err(changed(path, "its bytes are not the ones copied"));
        }
    }
    let gone = match &link.road {
        Road::Sftp(sftp) => sftp.remove(path).await.map_err(|e| podssh_ws::text::said(&e)),
        Road::Exec(far) => far.delete(link.handle(), path).await,
    };
    gone.map_err(|why| not_removed(path, &why))
}

/// Move `source` onto `dest` within one server: the server renames, and no
/// byte moves. `None` when the server fails the rename for a reason of its
/// own (two file systems), for a copy and a delete instead. `clobber` looks
/// first and places as a copy does (T-473); a source that does not move
/// stays. With `dirs` (`mv -r`) a directory is renamed too (T-933).
pub async fn rename(
    link: &Link,
    source: &str,
    dest: &str,
    clobber: Clobber,
    dirs: bool,
    log: &Log,
) -> Result<Option<Done>, Failed> {
    let (_, name) = transfer::split_remote(source.trim_end_matches('/'));
    match &link.road {
        Road::Sftp(sftp) => {
            let attrs = sftp.stat(source).await.map_err(|e| transfer::from_sftp(e, Side::Source))?;
            if attrs.is_dir() && dirs {
                return super::moving_dir::rename(link, source, dest, clobber, log).await.map(Some);
            }
            if !attrs.is_regular() {
                return Err(not_a_file(source, attrs.is_dir()));
            }
            let target = transfer::remote_target(sftp, dest, name, false).await?;
            // A rename never replaces a device or a FIFO (T-1038).
            if let Some(kind) = sftp.stat(&target).await.ok().as_ref().and_then(special::far) {
                return Err(special::no_rename(&target, kind.what()));
            }
            if let (Ok(a), Ok(b)) = (sftp.realpath(source).await, sftp.realpath(&target).await) {
                if a == b {
                    return Err(one_file(source, &target));
                }
            }
            let seen = clobber::Seen::of_far(&attrs);
            if let Some(kept) = clobber::before_far(sftp, source, &target, seen, clobber, false, log).await? {
                return Ok(Some(stays(kept)));
            }
            let mut backup = None;
            if let Some(suffix) = clobber.backup {
                backup = clobber::backup_far(sftp, &target, suffix, log).await?;
            }
            log.verbose(&format!("{source}: a rename to {target} on the server"));
            let size = attrs.size.unwrap_or(0);
            // --no-clobber: a hard link, which refuses a name that came since
            // the look, then the source's name goes.
            if clobber.mode == clobber::Mode::Keep {
                match clobber::link_far(sftp, source, &target, log).await {
                    Some(placed) if placed.skipped.is_some() => {
                        return Ok(Some(stays(clobber::skipped(source, &target, clobber::Skip::Exists))))
                    }
                    Some(_) => return Ok(Some(renamed(source, &target, size, false))),
                    None => {}
                }
            }
            match transfer::rename_raw(sftp, source, &target, log).await {
                Ok(not_atomic) => Ok(Some(Done { backup, ..renamed(source, &target, size, not_atomic) })),
                // SSH_FX_FAILURE: a reason of the server's own, such as two
                // file systems; a copy and a delete can still move the file.
                Err(SftpError::Status { code: 4, .. }) => Ok(None),
                Err(e) => Err(transfer::from_sftp(e, Side::Destination)),
            }
        }
        Road::Exec(far) => {
            let handle = link.handle();
            let size = match far.kind(handle, source).await? {
                Kind::File(n) => n,
                // A rename reads nothing.
                Kind::Unreadable => 0,
                Kind::Missing => {
                    return Err(Failed::new(Fault::NoInput, format!("{source}: no such file or directory")))
                }
                Kind::Dir if dirs => {
                    return super::moving_dir::rename(link, source, dest, clobber, log).await.map(Some)
                }
                Kind::Dir => return Err(not_a_file(source, true)),
                Kind::Other => return Err(not_a_file(source, false)),
            };
            let target = far.target(handle, dest, name, false).await?;
            if far.kind(handle, &target).await? == Kind::Other {
                return Err(special::no_rename(&target, special::DEVICE_OR_FIFO));
            }
            if far.same_file(handle, source, &target).await? {
                return Err(one_file(source, &target));
            }
            if clobber.mode != clobber::Mode::Replace {
                let times = clobber.mode == clobber::Mode::Update;
                let seen = far.seen(handle, source, times).await?.unwrap_or(clobber::Seen { mtime: None, size });
                let there = far.seen(handle, &target, times).await?;
                if let Some(skip) = clobber::judged(clobber, &target, seen, there, log) {
                    return Ok(Some(stays(clobber::skipped(source, &target, skip))));
                }
            }
            log.verbose(&format!("{source}: a rename to {target} on the server, by mv"));
            // Across two file systems, `mv` copies and removes by itself.
            let placed = far
                .rename(handle, source, &target, &Stamp::default(), Keep::default(), clobber, Named::Source, log)
                .await?;
            if let Some(skip) = placed.skipped {
                return Ok(Some(stays(clobber::skipped(source, &target, skip))));
            }
            Ok(Some(Done { backup: placed.backup, ..renamed(source, &target, size, false) }))
        }
    }
}

/// A move that the server made by a rename.
pub(super) fn renamed(source: &str, target: &str, bytes: u64, not_atomic: bool) -> Done {
    Done {
        source: source.into(),
        destination: target.into(),
        bytes,
        verified_by: "rename".into(),
        not_atomic,
        removed: Some(true),
        ..Done::default()
    }
}

/// A source that did not move, as `--no-clobber` or `--update` asks: it
/// stays where it is.
pub(super) fn stays(kept: Done) -> Done {
    Done { removed: Some(false), ..kept }
}

fn not_a_file(source: &str, dir: bool) -> Failed {
    match dir {
        true => Failed::new(Fault::NoInput, format!("{source}: a directory; mv -r moves it")),
        false => Failed::new(Fault::NoInput, format!("{source}: not a regular file; podssh mv moves files")),
    }
}

pub(super) fn one_file(source: &str, target: &str) -> Failed {
    Failed::new(Fault::Usage, format!("{source} and {target} name one file; nothing was done"))
}

/// The source could not be looked at again: podssh leaves it as it is.
fn unchecked(path: &str, why: &str) -> Failed {
    Failed::new(
        Fault::NoInput,
        format!(
            "{path} could not be checked after the copy ({why}), so podssh did not remove it; the copy holds it \
             as it was read"
        ),
    )
}

fn changed(path: &str, why: &str) -> Failed {
    Failed::new(
        Fault::NoInput,
        format!("{path} changed during the move ({why}), so it was kept; the copy holds it as it was read"),
    )
}

/// The copy is there and verified; the source stays too.
pub fn not_removed(path: &str, why: &str) -> Failed {
    Failed::new(Fault::SessionFault, format!("the copy is complete and verified; {path} was not removed: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cp::plan::plan;

    fn paths(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_notice_names_both_hosts_and_says_it_is_not_atomic() {
        // A source here that is there; one that is not gets no notice.
        let file = std::env::temp_dir().join(format!("podssh-mv-notice-{:016x}", rand::random::<u64>()));
        std::fs::write(&file, b"a").expect("written");
        let up = vec![file.display().to_string(), "host:dir/".to_string()];
        let text = notice(&up, &plan(&up, cfg!(windows)).expect("a plan")).expect("between hosts");
        assert!(text.starts_with(&format!("{} and host:dir/ are on different hosts", up[0])), "{text}");
        assert!(text.contains("then a delete of the source; it is not atomic"), "{text}");
        let _ = std::fs::remove_file(&file);
        assert_eq!(notice(&up, &plan(&up, cfg!(windows)).expect("a plan")), None, "no source here");
        let many = paths(&["h:a", "h:b", "."]);
        let text = notice(&many, &plan(&many, false).expect("a plan")).expect("between hosts");
        assert!(text.starts_with("the 2 sources and . are"), "{text}");
        let two = paths(&["h:a", "g:b"]);
        assert!(notice(&two, &plan(&two, false).expect("a plan")).is_some());
        // Within one server the server renames: no notice.
        let one = paths(&["u@h:a", "u@H:b"]);
        assert_eq!(notice(&one, &plan(&one, false).expect("a plan")), None);
    }

    #[test]
    fn one_file_named_twice_is_found_as_typed() {
        for words in [&["h:a", "h:a"][..], &["h:a", "h:./a"][..], &["h:dir/a", "h:./dir/a/"][..]] {
            let p = plan(&paths(words), false).expect("a plan");
            assert!(same_text(&p).is_some_and(|why| why.contains("name one file")), "{words:?}");
        }
        for words in [&["h:a", "g:a"][..], &["h:a", "h:b"][..], &["u@h:a", "h:a"][..], &["a", "h:a"][..]] {
            let p = plan(&paths(words), false).expect("a plan");
            assert_eq!(same_text(&p), None, "{words:?}");
        }
    }

    /// One table (T-1221): two sources that are one file here, in any
    /// spelling or by a hard link, are refused; two files, a missing one
    /// named twice, and a source with no twin are not. On the server, as typed.
    #[test]
    fn one_file_named_twice_among_the_sources_is_refused() {
        let dir = std::env::temp_dir().join(format!("podssh-mv-twice-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(dir.join("sub")).expect("a directory");
        std::fs::write(dir.join("m2"), b"m2").expect("written");
        std::fs::write(dir.join("other"), b"o").expect("written");
        let linked = std::fs::hard_link(dir.join("m2"), dir.join("hl")).is_ok();
        let at = |name: &str| format!("{}/{name}", dir.display());
        let (m2, dot, up, hl, other, none) = (at("m2"), at("./m2"), at("sub/../m2"), at("hl"), at("other"), at("none"));
        for (sources, refused) in [
            (vec![m2.clone(), m2.clone()], true),
            (vec![m2.clone(), dot.clone()], true),
            (vec![other.clone(), m2.clone(), up.clone()], true),
            (vec![m2.clone(), hl.clone()], linked && cfg!(unix)),
            (vec![m2.clone(), other.clone()], false),
            (vec![none.clone(), none.clone()], false),
            (vec![m2.clone()], false),
            (vec!["host:a".to_string(), "host:./a".to_string()], true),
            (vec!["host:a".to_string(), "host:b".to_string()], false),
        ] {
            let mut words = sources.clone();
            words.push(if sources[0].starts_with("host:") { ".".into() } else { "host:dir/".into() });
            let p = plan(&words, cfg!(windows)).expect("a plan");
            let got = named_twice(&p);
            assert_eq!(got.is_some(), refused, "{sources:?}: {got:?}");
            if let Some(why) = got {
                assert!(why.ends_with("name one file"), "{why}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One table: the login directory never moves, in each spelling; a
    /// path under it, the root, and a local `.` are no refusal here.
    #[test]
    fn the_login_directory_never_moves() {
        for (words, refused) in [
            (&["h:", "dl"][..], true),
            (&["h:.", "dl"][..], true),
            (&["u@h:./", "g:x"][..], true),
            (&["h:", "h:x"][..], true),
            (&["h:a", "dl"][..], false),
            (&["h:/", "dl"][..], false),
            (&["h:./a", "dl"][..], false),
            (&[".", "h:x"][..], false),
        ] {
            let p = plan(&paths(words), false).expect("a plan");
            let got = login_dir(&p);
            assert_eq!(got.is_some(), refused, "{words:?}: {got:?}");
            if let Some(why) = got {
                assert!(why.contains("the login directory does not move; podssh cp -r copies it"), "{why}");
            }
        }
    }

    #[test]
    fn a_local_source_that_changes_is_kept() {
        let dir = std::env::temp_dir().join(format!("podssh-mv-{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&dir).expect("a directory");
        let path = dir.join("f");
        let shown = path.display().to_string();
        std::fs::write(&path, b"one").expect("written");
        let before = local(&shown).expect("a stat");
        assert_eq!(local(&shown).expect("a stat"), before, "nothing changed");
        std::fs::write(&path, b"one more").expect("written");
        let kept = remove_local(&shown, &before).expect_err("a source that grew");
        assert_eq!(kept.fault, Fault::NoInput);
        assert!(path.exists(), "a source that changed stays");
        let now = local(&shown).expect("a stat");
        remove_local(&shown, &now).expect("the same file goes");
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
