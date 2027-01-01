//! Keep the structured cause until the caller knows the final process status.
use std::cell::RefCell;
use std::io::{self, Write};

use serde_json::{json, Value};

use super::{frame::Ended, home::answer::WORDS, MuxArgs};

struct Cause {
    word: String,
    text: String,
    sent: Value,
    source: &'static str,
}

thread_local! {
    static CAUSE: RefCell<Option<Cause>> = const { RefCell::new(None) };
    static ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn requested() -> bool {
    std::env::var_os("PODSSH_ERRORS").is_some_and(|value| value == "json")
}

pub(super) fn note(word: &str, text: &str, sent: Value) {
    if ENABLED.get() {
        CAUSE.replace(Some(Cause::new(word, text, sent)));
    }
}

impl Cause {
    fn new(word: &str, text: &str, sent: Value) -> Self {
        let (word, text) =
            if WORDS.contains(&word) { (word, text.to_string()) } else { ("internal", format!("{word}: {text}")) };
        Self { word: word.into(), text, sent, source: "podssh" }
    }

    fn write(self, exit: i32, err: &mut dyn Write) {
        let doc = json!({"schema": super::home::answer::SCHEMA, "reason_code": self.word,
            "exit_code": exit, "sent": self.sent, "source": self.source, "error": self.text});
        let _ = writeln!(err, "{doc}");
    }
}

pub(super) fn ended(end: &Ended, sent: bool) {
    if !ENABLED.get() || end.code == 0 {
        return;
    }
    if let Some(why) = &end.why {
        let sent = if sent && (why.kind == "unknown" || why.kind == "retry") { json!("unknown") } else { json!(sent) };
        note(&why.code, &why.text, sent);
    } else {
        let mut cause = Cause::new("remote_exit", "the remote command ended", json!(true));
        cause.source = "remote";
        CAUSE.replace(Some(cause));
    }
}

fn word(code: i32) -> &'static str {
    use crate::exitmap::sysexits::*;
    match code {
        crate::exit_codes::EXIT_DRAIN => "drain_incomplete",
        EX_USAGE => "usage",
        EX_CONFIG => "config_bad",
        EX_CANTCREAT | EX_IOERR => "output_unwritten",
        EX_TEMPFAIL => "no_answer",
        EX_UNAVAILABLE => "not_running",
        EX_NOPERM => "refused",
        _ => "internal",
    }
}

// Bound the copy even when a remote command writes continuously to stderr.
struct Last<'a> {
    err: &'a mut dyn Write,
    tail: Vec<u8>,
}

impl Write for Last<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        const MAX: usize = 2048;
        let n = self.err.write(data)?;
        let keep = &data[n.saturating_sub(MAX)..n];
        self.tail.drain(..(self.tail.len() + keep.len()).saturating_sub(MAX));
        self.tail.extend_from_slice(keep);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.err.flush()
    }
}

pub fn run(args: &MuxArgs, tty: crate::pager::Tty, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if !args.machines.json && !requested() {
        return super::run_inner(args, tty, out, err);
    }
    ENABLED.set(true);
    CAUSE.take();
    let mut last = Last { err, tail: Vec::new() };
    let exit = super::run_inner(args, tty, out, &mut last);
    ENABLED.set(false);
    if exit != 0 {
        let cause = CAUSE.take().unwrap_or_else(|| {
            let lines = String::from_utf8_lossy(&last.tail);
            let text = lines.lines().last().unwrap_or("the mux operation failed");
            Cause::new(
                word(exit),
                text,
                if exit == crate::exit_codes::EXIT_DRAIN { json!("unknown") } else { json!(false) },
            )
        });
        cause.write(exit, last.err);
    }
    exit
}

pub(crate) fn before_parse(argv: &[std::ffi::OsString]) -> bool {
    argv.first().is_some_and(|s| s == "mux")
        && (requested() || argv.iter().take_while(|s| *s != "--").any(|s| s == "--json"))
}

pub(crate) fn before(exit: i32, text: &str, err: &mut dyn Write) {
    Cause::new(word(exit), text, json!(false)).write(exit, err);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mux::frame::Why;

    #[test]
    fn remote_and_local_statuses_overlap() {
        for code in [69, 75, 77, 255] {
            for (why, sent, want, source) in [
                (None, true, json!(true), "remote"),
                (Some(Why::new("lost", "connection_lost", "unknown")), true, json!("unknown"), "podssh"),
                (Some(Why::new("new refusal", "future_word", "refused")), false, json!(false), "podssh"),
            ] {
                ENABLED.set(true);
                ended(&Ended { code, signal: None, lost: false, why }, sent);
                ENABLED.set(false);
                let cause = CAUSE.take().unwrap();
                assert_eq!((cause.source, cause.sent), (source, want));
                if !sent {
                    assert!(cause.text.contains("future_word"));
                }
            }
        }
    }

    #[test]
    fn failures_have_one_diagnostic() {
        for sub in [
            "exec",
            "check",
            "forward",
            "start",
            "connect",
            "list",
            "stop",
            "status",
            "remove",
            "add",
            "change",
            "tunnel",
            "restart",
            "autostart",
            "guard",
            "run",
            "ssh-config",
        ] {
            let args = MuxArgs {
                subcommand: Some(sub.into()),
                bad_ahead: Some("bad".into()),
                machines: super::super::home::HomeFlags { json: true, ..Default::default() },
                ..Default::default()
            };
            let mut err = Vec::new();
            let exit = run(&args, crate::pager::Tty { stdin: false, stdout: false }, &mut Vec::new(), &mut err);
            assert_ne!(exit, 0, "{sub}");
            let docs: Vec<Value> =
                err.split(|b| *b == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).collect();
            assert_eq!(docs.len(), 1, "{sub}");
            assert_eq!(docs[0]["exit_code"], exit);
            assert_eq!(docs[0]["sent"], false);
            assert!(WORDS.contains(&docs[0]["reason_code"].as_str().unwrap()));
        }
    }
}
