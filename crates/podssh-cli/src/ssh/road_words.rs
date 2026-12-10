//! The road of a session that a relay host opened, for `-v` (T-1252): the
//! manual says that `-v` names the road of each session. `pod-relay` names
//! cleartext, HTTP/2 and QUIC; where it names none, TLS chose HTTP/1.1 or the
//! host was not offered HTTP/2, and the session is the upgrade of HTTP/1.1.
//!
//! A session of the resumable layer rides links that are dialed apart, each
//! on its own road (T-1253): `-v` names the road of the first link, and again
//! a later link's road only where it differs ([`Said`]).

/// `road` as `Opened::road` gave it, or the upgrade of HTTP/1.1 where it
/// gave nothing.
pub(super) fn of(road: String) -> String {
    if road.is_empty() {
        ", over the upgrade of HTTP/1.1".to_string()
    } else {
        road
    }
}

/// The road of a link of the resumable layer, by what `pod-relay` lets the
/// caller see of it: the HTTP road, or a WebSocket. The link of a WebSocket
/// keeps no word of its `Opened::road`, so HTTP/2, QUIC and the upgrade of
/// HTTP/1.1 are not told apart here; [`of`]'s rule would name an unknown
/// road the upgrade of HTTP/1.1, which is not true of a link.
pub(crate) fn of_link(by_road: bool) -> String {
    if by_road {
        ", on the HTTP road".to_string()
    } else {
        ", over a WebSocket".to_string()
    }
}

/// What `-v` said of the road of one session's links.
#[derive(Debug, Default)]
pub(crate) struct Said {
    last: Option<String>,
}

impl Said {
    /// `road` where `-v` says it: at the first link, and at a later link
    /// whose road differs from the last one said; `None` for the same road.
    pub(crate) fn changed(&mut self, road: String) -> Option<String> {
        if self.last.as_deref() == Some(road.as_str()) {
            return None;
        }
        self.last = Some(road.clone());
        Some(road)
    }
}

#[cfg(test)]
mod tests {
    use super::{of, of_link, Said};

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

    /// One rule for the links of a session: the first link's road is said,
    /// a link on the same road says nothing, and a changed road is said
    /// again, also back to one said before.
    #[test]
    fn a_link_s_road_is_said_at_the_first_link_and_at_a_change() {
        let mut said = Said::default();
        for (by_road, line) in [
            (false, Some(", over a WebSocket")),
            (false, None),
            (true, Some(", on the HTTP road")),
            (true, None),
            (false, Some(", over a WebSocket")),
        ] {
            assert_eq!(said.changed(of_link(by_road)).as_deref(), line, "by road: {by_road}");
        }
        let mut first = Said::default();
        assert_eq!(first.changed(of_link(true)).as_deref(), Some(", on the HTTP road"), "a first link on the road");
    }
}
