//! The parts of iroh's relay route that need no client: the version of the
//! protocol, the role's URLs that bind v3, the head that the hook of access
//! reads, and whom the role admits. Two clients of n0's own code meet in
//! `tests/relay_meet.rs`, and at v3 in `tests/relay_meet_v3.rs`.

use podssh_ws::http::request::parse_request;

use super::*;
use crate::identity::Identity;
use crate::serve::keys::List;

fn head(extra: &str) -> Request {
    let text = format!(
        "GET /relay HTTP/1.1\r\nHost: relay.test\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{extra}\r\n"
    );
    parse_request(text.as_bytes()).unwrap()
}

// One table: what the client offers, and the version chosen with a name of
// the role (`bound`) and with none (a bare address, which stays at v2 and v1).
#[test]
fn the_newest_version_that_both_offer_is_chosen_and_v3_only_with_a_name() {
    use ProtocolVersion::{V1, V2, V3};
    let cases: [(&str, Option<ProtocolVersion>, Option<ProtocolVersion>); 9] = [
        // iroh 1.6's client offers each, the newest first.
        ("Sec-WebSocket-Protocol: iroh-relay-v3, iroh-relay-v2, iroh-relay-v1\r\n", Some(V3), Some(V2)),
        ("Sec-WebSocket-Protocol: iroh-relay-v2, iroh-relay-v1\r\n", Some(V2), Some(V2)),
        ("Sec-WebSocket-Protocol: iroh-relay-v1\r\n", Some(V1), Some(V1)),
        ("Sec-WebSocket-Protocol: iroh-relay-v1\r\nSec-WebSocket-Protocol: iroh-relay-v3\r\n", Some(V3), Some(V1)),
        // A client of min_protocol_version V3 offers v3 alone.
        ("Sec-WebSocket-Protocol: iroh-relay-v3\r\n", Some(V3), None),
        ("", None, None),
        ("Sec-WebSocket-Protocol: derp\r\n", None, None),
        ("Sec-WebSocket-Protocol: iroh-relay-v9\r\n", None, None),
        ("Sec-WebSocket-Protocol: iroh-relay-v4, iroh-relay-v2\r\n", Some(V2), Some(V2)),
    ];
    for (offered, with_name, bare) in cases {
        assert_eq!(version_of(&head(offered), true), with_name, "with a name: {offered:?}");
        assert_eq!(version_of(&head(offered), false), bare, "a bare address: {offered:?}");
    }
}

fn urls(names: &Names, sni: Option<&str>, host: Option<&str>) -> Vec<String> {
    names.urls(sni, host).map(|urls| urls.iter().map(str::to_string).collect()).unwrap_or_default()
}

#[test]
fn the_role_s_urls_come_from_its_names_and_a_request_s_name_only_where_it_holds_it() {
    let names = Names::new(["Relay.Example.org.".to_string(), "*.pods.example.org".into()], [8443, 0, 8443]);
    assert_eq!(names.names(), ["relay.example.org", "*.pods.example.org"]);
    let each = urls(&names, None, None);
    for url in [
        "https://relay.example.org/",
        "https://relay.example.org:8443/",
        "http://relay.example.org/",
        "http://relay.example.org:8443/",
    ] {
        assert!(each.contains(&url.to_string()), "{url} in {each:?}");
    }
    assert_eq!(each.len(), 4, "{each:?}");
    // A wildcard is filled by the request's SNI or Host, one label under it.
    let filled = urls(&names, Some("a.pods.example.org"), Some("a.pods.example.org:9000"));
    assert_eq!(filled.first().map(String::as_str), Some("https://a.pods.example.org/"), "{filled:?}");
    assert!(filled.contains(&"https://a.pods.example.org:9000/".to_string()), "{filled:?}");
    // A name that the role does not hold is no URL of its: a relay that
    // forwards a signature for its own name gets no match here.
    for (sni, host) in [
        (Some("evil.example.net"), Some("evil.example.net")),
        (Some("b.a.pods.example.org"), None),
        (Some("pods.example.org"), None),
        (None, Some("*.pods.example.org")),
    ] {
        let got = urls(&names, sni, host);
        assert_eq!(got.len(), 4, "{sni:?} {host:?}: {got:?}");
        assert!(got.iter().all(|url| url.contains("//relay.example.org")), "{sni:?} {host:?}: {got:?}");
    }
    // No name (a bare address, or a wildcard that the request does not
    // fill): no URL, and v3 is not offered.
    assert!(Names::new([], [8443]).urls(Some("relay.example.org"), Some("relay.example.org")).is_none());
    let wild = Names::new(["*.pods.example.org".to_string()], []);
    assert!(wild.urls(None, Some("127.0.0.1:8443")).is_none());
    assert!(wild.urls(Some("x.pods.example.org"), None).is_some());
}

#[test]
fn a_text_that_is_no_name_is_skipped() {
    let given = ["", "relay.test:443", "relay.test/x", "*.org", "*.127.0.0.1", "a*.b.org", "user@relay.test", "[::1]"];
    let names = Names::new(given.iter().map(|g| g.to_string()), []);
    assert_eq!(names.names(), ["[::1]"]);
    assert!(Names::new(["127.0.0.1".to_string()], [4000]).urls(None, None).is_some());
}

#[test]
fn the_hook_reads_the_request_s_path_and_headers() {
    let parts = parts_of(&head("Authorization: Bearer abc\r\n"));
    assert_eq!(parts.method, http::Method::GET);
    assert_eq!(parts.uri.path(), "/relay");
    assert_eq!(parts.headers.get("authorization").and_then(|v| v.to_str().ok()), Some("Bearer abc"));
}

#[test]
fn whom_it_admits_follows_the_mint() {
    let (listed, other) = (Identity::from_seed(&[1; 32]).public(), Identity::from_seed(&[2; 32]).public());
    assert_eq!(admits(&Mint::Anyone, &other), Ok(()));
    let why = admits(&Mint::Nobody, &listed).expect_err("nobody");
    assert!(why.contains("mints for nobody"), "{why}");
    let dir = std::env::temp_dir().join(format!("podssh-meet-iroh-{}", std::process::id()));
    crate::cache::private_dir(&dir).unwrap();
    let path = dir.join("allow");
    std::fs::write(&path, format!("{} the listed key\n", listed.fingerprint())).unwrap();
    let mint = Mint::Keys(List::File(path));
    assert_eq!(admits(&mint, &listed), Ok(()));
    let why = admits(&mint, &other).expect_err("a key off the list");
    assert!(why.contains(&other.fingerprint()), "{why}");
    let _ = std::fs::remove_dir_all(&dir);
}
