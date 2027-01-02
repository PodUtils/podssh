//! How a command of `exec` ended, for a program: `--result FILE`, one JSON
//! object, written once at the end under another name and then renamed. An
//! exit code of 255 can be the command's own or podssh's: the object tells
//! them apart, and says whether the command was sent at all. An old file is
//! removed before anything else, and each end writes one, but for a file that
//! cannot be written, which ends the run with 73 first. So with no file there
//! the client was killed, and the command may have run.

mod before;

use std::io::{self, Write};

use serde_json::{json, Value};

pub(super) use self::before::taken;
pub(crate) use self::before::Before;
use super::frame::{Ended, Why};
use crate::exitmap::sysexits::EX_IOERR;

/// The flag that names the file.
pub(super) const FLAG: &str = "--result";

/// `kind`: may it be sent again? `retry` and `refused` say that nothing ran,
/// so a command that was sent has neither, but where the far side refused it.
fn kind(why: &Why, sent: bool) -> &str {
    match why.kind.as_str() {
        "retry" if sent => UNKNOWN,
        kind => kind,
    }
}

/// The kind of a failure after the send: the command may have run, and nobody
/// sends it again by themselves.
pub(super) const UNKNOWN: &str = "unknown";

/// More than an object takes.
const ROOM: usize = 8 << 10;

/// Make sure that `path` can take the object, and that nothing older is
/// there; why it cannot. A FIFO or a device stays as it is.
pub(super) fn prepare(path: &str) -> Result<(), String> {
    let target = std::path::Path::new(path);
    if let Some(why) = crate::ssh::result::no_place_for(FLAG, path) {
        return Err(why);
    }
    if crate::cp::special::local(target).is_some() {
        return Ok(());
    }
    let said = |e: io::Error| format!("{FLAG} {path}: {}", podssh_ws::text::said(&e));
    if target.is_dir() {
        return Err(format!("{FLAG} {path}: it is a directory"));
    }
    match std::fs::remove_file(target) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(said(e)),
        _ => {}
    }
    // The object comes under another name first, so the directory is asked.
    let probe = target.with_file_name(format!(".podssh-{:016x}.part", rand::random::<u64>()));
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe);
    // A full disk makes a file, and takes no byte of it.
    let wrote = made.and_then(|mut file| file.write_all(&[b' '; ROOM]));
    let gone = std::fs::remove_file(&probe);
    wrote.and(gone).map_err(said)
}

/// Write the object of a run that ended with `code` before it asked a mux.
pub(super) fn refused(path: &str, code: i32, text: &str, err: &mut dyn Write) {
    let (word, kind) = match code {
        crate::exitmap::sysexits::EX_USAGE => ("usage", "usage"),
        crate::exitmap::sysexits::EX_CONFIG => ("config_bad", "refused"),
        _ => ("internal", "refused"),
    };
    write(path, None, &Ended { code, signal: None, lost: false, why: Some(Why::new(text, word, kind)) }, false, err);
}

/// The object of the command `id` that ended as `ended`.
pub(super) fn object(id: Option<&str>, ended: &Ended, sent: bool) -> Value {
    // The status is the command's only where podssh did not fail; one whose
    // output could not be written here had given 0.
    let its = match ended.why.as_ref().map(|why| why.code.as_str()) {
        None => sent.then_some(ended.code),
        Some("output_unwritten") => Some(0),
        Some(_) => None,
    };
    json!({
        "schema": crate::man::compat::V1,
        "id": id,
        "ok": ended.why.is_none(),
        "sent": sent,
        "exit_code": its.filter(|_| ended.signal.is_none()),
        "signal": ended.signal,
        "lost": ended.lost,
        "error": ended.why.as_ref().map(|why| &why.text),
        "reason_code": ended.why.as_ref().map(|why| &why.code),
        "kind": ended.why.as_ref().map(|why| kind(why, sent)),
    })
}

/// Write the object to `path`; a failure is a line on `err`. The exit code of
/// the run: a command that gave 0 and whose object could not be written gives
/// 74, as one whose output could not be.
pub(super) fn write(path: &str, id: Option<&str>, ended: &Ended, sent: bool, err: &mut dyn Write) -> i32 {
    match crate::ssh::result::write_as(FLAG, "mux", path, &object(id, ended, sent), err) {
        false if ended.code == 0 => {
            super::diagnostic::note("output_unwritten", "the result file could not be written", json!(sent));
            EX_IOERR
        }
        _ => ended.code,
    }
}

