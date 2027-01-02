//! The client of the engine: `start` sends the engine into the background
//! ([`super::engine`]), and `exec`, `forward`, `check`, `stop` and `list` ask
//! it on its local stream ([`super::local`]), in frames ([`super::frame`]).
//! It is the client of Windows, and that of each system for a mux of a home.
//! `exec` is in [`super::client_exec`].

mod list;
mod reach;
mod start;

use std::io::Write;

use podssh_ssh::EXIT_FAILURE;
use serde_json::{json, Value};

pub(super) use self::list::list;
#[cfg(unix)]
pub(super) use self::list::{list_end, list_row};
use self::reach::asked;
pub(super) use self::reach::{ask, ask_before, reach, Patience, STILL};
pub(super) use self::start::{serves, start, LEFT};
use super::frame::{self, Op, Why};
use super::local::{self, Home, Site};
use super::{binding, no_mux, MuxArgs, Spec};
use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_TEMPFAIL, EX_UNAVAILABLE};

/// The line of a place that has no name, as this process's user cannot be
/// read, and its code.
fn no_place(e: &std::io::Error, err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "podssh mux: {}", podssh_ws::text::said(e));
    EX_UNAVAILABLE
}

/// Where a mux is found.
#[derive(Clone)]
pub(super) enum Found {
    /// The place of a mux of one host.
    At(String),
    /// A machine of a home. Its process may start or change just now, so a
    /// client waits for one that takes it.
    Machine(super::home::place::Home, String),
}

impl From<&str> for Found {
    fn from(at: &str) -> Found {
        Found::At(at.to_string())
    }
}

impl std::fmt::Display for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Found::At(at) => f.write_str(at),
            Found::Machine(home, _) => write!(f, "{}", home.dir.display()),
        }
    }
}

/// A local stream to a mux.
pub(super) type Stream = Box<dyn super::home::wire::Duplex>;

/// Where the mux of `args` listens, for a client; the end of the run, said,
/// where there is no such place.
pub(super) fn find(args: &MuxArgs) -> Result<Found, Failed> {
    let host = args.host();
    if let Some(dir) = args.home() {
        super::home::place::Home::check_owner(&dir).map_err(Failed::of_home)?;
    }
    // A machine of the home by its name.
    if let Some((home, name)) = args.home().and_then(|dir| super::home::client::machine_of(&dir, host)) {
        return Ok(Found::Machine(home.started_by_others(args.no_start), name));
    }
    let place = local::place(&site(args)?, &local::key(host));
    // A home with machines and no mux of a host by that name: the word is
    // most often a slip, and the advice to start it would dial a stranger.
    #[cfg(unix)]
    if let (Some(dir), Ok(at)) = (args.home().filter(|_| !args.start), &place)
        && !std::path::Path::new(at).exists()
    {
        super::home::no_such(&dir, host).map_err(Failed::of_home)?;
    }
    place.map(Found::At).map_err(|e| Failed {
        code: EX_UNAVAILABLE,
        line: podssh_ws::text::said(&e),
        why: Why::new(podssh_ws::text::said(&e), "internal", "retry"),
    })
}

/// The home of `args` that is there, or this user's muxes with none.
pub(super) fn site(args: &MuxArgs) -> Result<Site, Failed> {
    let Some(dir) = args.home() else { return Ok(Site::Own) };
    super::home::place::Home::check_owner(&dir).map_err(Failed::of_home)?;
    Home::find(&dir).map(Site::Home).map_err(|e| {
        let why = format!("the home {}: {}", dir.display(), podssh_ws::text::said(&e));
        Failed::none(args.host(), &why)
    })
}

/// A run of a client that got nothing from a mux: its exit code, its line,
/// and why in the words of the contract.
pub(super) struct Failed {
    pub code: i32,
    pub line: String,
    pub why: Why,
}

impl Failed {
    /// Nothing serves the mux of `host`.
    pub(super) fn none(host: &str, why: &str) -> Failed {
        let line = no_mux(host, why);
        Failed { code: EXIT_FAILURE, why: Why::new(line.clone(), "not_running", "refused"), line }
    }

