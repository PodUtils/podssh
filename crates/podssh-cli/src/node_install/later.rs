//! The exit of a service whose disk is not there yet (T-1412). A service
//! manager starts a run again after each end but 64 and 78, which name a
//! command line or a setting that no start changes. A file that is not
//! mounted yet at boot looks like such a setting, and the machine would stay
//! out of reach. So a run of `--env-file` that ends with one of these codes
//! while a file that it names, or podssh's cache, cannot be found ends with
//! 69, and says the file; its next start looks again.

use std::ffi::OsString;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use super::{env, system_text::MADE, text};
use crate::exitmap::sysexits::{EX_CONFIG, EX_UNAVAILABLE, EX_USAGE};

/// The flags whose file a run makes or can do without: its directory counts.
const MAY_LACK: &[&str] = &["--shares", "--audit-log"];

/// The exit of a run of `verb` that ended with `code`.
pub(crate) fn code(verb: &str, code: i32, err: &mut dyn Write) -> i32 {
    if !env::service() || ![EX_USAGE, EX_CONFIG].contains(&code) {
        return code;
    }
    let words = crate::detach::run_words().map(Vec::as_slice).unwrap_or_default();
    let by_url = crate::settings::here().net_url.is_some() || words.iter().any(|word| word == "--net-url");
    let cache = podssh_relay::cache::candidate_dirs().into_iter().next();
    let Some(why) = absent(words, &env::files_here(), by_url, cache).or_else(crate::net::store::unread) else {
        return code;
    };
    let _ = writeln!(err, "podssh {verb}: {why}: this service ends with 69, not {code}, so that it is started again");
    EX_UNAVAILABLE
}

/// The first file that `words` or `named`, the variables, name and that
/// cannot be found now, or the `cache`: the path and why.
fn absent(words: &[OsString], named: &[(String, PathBuf)], by_url: bool, cache: Option<PathBuf>) -> Option<String> {
    let words: Vec<&str> = words.iter().map(|word| word.to_str().unwrap_or_default()).collect();
    let of_flags = words.windows(2).filter(|pair| pair[0].starts_with("--")).map(|pair| {
        let file = text::mint_file(pair[1]).filter(|_| pair[0] == "--mint").map_or(pair[1], |(_, file)| file);
        (Path::new(file), MADE.contains(&pair[0]) || MAY_LACK.contains(&pair[0]))
    });
    // The first fetch of a net's URL makes its file.
    let of_vars = named.iter().map(|(name, path)| (path.as_path(), by_url && name == crate::net::store::ENV));
    let cache = cache.iter().map(|dir| (dir.as_path(), false));
    of_flags.chain(of_vars).chain(cache).filter(|(path, _)| path.is_absolute()).find_map(|(path, may_lack)| {
        let e = match std::fs::metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound && may_lack => std::fs::metadata(path.parent()?).err()?,
            found => found.err()?,
        };
        Some(format!("{}: {}", path.display(), podssh_ws::text::said(&e)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule for each file that a service names: one that is not there is
    /// said, but for a file that the run makes, whose directory counts.
    #[test]
    fn a_file_that_is_not_there_is_found_and_one_that_the_run_makes_is_not() {
        let dir = std::env::temp_dir().join(format!("podssh-later-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let there = dir.join("there");
        std::fs::write(&there, "x").unwrap();
        let (gone, away) = (dir.join("gone"), dir.join("away").join("file"));
        let shown = |path: &Path| path.display().to_string();
        let say = |words: &[&str], vars: &[(&str, &Path)], by_url| {
            let words: Vec<OsString> = words.iter().map(OsString::from).collect();
            let vars: Vec<_> = vars.iter().map(|(name, path)| (name.to_string(), path.to_path_buf())).collect();
            absent(&words, &vars, by_url, Some(dir.clone()))
        };
        let (there_s, gone_s, away_s) = (shown(&there), shown(&gone), shown(&away));
        for (words, found) in [
            (vec!["node", "lab", "127.0.0.1:22", "--allow", &there_s], None),
            (vec!["node", "--allow", &gone_s], Some(&gone_s)),
            (vec!["node", "--mint", &format!("net,keys:{gone_s}")], Some(&gone_s)),
            (vec!["node", "--mint", "keys:https://a.example/l", "--net-url", "https://a.example"], None),
            (vec!["node", "--key", &gone_s, "--shares", &gone_s], None),
            (vec!["node", "--key", &away_s], Some(&away_s)),
        ] {
            let why = say(&words, &[], false);
            assert_eq!(why.is_some(), found.is_some(), "{words:?}: {why:?}");
            assert!(found.is_none_or(|path| why.unwrap().starts_with(path)), "{words:?}");
        }
        assert!(say(&[], &[("PODSSH_SETTINGS", &gone)], false).is_some());
        assert!(say(&[], &[("PODSSH_NET", &gone)], false).is_some());
        assert!(say(&[], &[("PODSSH_NET", &gone)], true).is_none(), "the first fetch makes it");
        assert!(absent(&[], &[], false, Some(gone)).is_some(), "the cache");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
