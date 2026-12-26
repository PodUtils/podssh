//! How a command of `exec` ended, for a program: `--result FILE`, one JSON
//! object, written once at the end under another name and then renamed. An
//! exit code of 255 can be the command's own or podssh's: the object tells
//! them apart, and says whether the command was sent at all. With no file
//! there the client was killed, and the command may have run.

use std::io::{self, Write};

use serde_json::{json, Value};

use super::frame::{Ended, Why};
use crate::exitmap::sysexits::EX_IOERR;

/// The flag that names the file.
pub(super) const FLAG: &str = "--result";

/// The object of a command that ended as `ended`.
pub(super) fn object(ended: &Ended, sent: bool) -> Value {
    // The status is the command's only where podssh did not fail; one whose
    // output could not be written here had given 0.
    let its = match ended.why.as_ref().map(|why| why.code.as_str()) {
        None => sent.then_some(ended.code),
        Some("output_unwritten") => Some(0),
        Some(_) => None,
    };
    json!({
        "schema": 1,
        "ok": ended.why.is_none(),
        "sent": sent,
        "exit_code": its.filter(|_| ended.signal.is_none()),
        "signal": ended.signal,
        "lost": ended.lost,
        "error": ended.why.as_ref().map(|why| &why.text),
        "reason_code": ended.why.as_ref().map(|why| &why.code),
        "kind": ended.why.as_ref().map(|why| &why.kind),
    })
}

/// Write the object to `path`; a failure is a line on `err`.
pub(super) fn write(path: &str, ended: &Ended, sent: bool, err: &mut dyn Write) {
    crate::ssh::result::write_as(FLAG, "mux", path, &object(ended, sent), err);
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
    ended.why = Some(Why::new(text, "output_unwritten", "retry"));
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
            (end(255, None, true, why("connection_lost", "retry")), true, json!({"ok": false, "sent": true, "exit_code": null, "lost": true, "reason_code": "connection_lost", "kind": "retry"})),
            (end(74, None, false, why("output_unwritten", "retry")), true, json!({"ok": false, "sent": true, "exit_code": 0, "lost": false})),
            (end(255, None, false, why("not_running", "retry")), false, json!({"ok": false, "sent": false, "exit_code": null, "lost": false, "error": "why"})),
        ];
        for (ended, sent, want) in rows {
            let got = object(&ended, sent);
            for (field, value) in want.as_object().unwrap() {
                assert_eq!(&got[field], value, "{field} of {ended:?}: {got}");
            }
            assert_eq!(got["schema"], 1);
            assert_eq!(got.as_object().unwrap().len(), 9, "a field with no value is null, never missing: {got}");
        }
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
