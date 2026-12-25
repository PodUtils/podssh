//! Who serves a place: for `list`, and for a `start` that finds one taken.

use std::io::Write;

use serde_json::Value;

use super::super::binding::{self, Binding};
use super::super::frame::Op;
use super::super::local::{self, Home, Site};
use super::super::{runtime, MuxArgs, ASK_WAIT, NO_RUNTIME};
use super::{ask, no_place};
use crate::exitmap::sysexits::EX_UNAVAILABLE;

/// An engine that answers.
pub(super) struct Live {
    pub pid: u64,
    /// The host that its `start` named, when it says one.
    host: Option<String>,
    /// Its login, with a handle; the outer `None` is one that does not read.
    pub binding: Option<Option<Binding>>,
}

/// Who serves `at`, within [`ASK_WAIT`]: the engine of `key`, or whoever it is.
pub(super) async fn who(at: &str, key: Option<&str>) -> Option<Live> {
    let request = binding::request(key, None, &Op::Check);
    let reply = tokio::time::timeout(ASK_WAIT, ask(at, key.unwrap_or(at), &request)).await.ok()?.ok()?;
    let binding = reply.get("binding").cloned().map(serde_json::from_value).transpose().ok();
    let host = reply.get("host").and_then(Value::as_str).map(str::to_string);
    Some(Live { pid: reply.get("pid").and_then(Value::as_u64)?, host, binding })
}

/// `list`: a line for each mux of the site: its host as `start` named it
/// (else its key), `running` and the pid or `no-answer` and `-`, and its
/// place; four fields with a tab between.
pub(in crate::mux) fn list(args: &MuxArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let none = |err: &mut dyn Write| {
        let _ = writeln!(err, "podssh mux: no mux runs");
        0
    };
    let site = match args.home() {
        None => Site::Own,
        Some(dir) => match Home::find(&dir) {
            Ok(home) => Site::Home(home),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return none(err),
            Err(e) => return no_place(&e, err),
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
        return none(err);
    }
    let Some(runtime) = runtime(err) else { return NO_RUNTIME };
    for (key, at) in found {
        let answer = runtime.block_on(who(&at, None));
        // The engine's host, when it is one line whose place this is.
        let host = answer.as_ref().and_then(|live| live.host.as_deref()).filter(|host| {
            let own = local::place(&site, &local::key(host)).is_ok_and(|its| its == at);
            own && !host.chars().any(char::is_control)
        });
        let state = answer.as_ref().map_or_else(|| "no-answer\t-".into(), |live| format!("running\t{}", live.pid));
        let _ = writeln!(out, "{}\t{state}\t{at}", host.unwrap_or(&key));
    }
    0
}
