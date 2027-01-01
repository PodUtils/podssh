//! The record of the last fetch of a net at a URL (`super::remote`):
//! `net-url.json` of the cache, which names the URL by its host alone. The
//! next start reads the copy's age in it, and the last serial that was seen;
//! `podssh status --net` shows it.

use std::path::PathBuf;

use podssh_relay::cache;
use serde_json::{json, Value};

use super::latch::Known;

/// The record's file, in the cache.
pub const RECORD: &str = "net-url.json";

/// The highest serial of `owner`, a fingerprint, that the record in `dirs`
/// has, and its file.
pub(super) fn last_of(dirs: &[PathBuf], owner: &str) -> Option<Known> {
    let record: Value = serde_json::from_str(&cache::load_file_from(dirs, RECORD)?).ok()?;
    if record["owner"].as_str() != Some(owner) {
        return None;
    }
    // A record can lack last_serial.
    let serial = record["serial"].as_u64().max(record["last_serial"].as_u64())?;
    let file = dirs.iter().map(|dir| dir.join(RECORD)).find(|path| path.exists())?;
    Some(Known { serial, sum: None, file })
}

/// The field `url` of `status --net`: the record of the last fetch, with the
/// copy's age, whether it is past its TTL (stale) and past its stale window
/// too (closed); null with no record.
pub fn status_value(now_ms: i64) -> Value {
    let dirs = cache::candidate_dirs();
    match cache::load_file_from(&dirs, RECORD) {
        Some(text) => status_of(&text, now_ms),
        None => Value::Null,
    }
}

/// [`status_value`] of a record's `text`.
pub(crate) fn status_of(text: &str, now_ms: i64) -> Value {
    let Ok(record) = serde_json::from_str::<Value>(text) else { return json!({ "error": "the record does not read" }) };
    let (ttl, stale) = (record["ttl_s"].as_i64().unwrap_or(0), record["stale_s"].as_i64().unwrap_or(0));
    let age = record["fetched_ms"].as_i64().map(|at| (now_ms - at).max(0) / 1000);
    json!({
        "url": record["url"],
        "serial": record["serial"],
        "age_s": age,
        "ttl_s": ttl,
        "stale_s": stale,
        "stale": age.is_none_or(|age| age >= ttl),
        "closed": age.is_none_or(|age| age >= ttl.saturating_add(stale)),
        "error": record["error"],
    })
}