/// Keep the first failure of this process's stdout; a reader that went away,
/// as `head` does, is none.
pub(super) fn keep_unwritten(unwritten: &mut Option<String>, wrote: io::Result<()>) {
    if let Err(e) = wrote {
        if e.kind() != io::ErrorKind::BrokenPipe && unwritten.is_none() {
            *unwritten = Some(podssh_ws::text::said(&e));
        }
    }
}

/// A command that gave 0 and whose output could not be written gives 74 with
/// one line, as in `podssh ssh` (T-1130); a failed one keeps its status.
pub(super) fn unwritten(ended: &mut Ended, line: &mut Option<String>, why: Option<String>) {
    let (Some(why), 0) = (why, ended.code) else { return };
    let text = format!("the output could not be written: {why}");
    *line = Some(text.clone());
    ended.code = EX_IOERR;
    ended.why = Some(Why::new(text, "output_unwritten", UNKNOWN));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each end of a command as a program reads it: whose status it is, and
    /// whether the command may have run.
    #[test]
    fn the_object_says_whose_end_it_was() {
        let why = |code: &str, kind: &str| Some(Why::new("why", code, kind));
        let end = |code, signal: Option<&str>, lost, why| Ended { code, signal: signal.map(str::to_string), lost, why };
        #[rustfmt::skip]
        let rows = [
            (end(0, None, false, None), true, json!({"ok": true, "sent": true, "exit_code": 0, "signal": null, "lost": false, "reason_code": null})),
            (end(255, None, false, None), true, json!({"ok": true, "sent": true, "exit_code": 255, "lost": false})),
            (end(143, Some("TERM"), false, None), true, json!({"ok": true, "exit_code": null, "signal": "TERM"})),
            (end(255, None, true, why("connection_lost", "unknown")), true, json!({"ok": false, "sent": true, "exit_code": null, "lost": true, "reason_code": "connection_lost", "kind": "unknown"})),
            (end(74, None, false, why("output_unwritten", "unknown")), true, json!({"ok": false, "sent": true, "exit_code": 0, "lost": false, "kind": "unknown"})),
            (end(255, None, false, why("not_running", "refused")), false, json!({"ok": false, "sent": false, "exit_code": null, "lost": false, "error": "why", "kind": "refused"})),
            (end(75, None, false, why("dial_timeout", "retry")), false, json!({"ok": false, "sent": false, "kind": "retry"})),
            // Whoever made it: what was sent is never told to be sent again.
            (end(255, None, false, why("internal", "retry")), true, json!({"ok": false, "sent": true, "kind": "unknown"})),
            (end(255, None, false, why("command_refused", "refused")), false, json!({"ok": false, "sent": false, "kind": "refused"})),
        ];
        for (ended, sent, want) in rows {
            let got = object(Some("c1"), &ended, sent);
            for (field, value) in want.as_object().unwrap() {
                assert_eq!(&got[field], value, "{field} of {ended:?}: {got}");
            }
            assert_eq!(got["schema"], 1);
            assert_eq!(
                (&got["id"], got.as_object().unwrap().len()),
                (&json!("c1"), 10),
                "a field with no value is null, never missing: {got}"
            );
        }
    }

    /// An old object is gone before anything runs, no other file stays, and a
    /// place that takes no file is told before.
    #[test]
    fn a_file_is_made_ready_or_refused_before_the_run() {
        let dir = std::env::temp_dir().join(format!("podssh-mux-result-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let old = dir.join("r.json");
        std::fs::write(&old, "old").unwrap();
        for _ in 0..2 {
            assert_eq!(prepare(old.to_str().unwrap()), Ok(()));
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "only the directory is left");
        }
        for bad in [dir.join("sub"), dir.join("none/r.json")] {
            let why = prepare(bad.to_str().unwrap()).unwrap_err();
            assert!(why.starts_with("--result ") && why.contains("directory"), "{why}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_status_of_0_whose_output_failed_is_74_with_a_line() {
        for (code, why, gives, says) in [(0, Some("full"), 74, true), (4, Some("full"), 4, false), (0, None, 0, false)]
        {
            let (mut ended, mut line) = (Ended { code, ..Ended::default() }, None);
            unwritten(&mut ended, &mut line, why.map(str::to_string));
            assert_eq!((ended.code, line.is_some()), (gives, says), "{code} {why:?}");
        }
    }
}
