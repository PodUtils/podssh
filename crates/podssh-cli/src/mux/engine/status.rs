//! The row of one machine in the status, as the JSON contract names its
//! fields: for `check` and `status` of a mux with no home around it.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use super::link::{Settings, State};

/// A time in RFC 3339, UTC, or `null`.
pub(super) fn time(at: Option<SystemTime>) -> Value {
    json!(at.filter(|at| *at >= UNIX_EPOCH).map(text_of))
}

/// The same for a time that is there.
pub(super) fn text_of(at: SystemTime) -> String {
    let seconds = at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    crate::doctor::clock::format_utc(i64::try_from(seconds).unwrap_or(i64::MAX))
}

/// What the row holds beside the state of the link.
pub(super) struct Facts<'a> {
    pub name: &'a str,
    pub settings: &'a Settings,
    /// The fingerprint of the pinned host key.
    pub host_key: Option<&'a str>,
    /// Sessions in use, and clients that wait.
    pub counts: (usize, usize),
    /// The lock file, and its reason where it is there.
    pub lock: (Option<String>, Option<String>),
}

pub(super) fn row(state: &State, facts: &Facts<'_>) -> Map<String, Value> {
    let seconds = |limit: Duration| limit.as_secs();
    let waits = state.waits.iter().map(|w| {
        json!({"connection": w.connection, "since": time(Some(w.since)), "until": time(w.until), "commands": w.work})
    });
    let row = json!({
        "name": facts.name,
        "state": state.phase.word(),
        "connected": state.connected(),
        "since": time(state.since),
        "silent_since": time(state.silent_since),
        "round_trip_ms": state.round_trip_ms,
        "drops": state.drops,
        "failed_tries": state.failed_tries,
        "waiting_reason": state.waiting_reason,
        "reason_code": state.reason_code,
        "dial_exit_code": state.dial_exit_code,
        "dial_hangs_since": time(state.hangs_since),
        "retry_at": time(state.retry_at),
        "way": if state.way == 0 { "first" } else { "fallback" },
        "way_name": if state.way == 0 { "first".into() } else { format!("fallback {}", state.way) },
        "sessions_open": facts.counts.0,
        "sessions_waiting": facts.counts.1,
        "connections": state.connections,
        "waits_for_road": waits.collect::<Vec<_>>(),
        "silent_limit_s": seconds(facts.settings.silent_limit),
        "idle_limit_s": seconds(facts.settings.idle_limit),
        "valid_until": facts.settings.valid_until.map(crate::mux::given::utc),
        "dial_limit_s": seconds(facts.settings.dial_limit),
        "answer_limit_s": seconds(facts.settings.answer_limit),
        "host_key": facts.host_key,
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "dial_ms": state.dial_ms,
        "login_ms": state.login_ms,
        "retiring": state.retiring,
        "taking_over": false,
        "lock_file": facts.lock.0,
        "locked": facts.lock.1.is_some(),
        "lock_reason": facts.lock.1,
    });
    match row {
        Value::Object(row) => row,
        _ => Map::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each field of the contract is there, also with no value, and a time is
    /// RFC 3339.
    #[test]
    fn a_row_has_each_field_of_the_contract() {
        let settings = Settings::new("box1");
        let facts = Facts { name: "box1", settings: &settings, host_key: None, counts: (2, 1), lock: (None, None) };
        let empty = row(&State::default(), &facts);
        #[rustfmt::skip]
        let fields = [
            "name", "state", "connected", "since", "silent_since", "round_trip_ms", "drops", "failed_tries",
            "waiting_reason", "reason_code", "dial_exit_code", "retry_at", "way", "way_name", "sessions_open",
            "sessions_waiting", "connections", "silent_limit_s", "idle_limit_s", "valid_until", "dial_limit_s", "host_key", "version", "pid",
            "dial_hangs_since", "answer_limit_s", "dial_ms", "login_ms", "retiring", "taking_over", "waits_for_road", "lock_file", "locked", "lock_reason",
        ];
        for field in fields {
            assert!(empty.contains_key(field), "{field}");
        }
        assert_eq!((empty.len(), &empty["since"], &empty["state"]), (fields.len(), &Value::Null, &"connecting".into()));
        let since = Some(UNIX_EPOCH + Duration::from_secs(1_760_000_000));
        let up = row(&State { since, way: 2, ..State::default() }, &facts);
        assert_eq!((&up["since"], &up["way"]), (&"2025-10-09T08:53:20Z".into(), &"fallback".into()));
    }
}