    /// The mux of `host` was stopped, or ended, under a command that waited.
    pub(super) fn ended(host: &str) -> Failed {
        let line = format!("the mux of {host} ended before the command was sent; nothing ran");
        Failed { code: EXIT_FAILURE, why: Why::new(line.clone(), "not_running", "refused"), line }
    }

    pub(super) fn of(line: String, code: i32) -> Failed {
        Failed { code, why: Why::new(line.clone(), "internal", "retry"), line }
    }

    /// Another login has the handle.
    fn mismatch() -> Failed {
        let why = Why::new(binding::MISMATCH, "config_bad", "refused");
        Failed { code: EXIT_FAILURE, line: binding::MISMATCH.into(), why }
    }

    /// What a home says of one of its machines.
    pub(super) fn of_home(fail: super::home::answer::Fail) -> Failed {
        Failed { code: fail.exit, why: Why::new(fail.text.clone(), fail.code, fail.kind.word()), line: fail.text }
    }

    pub(super) fn say(&self, args: &MuxArgs, err: &mut dyn Write) -> i32 {
        super::diagnostic::note(&self.why.code, &self.line, Value::Bool(false));
        let _ = writeln!(err, "podssh mux: {}", self.line);
        self.code(args)
    }

    /// The exit code: with a home, the contract's 69 where nothing runs, and
    /// 78 for a handle of another login, as 255 there says that a command may
    /// have run.
    fn code(&self, args: &MuxArgs) -> i32 {
        code_of(args, &self.why, self.code)
    }
}

/// The exit code of a run whose command was not sent.
pub(super) fn code_of(args: &MuxArgs, why: &Why, code: i32) -> i32 {
    if args.home().is_some() {
        code_in_home(why, code)
    } else {
        code
    }
}

/// The same for a command that is surely of a home.
pub(super) fn code_in_home(why: &Why, code: i32) -> i32 {
    match why.code.as_str() {
        "not_running" => EX_UNAVAILABLE,
        "config_bad" => EX_CONFIG,
        _ => code,
    }
}

/// The place is another user's: no try helps until that one leaves it.
fn foreign(line: String) -> Failed {
    Failed { code: EX_NOPERM, why: Why::new(line.clone(), "busy_elsewhere", "refused"), line }
}

/// Why the stream at `at` did not open.
pub(super) fn unreached(at: &str, host: &str, e: &std::io::Error) -> Failed {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => foreign(podssh_ws::text::said(e)),
        _ => Failed::none(host, &format!("{at}: {}", podssh_ws::text::said(e))),
    }
}

/// The refusal of a request, from the reply that says no.
pub(super) fn said_no(body: &[u8], host: &str, code: i32, text: &str) -> Failed {
    let line = format!("the mux of {host}: {text}");
    let why = frame::refusal(body).unwrap_or_else(|| Why::new(text, "internal", "retry"));
    Failed { code, line, why }
}

pub(super) fn no_protocol(host: &str, at: &Found) -> String {
    format!("the mux of {host} on {at} gave no reply of this protocol")
}

/// `op` for the mux of `args`: its handle, and the login where one is named
/// beside it, go with it.
pub(super) fn request(args: &MuxArgs, op: &Op) -> Vec<u8> {
    binding::request(Some(args.host()), args.mux_key.as_ref().and(args.ssh.destination.as_deref()), op)
}

/// Whether the mux of `args` is the login that is named beside `--mux-key`.
/// A client that speaks SSH cannot say it in its own stream, so it asks first.
pub(super) fn admitted(args: &MuxArgs) -> Result<(), Failed> {
    if args.mux_key.is_none() {
        return Ok(());
    }
    asked(args, &Op::Check, &mut std::io::stderr()).map(drop)
}

/// `op` of the mux of `args` that gives nothing back; the exit code.
fn done(args: &MuxArgs, op: &Op, err: &mut dyn Write) -> i32 {
    match asked(args, op, err) {
        Ok(_) => 0,
        Err(failed) => failed.say(args, err),
    }
}

