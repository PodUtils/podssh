//! The tests of `reverse`: each end of a node's session writes frames of
//! 8 KiB at most (T-1119).

use std::time::Duration;

use super::*;

/// The node's settings and the operator's limits carry the chunk of a slow
/// link, and a caller's own fields over them keep it, as each runner of
/// podssh builds its settings on [`settings`] and its limits on [`limits`].
#[test]
fn each_end_of_a_node_s_session_writes_frames_of_8_kib() {
    assert_eq!(CHUNK, 8 * 1024);
    assert_eq!(settings().chunk, CHUNK);
    assert_eq!(limits().chunk, CHUNK);
    let rejoined = Settings { rejoin: Duration::from_secs(90), spares: 2, ..settings() };
    assert_eq!(rejoined.chunk, CHUNK);
    let told = OperatorLimits { on_ready: Some(|| {}), node_ends: Some(Duration::from_secs(35)), ..limits() };
    assert_eq!(told.chunk, CHUNK);
    // The rest stays the crate's.
    let (ours, crates) = (limits(), OperatorLimits::default());
    assert_eq!(ours.ready_limit, crates.ready_limit);
    assert_eq!(ours.close_limit, crates.close_limit);
    assert_eq!(settings().open_limit, Settings::default().open_limit);
}
