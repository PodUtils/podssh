//! The road of a session that a relay host opened, for `-v` (T-1252): the
//! manual says that `-v` names the road of each session. `pod-relay` names
//! cleartext, HTTP/2 and QUIC; where it names none, TLS chose HTTP/1.1 or the
//! host was not offered HTTP/2, and the session is the upgrade of HTTP/1.1.
//!
//! A session of the resumable layer rides links that are dialed apart, each
//! on its own road (T-1253): `-v` names the road of the first link, and again
//! a later link's road only where it differs ([`Said`]).

/// `road` as `Opened::road` or a link's own `road` gave it, or the upgrade of HTTP/1.1 where it
/// gave nothing.
pub(crate) fn of(road: String) -> String {
    if road.is_empty() {
        ", over the upgrade of HTTP/1.1".to_string()
    } else {
        road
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
    use super::{of, Said};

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
        for (road, line) in [
            ("", Some(", over the upgrade of HTTP/1.1")),
            ("", None),
            (", over HTTP/2 (RFC 8441)", Some(", over HTTP/2 (RFC 8441)")),
            (", over the HTTP road (split form)", Some(", over the HTTP road (split form)")),
            (", over the HTTP road (split form)", None),
            ("", Some(", over the upgrade of HTTP/1.1")),
        ] {
            assert_eq!(said.changed(of(road.to_string())).as_deref(), line, "{road:?}");
        }
    }
}