/// `forward add` and `rm`.
pub(super) fn forward(args: &MuxArgs, add: bool, spec: &Spec, err: &mut dyn Write) -> i32 {
    done(args, &Op::Forward { add, spec: spec.clone() }, err)
}

/// `forward list`: a line for each: `-R SPEC`, where it stands, its open and
/// all its connections, and what went wrong last; a tab between.
pub(super) fn forwards(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let reply = match asked(args, &Op::Tunnels, err) {
        Ok((_, reply)) => reply,
        Err(failed) => return failed.say(args, err),
    };
    for row in reply.get("tunnels").and_then(Value::as_array).into_iter().flatten() {
        let text = |name: &str| podssh_ws::text::one_line(row[name].as_str().unwrap_or("-"));
        let count = |name: &str| row[name].as_u64().unwrap_or_default();
        let (open, total) = (count("connections_open"), count("connections_total"));
        let (kind, spec, state, trouble) = (text("kind"), text("spec"), text("state"), text("last_error"));
        let _ = writeln!(out, "-{kind} {spec}\t{state}\t{open}\t{total}\t{trouble}");
    }
    0
}

/// What the mux says of its connection in the reply to `check`.
struct Reported {
    /// `running` where a command goes out now, else the state's word.
    word: String,
    pid: u64,
    /// Why no command goes out now, and what `check` gives for it.
    trouble: Option<(String, i32)>,
    /// The reason of its lock file, while that is there.
    locked: Option<String>,
}

impl Reported {
    fn of(host: &str, reply: &serde_json::Map<String, Value>) -> Reported {
        let text = |name: &str| reply.get(name).and_then(Value::as_str);
        let pid = reply.get("pid").and_then(Value::as_u64).unwrap_or_default();
        let locked = text("lock_reason").map(String::from);
        let state = text("state").filter(|state| *state != "up");
        let Some(state) = state else { return Reported { word: "running".into(), pid, trouble: None, locked } };
        let code = match (state, text("reason_code")) {
            ("refused", Some("config_bad")) => EX_CONFIG,
            ("refused" | "expired", _) => EX_NOPERM,
            _ => EX_TEMPFAIL,
        };
        let why = text("waiting_reason").map_or_else(String::new, |why| format!(": {why}"));
        let trouble = Some((format!("the mux of {host} is {state}{why}"), code));
        Reported { word: state.into(), pid, trouble, locked }
    }
}

/// `check`: `running`, `locked`, or the state of a mux that is not connected, the
/// engine's pid and its place on stdout; 0 only where a command goes out now.
/// With `--json` the machine's row of the status, and the place, in place of
/// the line.
pub(super) fn check(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let json = args.machines.json;
    let (at, reply) = match asked(args, &Op::Check, err) {
        Ok(got) => got,
        Err(failed) if json => {
            let Why { text, code, kind } = &failed.why;
            return checked(json!({"error": text, "reason_code": code, "kind": kind}), failed.code(args), out);
        }
        Err(failed) => return failed.say(args, err),
    };
    let Reported { mut word, pid, mut trouble, locked } = Reported::of(args.host(), &reply);
    // Connected or not: no command goes out, and none waits.
    if let Some(why) = locked {
        word = "locked".into();
        trouble = Some((format!("the mux of {} is locked: {why}", args.host()), EX_NOPERM));
    }
    if json {
        let mut fields = Value::Object(reply);
        fields["place"] = at.to_string().into();
        let code = trouble.as_ref().map_or(0, |(_, code)| *code);
        if let Some((line, code)) = trouble {
            fields["error"] = line.into();
            if word == "locked" || fields["reason_code"].is_null() {
                fields["reason_code"] = word.into();
            }
            fields["kind"] = if code == EX_TEMPFAIL { "retry" } else { "refused" }.into();
        }
        return checked(fields, code, out);
    }
    let _ = writeln!(out, "{word}\t{pid}\t{at}");
    trouble.map_or(0, |(line, code)| {
        let _ = writeln!(err, "podssh mux: {line}");
        code
    })
}

