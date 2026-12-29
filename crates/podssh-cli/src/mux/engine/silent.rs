//! What a client hears while the connection of its command answers nothing.

use std::time::Duration;

use tokio::time::Instant;

use super::link::Conn;
use super::pool::WarmConn;

/// A connection with work is asked every 3 s: with no byte for this long it
/// does not answer.
const SILENT: Duration = Duration::from_secs(5);

/// How long `conn` answers nothing, with work on it.
pub(super) fn silence(conn: &WarmConn) -> Option<Duration> {
    Some(conn.last_heard().elapsed()).filter(|quiet| *quiet > SILENT)
}

/// What who waits on `conn` hears beside its silence: its road is away, and
/// how long its session is kept.
pub(super) fn kept(conn: &WarmConn) -> Option<String> {
    let away = conn.away().filter(|away| away.lost.is_some())?;
    let left = away.until.map(|until| until.saturating_duration_since(Instant::now()).as_secs());
    let left = left.map_or_else(String::new, |left| format!(", {left} s more at most"));
    Some(format!("its road is away, and its session waits for a new one{left}"))
}
