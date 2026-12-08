//! A request-target in the absolute form (T-1146): `GET https://host/path`,
//! which RFC 9112 (section 3.2.2) asks each server to take. hyper's own
//! client of HTTP/1.1 sends it, and the fork of tailscale-rs measures DERP's
//! latency with it (`/derp/latency-check`); Go's derper takes it, and the
//! role answered it 404, so a node never named its home region. The role
//! routes on the origin form: the path and the query, with the URI's
//! authority as `Host`, as the RFC asks of a server that gets both.

use podssh_ws::http::request::Request;

/// `head` in the origin form, where its target is absolute (`http://` or
/// `https://`, of either case); any other target stays as it came.
pub fn to_origin_form(head: &mut Request) {
    let target = &head.target;
    let scheme =
        ["https://", "http://"].into_iter().find(|s| target.get(..s.len()).is_some_and(|t| t.eq_ignore_ascii_case(s)));
    let Some(scheme) = scheme else { return };
    let rest = &target[scheme.len()..];
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(cut);
    let origin = match tail.chars().next() {
        Some('/') => tail.to_string(),
        Some(_) => format!("/{tail}"),
        None => "/".to_string(),
    };
    // An authority with a user is no host of the role's: the target stays,
    // and no route takes it.
    if authority.is_empty() || authority.contains('@') {
        return;
    }
    let authority = authority.to_string();
    head.target = origin;
    head.headers.retain(|(name, _)| name != "host");
    head.headers.push(("host".to_string(), authority));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(target: &str, host: Option<&str>) -> Request {
        let headers = host.map(|h| vec![("host".to_string(), h.to_string())]).unwrap_or_default();
        Request { method: "GET".into(), target: target.into(), minor: 1, headers }
    }

    #[test]
    fn an_absolute_target_is_routed_by_its_path_and_its_authority() {
        let table = [
            (
                "https://mw.ts.relay.test/derp/latency-check",
                Some("other"),
                "/derp/latency-check",
                Some("mw.ts.relay.test"),
            ),
            ("HTTP://relay.test:8080/generate_204?x=1", None, "/generate_204?x=1", Some("relay.test:8080")),
            ("https://relay.test", Some("relay.test"), "/", Some("relay.test")),
            ("https://relay.test?q", None, "/?q", Some("relay.test")),
            ("https://[::1]:443/health", None, "/health", Some("[::1]:443")),
            ("/derp/latency-check", Some("relay.test"), "/derp/latency-check", Some("relay.test")),
            ("https://u@relay.test/x", Some("relay.test"), "https://u@relay.test/x", Some("relay.test")),
            ("https:///x", Some("relay.test"), "https:///x", Some("relay.test")),
            ("*", Some("relay.test"), "*", Some("relay.test")),
        ];
        for (target, host, want, want_host) in table {
            let mut asked = head(target, host);
            to_origin_form(&mut asked);
            assert_eq!((asked.target.as_str(), asked.header("host")), (want, want_host), "{target}");
            assert!(asked.headers.iter().filter(|(n, _)| n == "host").count() <= 1, "{target}");
        }
    }
}