/// The document of `check --json`, and the exit code.
pub(super) fn checked(fields: Value, code: i32, out: &mut dyn Write) -> i32 {
    if let (Some(word), Some(text)) = (fields["reason_code"].as_str(), fields["error"].as_str()) {
        super::diagnostic::note(word, text, Value::Bool(false));
    }
    let mut fields = super::home::answer::fields(fields);
    fields.remove("ok");
    fields.remove("schema");
    let _ = writeln!(out, "{}", super::home::answer::document(code == 0, fields));
    code
}

/// `stop`: the engine ends, and its connection. The mark comes first, also
/// where none runs just now: the next ssh of an editor would start it again.
pub(super) fn stop(args: &MuxArgs, err: &mut dyn Write) -> i32 {
    let site = match site(args) {
        Ok(site) => site,
        Err(failed) => return failed.say(args, err),
    };
    let mark = local::turn_place(&site, &local::key(args.host()))
        .and_then(|place| super::beside::Beside::of(&place).stop().map_err(|e| podssh_ws::text::said(&e)));
    let stopped = match asked(args, &Op::Stop, err) {
        Ok((_, reply)) => {
            let left = super::engine::sent::Left::of(&Value::Object(reply));
            if left.is_empty() {
                0
            } else {
                let _ = writeln!(err, "podssh mux: {}", super::home::cmd_end::names(&left));
                crate::exit_codes::EXIT_DRAIN
            }
        }
        Err(failed) => failed.say(args, err),
    };
    stop_result(mark, stopped, err)
}

fn stop_result(mark: Result<(), String>, stopped: i32, err: &mut dyn Write) -> i32 {
    if let Err(why) = mark {
        let _ = writeln!(err, "podssh mux: connect --start can start it again, as no stop mark was made: {why}");
        return crate::exitmap::sysexits::EX_CANTCREAT;
    }
    stopped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daemon_ack_cannot_hide_missing_mark() {
        let mut err = Vec::new();
        assert_eq!(stop_result(Err("disk full".into()), 0, &mut err), 73);
        assert!(String::from_utf8(err).unwrap().contains("disk full"));
    }

    /// A place of another user is refused in each word that a program reads:
    /// the code, the kind and the reason.
    #[test]
    fn a_place_of_another_user_is_refused_and_not_tried_again() {
        let failed = unreached("/run/x", "box1", &std::io::ErrorKind::PermissionDenied.into());
        assert_eq!((failed.code, &*failed.why.kind, &*failed.why.code), (77, "refused", "busy_elsewhere"));
    }

    #[test]
    fn check_is_0_only_where_a_command_goes_out_now() {
        for (reply, word, code) in [
            (r#"{"pid": 7}"#, "running", None),
            (r#"{"pid": 7, "state": "up"}"#, "running", None),
            (
                r#"{"pid": 7, "state": "refused", "reason_code": "dial_refused", "waiting_reason": "w"}"#,
                "refused",
                Some(77),
            ),
            (r#"{"pid": 7, "state": "refused", "reason_code": "host_key_changed"}"#, "refused", Some(77)),
            (r#"{"pid": 7, "state": "refused", "reason_code": "config_bad"}"#, "refused", Some(78)),
            (r#"{"pid": 7, "state": "down", "reason_code": "dial_failed", "waiting_reason": "w"}"#, "down", Some(75)),
            (r#"{"pid": 7, "state": "connecting", "waiting_reason": null}"#, "connecting", Some(75)),
            (r#"{"pid": 7, "state": "silent", "reason_code": "machine_silent"}"#, "silent", Some(75)),
        ] {
            let got = Reported::of("box1", serde_json::from_str::<Value>(reply).unwrap().as_object().unwrap());
            assert_eq!((&*got.word, got.pid, got.trouble.as_ref().map(|t| t.1)), (word, 7, code), "{reply}");
            let line = got.trouble.map(|t| t.0).unwrap_or_default();
            assert_eq!(line.ends_with(": w"), reply.contains(r#""w""#), "{line}");
        }
    }
}
