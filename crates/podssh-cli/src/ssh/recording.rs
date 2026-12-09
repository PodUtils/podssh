//! `--record FILE` (T-033): the output of a session, with its timing, in an
//! asciicast v2 file. The file is made as the run starts, never over one
//! that exists, and `-G` makes none. A session is needed, and `--persist`,
//! whose sessions follow one another, cannot go with it. Such a run makes a
//! connection of its own: a master's session would not be recorded.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use podssh_ssh::record::Target;
use podssh_ssh::Request;

use super::args::SshArgs;
use super::resolve::Resolved;
use crate::relay_settings::Refusal;

/// Check `--record`, and keep its file in `resolved`.
pub fn check(args: &SshArgs, resolved: &mut Resolved) -> Result<(), Refusal> {
    let Some(file) = args.record.as_deref() else { return Ok(()) };
    if matches!(resolved.options.request, Request::StdioForward(_) | Request::Nothing) {
        return Err("--record keeps the output of a session, and -W and -N open none".into());
    }
    if resolved.persist.is_some() {
        return Err("--record cannot go with --persist, whose sessions follow one another".into());
    }
    if resolved.control.path.take().is_some() {
        resolved.notes.push("--record makes a connection of its own: ControlPath has no effect".into());
    }
    resolved.record = Some(PathBuf::from(file));
    Ok(())
}

/// Make the file of `--record`: closed to others (mode 0600, or on Windows
/// an access list of its own), and never over a file that exists.
pub fn create(path: &Path) -> Result<Target, String> {
    podssh_relay::cache::create_new_private(path).map(Target::new).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => {
            format!("--record {}: the file exists, and podssh records over none", path.display())
        }
        _ => format!("--record {}: {}", path.display(), podssh_ws::text::said(&e)),
    })
}

/// The file that this run made for `--record`, taken away when the run ends
/// with it empty (T-1234): the recording's header is its first bytes, so an
/// empty file means that no session began (a refused login, a host that
/// was not reached). Never a file that was there before: `create` makes
/// none over one. Where the system keeps an open file (Windows), it stays.
pub struct Discard(PathBuf);

impl Discard {
    pub fn new(path: PathBuf) -> Self {
        Discard(path)
    }
}

impl Drop for Discard {
    fn drop(&mut self) {
        if std::fs::metadata(&self.0).is_ok_and(|meta| meta.is_file() && meta.len() == 0) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_file_is_taken_away_and_one_with_a_header_stays() {
        let dir = std::env::temp_dir().join(format!("podssh-record-discard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (empty, kept) = (dir.join("empty.cast"), dir.join("kept.cast"));
        std::fs::write(&empty, b"").unwrap();
        std::fs::write(&kept, b"{\"version\": 2}\n").unwrap();
        drop(Discard::new(empty.clone()));
        drop(Discard::new(kept.clone()));
        drop(Discard::new(dir.join("never-made.cast")));
        assert!(!empty.exists(), "the empty file is gone");
        assert!(kept.exists(), "a recording stays");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
