//! The requests of the clients on the tunnels, and their replies.

use std::sync::Arc;

use podssh_ssh::warm::upstream::Kind;
use podssh_ssh::EXIT_FAILURE;
use serde_json::{Map, Value};

use super::{Asked, Tunnels};
use crate::exitmap::sysexits::{EX_TEMPFAIL, EX_USAGE};
use crate::mux::engine::exec::refusal;
use crate::mux::engine::pool::word;
use crate::mux::frame::{self, Why};
use crate::mux::Spec;

/// `row` as the reply to who added it: the exit code and the words, where it
/// is not up.
fn not_up(row: &Value) -> Option<(i32, Why)> {
    if row["up"] == true {
        return None;
    }
    let text = |name: &str| row[name].as_str().map(str::to_string);
    let why = text("last_error").unwrap_or_else(|| "the machine has not answered yet".into());
    let refused = row["state"] == "refused" && row["reason_code"] != "port_held";
    let kind = word(if refused { Kind::Refused } else { Kind::Retry });
    let line = format!("-{} {} is kept and not up yet: {why}", row["kind"].as_str()?, row["spec"].as_str()?);
    let code = text("reason_code").unwrap_or_else(|| "machine_silent".into());
    Some((EX_TEMPFAIL, Why::new(line, &code, kind)))
}

/// `forward add` and `rm` of a client: the reply. A `-L` or `-D` that cannot
/// listen is refused with 255, as a master refuses `-O forward`. A `-R` is
/// kept, as a tunnel is: its port can be held only for a moment.
pub(in crate::mux::engine) async fn forward(tunnels: &Arc<Tunnels>, add: bool, spec: &Spec) -> Vec<u8> {
    if matches!(spec, Spec::Remote(_)) || !add {
        return tunnel(tunnels, add, spec).await;
    }
    if let Err(why) = tunnels.hub.pool.gate.check_async().await {
        return refusal(why);
    }
    match tunnels.open(spec).await {
        Ok(()) => frame::ok(Map::new()),
        Err(line) => frame::failed(EXIT_FAILURE, &line),
    }
}

/// `tunnel-add` and `tunnel-remove`: the reply, with the tunnel's row.
pub(in crate::mux::engine) async fn tunnel(tunnels: &Arc<Tunnels>, add: bool, spec: &Spec) -> Vec<u8> {
    if let Err(why) = Asked::read(spec) {
        return frame::failed(EX_USAGE, &why);
    }
    if !add {
        return match tunnels.remove(spec).await {
            Ok(free) => frame::ok(Map::from_iter([("free".to_string(), free.into())])),
            Err(why) => frame::failed(EXIT_FAILURE, &why),
        };
    }
    if let Err(why) = tunnels.hub.pool.gate.check_async().await {
        return refusal(why);
    }
    match tunnels.add(spec).await {
        Ok(row) => match not_up(&row) {
            None => frame::ok(Map::from_iter([("tunnel".to_string(), row)])),
            Some((code, why)) => frame::refused(code, &why),
        },
        Err(why) => frame::failed(EX_USAGE, &why),
    }
}

/// `tunnels`: the row of each.
pub(in crate::mux::engine) fn rows(tunnels: &Tunnels) -> Vec<u8> {
    frame::ok(Map::from_iter([("tunnels".to_string(), tunnels.rows().into())]))
}
