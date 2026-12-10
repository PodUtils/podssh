//! The road of a session that a relay host opened, for `-v` (T-1252): the
//! manual says that `-v` names the road of each session. `pod-relay` names
//! cleartext, HTTP/2 and QUIC; where it names none, TLS chose HTTP/1.1 or the
//! host was not offered HTTP/2, and the session is the upgrade of HTTP/1.1.

/// `road` as `Opened::road` gave it, or the upgrade of HTTP/1.1 where it
/// gave nothing.
pub(super) fn of(road: String) -> String {
    if road.is_empty() {
        ", over the upgrade of HTTP/1.1".to_string()
    } else {
        road
    }
}

#[cfg(test)]
mod tests {
    use super::of;

    /// One rule: a road that `pod-relay` named stays as it said it; none is
    /// the upgrade of HTTP/1.1.
    #[test]
    fn a_session_with_no_named_road_is_the_upgrade_of_http_1_1() {
        for (given, said) in [
            ("", ", over the upgrade of HTTP/1.1"),
            (" in cleartext", " in cleartext"),
            (", over HTTP/2 on a connection that it shares", ", over HTTP/2 on a connection that it shares"),
        ] {
            assert_eq!(of(given.to_string()), said, "{given:?}");
        }
    }
}
