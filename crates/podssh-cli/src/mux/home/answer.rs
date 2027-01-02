//! What a command of a home answers: one line for a person, or one JSON
//! document of version 1 for a program; and why it could not, by the words
//! that a program reads (`kind`, `reason_code`) and the exit code.

use std::io::Write;

use serde_json::{json, Map, Value};

use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_SOFTWARE, EX_TEMPFAIL, EX_UNAVAILABLE, EX_USAGE};
use crate::mux::engine::gate::{self, EXPIRED, LOCKED};

/// The version of each document.
pub const SCHEMA: u64 = 1;

/// Whether a later try can work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Retry,
    Refused,
    Usage,
    /// Something was sent and nobody knows its end: no later try tells it.
    Unknown,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Retry => "retry",
            Kind::Refused => "refused",
            Kind::Usage => "usage",
            Kind::Unknown => "unknown",
        }
    }
}

/// A command that was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fail {
    pub kind: Kind,
    pub code: &'static str,
    pub text: String,
    pub exit: i32,
}

pub type Done<T> = Result<T, Fail>;

impl Fail {
    pub fn usage(text: impl Into<String>) -> Fail {
        Fail { kind: Kind::Usage, code: "usage", text: text.into(), exit: EX_USAGE }
    }

    /// A file or a setting that somebody must repair.
    pub fn config(text: impl Into<String>) -> Fail {
        Fail { kind: Kind::Refused, code: "config_bad", text: text.into(), exit: EX_CONFIG }
    }

    pub fn no_key(text: impl Into<String>) -> Fail {
        Fail { kind: Kind::Refused, code: "host_key_missing", text: text.into(), exit: EX_CONFIG }
    }

    pub fn no_machine(name: &str) -> Fail {
        let text = format!("no machine {name:?} in this home; podssh mux status names each one");
        Fail { kind: Kind::Refused, code: "no_such_machine", text, exit: EX_CONFIG }
    }

    pub fn not_running(text: impl Into<String>) -> Fail {
        Fail { kind: Kind::Refused, code: "not_running", text: text.into(), exit: EX_UNAVAILABLE }
    }

    /// The lock file of the machine is there, and gives the reason `why`.
    pub fn locked(why: &str) -> Fail {
        Fail { kind: Kind::Refused, code: LOCKED, text: gate::text(why), exit: EX_NOPERM }
    }

    /// The time of the machine ended at the second `end`, where it did.
    pub fn in_time(end: Option<i64>) -> Done<()> {
        let text = |why: podssh_ssh::warm::upstream::Refused| why.text;
        gate::in_time(end).map_err(|why| Fail { kind: Kind::Refused, code: EXPIRED, text: text(why), exit: EX_NOPERM })
    }

    /// Another process does it now, or did not end in time.
    pub fn busy(text: impl Into<String>) -> Fail {
        Fail { kind: Kind::Retry, code: "busy_elsewhere", text: text.into(), exit: EX_TEMPFAIL }
    }

    /// The home or a name of it is another user's: no try helps until that
    /// one leaves it.
    pub fn foreign(text: impl Into<String>) -> Fail {
        Fail { kind: Kind::Refused, code: "busy_elsewhere", text: text.into(), exit: EX_NOPERM }
    }

    /// Why a local stream could not be made.
    pub fn no_stream(e: &std::io::Error) -> Fail {
        let text = format!("no local stream: {}", podssh_ws::text::said(e));
        match e.kind() {
            std::io::ErrorKind::PermissionDenied => Fail::foreign(text),
            std::io::ErrorKind::WouldBlock => Fail::busy(text),
            _ => Fail::config(text),
        }
    }

    pub fn internal(text: impl Into<String>) -> Fail {
        Fail { kind: Kind::Retry, code: "internal", text: text.into(), exit: EX_SOFTWARE }
    }

    /// What a mux said of a machine, in the words of the contract.
    pub fn said(why: &crate::mux::frame::Why, exit: i32) -> Fail {
        let kind = match why.kind.as_str() {
            "refused" => Kind::Refused,
            "usage" => Kind::Usage,
            _ => Kind::Retry,
        };
        let code = WORDS.iter().find(|word| **word == why.code).copied().unwrap_or("internal");
        let text = if code == "internal" && why.code != code {
            format!("{}: {}", why.code, why.text)
        } else {
            why.text.clone()
        };
        Fail { kind, code, text, exit }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("error".into(), json!(self.text));
        fields.insert("reason_code".into(), json!(self.code));
        fields.insert("kind".into(), json!(self.kind.word()));
        fields
    }
}

/// A document: `schema`, `ok`, then `fields`.
pub fn document(ok: bool, fields: Map<String, Value>) -> String {
    let mut all = Map::new();
    all.insert("schema".into(), json!(SCHEMA));
    all.insert("ok".into(), json!(ok));
    all.extend(fields);
    Value::Object(all).to_string()
}

/// The fields of a `json!({...})`.
pub fn fields(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

/// How a command says its end.
pub struct Said<'a> {
    pub json: bool,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

impl Said<'_> {
    /// Done: `fields` for a program, else `line` for a person.
    pub fn done(&mut self, fields: Value, line: &str) -> i32 {
        if self.json {
            let _ = writeln!(self.out, "{}", document(true, self::fields(fields)));
        } else if !line.is_empty() {
            let _ = writeln!(self.out, "{line}");
        }
        0
    }

    /// Not done: the document on stdout, or the line on stderr; `also` holds
    /// the fields that the command gives in either case.
    pub fn failed(&mut self, fail: &Fail, also: Value) -> i32 {
        super::super::diagnostic::note(
            fail.code,
            &fail.text,
            if fail.kind == Kind::Unknown { json!("unknown") } else { json!(false) },
        );
        if self.json {
            let mut fields = self::fields(also);
            fields.extend(fail.fields());
            let _ = writeln!(self.out, "{}", document(false, fields));
        } else {
            let _ = writeln!(self.err, "podssh mux: {}", fail.text);
        }
        fail.exit
    }

    /// A line for a person, never in the way of a document.
    pub fn note(&mut self, line: &str) {
        let _ = writeln!(self.err, "podssh mux: {line}");
    }
}

pub const WORDS: &[&str] = &[
    "dial_refused",
    "dial_timeout",
    "dial_failed",
    "dial_queued",
    "login_refused",
    "host_key_changed",
    "host_key_missing",
    "machine_silent",
    "connection_lost",
    "not_running",
    "no_such_machine",
    "busy_elsewhere",
    "config_bad",
    "no_answer",
    "usage",
    EXPIRED,
    LOCKED,
    "command_refused",
    "session_refused",
    "sessions_full",
    "no_status",
    "internal",
    "output_unwritten",
    "port_held",
    "forward_target_down",
    "drain_incomplete",
    "interrupted",
    "command_record",
    "remote_exit",
    "refused",
    "forward_refused",
    "output_closed",
    "down",
    "silent",
    "waiting",
    "connecting",
    "unknown_op",
    "unknown_version",
];
