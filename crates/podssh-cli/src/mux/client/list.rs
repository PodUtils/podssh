//! `list`: who serves each place.

use std::io::Write;

use serde_json::Value;

use super::super::binding;
use super::super::frame::Op;
use super::super::local::{self, Home, Site};
use super::super::{runtime, MuxArgs, ASK_WAIT, NO_RUNTIME};
use super::reach::ask;
use super::{no_place, Failed};
use crate::exitmap::sysexits::EX_UNAVAILABLE;

/// The pid of who serves `at`, and the host that its `start` named, when it
/// says one, within [`ASK_WAIT`].
async fn who(at: &str) -> Option<(u64, Option<String>)> {
    let request = binding::request(None, None, &Op::Check);
    let reply = tokio::time::timeout(ASK_WAIT, ask(&at.into(), at, &request, None, &mut |_| {})).await.ok()?.ok()?;
    Some((reply.get("pid").and_then(Value::as_u64)?, reply.get("host").and_then(Value::as_str).map(str::to_string)))
}

/// `list`: a line for each mux of the site: its host as `start` named it
/// (else its key), `running` and the pid or `no-answer` and `-`, and its
/// place; four fields with a tab between.
pub(in crate::mux) fn list(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let none = |out: &mut dyn Write, err: &mut dyn Write| {
        if args.machines.json {
            return list_end(args, Vec::new(), out);
        }
        let line = match args.home().is_some_and(|dir| super::super::home::has_machines(&dir)) {
            true => "no mux of one host runs; podssh mux status shows the machines of this home",
            false => "no mux runs",
        };
        let _ = writeln!(err, "podssh mux: {line}");
        0
    };
    let site = match args.home() {
        None => Site::Own,
        Some(dir) => match super::super::home::place::Home::check_owner(&dir).map(|()| Home::find(&dir)) {
            Err(fail) => return Failed::of_home(fail).say(args, err),
            Ok(Ok(home)) => Site::Home(home),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => return none(out, err),
            Ok(Err(e)) => return no_place(&e, err),
        },
    };
    let found = match local::all(&site) {
        Ok(found) => found,
        Err(e) => {
            let why = podssh_ws::text::said(&e);
            let _ = writeln!(err, "podssh mux: the places of the muxes cannot be read: {why}");
            return EX_UNAVAILABLE;
        }
    };
    if found.is_empty() {
        return none(out, err);
    }
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    let mut rows = Vec::new();
    for (key, at) in found {
        let answer = runtime.block_on(who(&at));
        // The engine's host, when it is one line whose place this is.
        let host = answer.as_ref().and_then(|(_, host)| host.as_deref()).filter(|host| {
            let own = local::place(&site, &local::key(host)).is_ok_and(|its| its == at);
            own && !host.chars().any(char::is_control)
        });
        list_row(args, &mut rows, host.unwrap_or(&key), answer.as_ref().map(|(pid, _)| *pid), &at.to_string(), out);
    }
    list_end(args, rows, out)
}

pub(in crate::mux) fn list_row(
    args: &MuxArgs,
    rows: &mut Vec<Value>,
    host: &str,
    pid: Option<u64>,
    place: &str,
    out: &mut dyn Write,
) {
    let state = if pid.is_some() { "running" } else { "no-answer" };
    if args.machines.json {
        rows.push(serde_json::json!({"host": host, "state": state, "pid": pid, "place": place}));
    } else {
        let pid = pid.map_or_else(|| "-".to_owned(), |n| n.to_string());
        let _ = writeln!(out, "{host}\t{state}\t{pid}\t{place}");
    }
}

pub(in crate::mux) fn list_end(args: &MuxArgs, rows: Vec<Value>, out: &mut dyn Write) -> i32 {
    if args.machines.json {
        return super::checked(serde_json::json!({"muxes": rows}), 0, out);
    }
    0
}
