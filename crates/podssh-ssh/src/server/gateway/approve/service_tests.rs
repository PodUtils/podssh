use std::time::Duration;

use serde_json::{json, Value};

use super::*;
use crate::keygen::{generate, KeyKind};
use crate::server::gateway::approve::testkit::Script;
use crate::server::gateway::approve::Lane;

const PENDING: &str = r#"{"decision": "pending", "request": "r_1", "code": "ABCD-EFGH",
                          "url": "https://gw.example.org/a/ABCD-EFGH", "expires": 4000000000}"#;

/// The login's body holds what the contract names: the target or null, the
/// user, the lane, the key as `TYPE BASE64` with no comment or null, and
/// the client's address and version.
#[test]
fn a_login_body_holds_the_contract_s_fields() {
    let key = generate(KeyKind::Ed25519, "agent@box").unwrap().public_key().clone();
    let arrival = Arrival {
        lane: Lane::Ws,
        target: Some("eph-a".into()),
        client: Some("::ffff:203.0.113.7".parse().unwrap()),
        version: Some("SSH-2.0-OpenSSH_10.3".into()),
    };
    let body: Value = serde_json::from_str(&login_body(Some("eph-a"), "root", &arrival, Some(&key))).unwrap();
    let mut bare = key.clone();
    bare.set_comment("");
    let want = json!({"target": "eph-a", "user": "root", "lane": "ws", "key": bare.to_openssh().unwrap(),
                      "client": {"ip": "203.0.113.7", "version": "SSH-2.0-OpenSSH_10.3"}});
    assert_eq!(body, want);
    assert!(!body["key"].as_str().unwrap().contains("agent@box"));
    let direct = Arrival { lane: Lane::Direct, target: None, client: None, version: None };
    let body: Value = serde_json::from_str(&login_body(None, "x", &direct, None)).unwrap();
    assert_eq!(
        body,
        json!({"target": null, "user": "x", "lane": "direct", "key": null,
                            "client": {"ip": null, "version": null}})
    );
}

/// A wait asks again while the request is pending, each call held at most
/// 25 s and no longer than the time left; it ends at a decision, at the end
/// of the hold, or after three failures in a row; a status other than 200
/// refuses at once.
#[tokio::test(start_paused = true)]
async fn a_wait_asks_until_a_decision_the_hold_or_three_failures() {
    let until = Instant::now() + Duration::from_secs(60);
    let denied = r#"{"decision": "denied", "why": "not today"}"#;
    let script = Script::new(vec![Ok((200, PENDING)), Err("reset"), Ok((200, PENDING)), Ok((200, denied))]);
    let waited = wait(script.as_ref(), "r_1", &|| until).await;
    assert_eq!(waited, Ok(Waited::Decided(Decision::Denied("not today".into()))));
    let calls = script.calls();
    assert_eq!(calls.len(), 4);
    assert!(calls.iter().all(|c| c.method == "GET" && c.body.is_none()));
    assert_eq!(calls[0].path, "wait/r_1?timeout=25");

    let failing = Script::new(vec![Err("one"), Err("two"), Err("three"), Ok((200, PENDING))]);
    let far = Instant::now() + Duration::from_secs(600);
    assert_eq!(wait(failing.as_ref(), "r_1", &|| far).await, Err("three".into()));
    assert_eq!(failing.calls().len(), 3);

    let refused = Script::new(vec![Ok((503, "busy")), Ok((200, PENDING))]);
    let waited = wait(refused.as_ref(), "r_1", &|| far).await;
    assert_eq!(waited, Ok(Waited::Decided(Decision::Unknown("the approval service answered HTTP 503".into()))));

    // A service that answers pending at once: one call a second, and the
    // hold's end ends the wait.
    let soon = Instant::now() + Duration::from_secs(3);
    let eager = Script::new(vec![Ok((200, PENDING)); 10]);
    assert_eq!(wait(eager.as_ref(), "r_1", &|| soon).await, Ok(Waited::Held));
    let calls = eager.calls();
    assert!((3..=4).contains(&calls.len()), "{calls:?}");
    assert_eq!(calls[0].path, "wait/r_1?timeout=3", "no longer than the time left");
}

/// The words of a pending request, with a key and with none, and of each
/// refusal.
#[test]
fn the_client_is_shown_the_url_the_code_and_the_hold() {
    let Ok(Decision::Pending(pending)) = Decision::read(200, PENDING.as_bytes(), 0) else { panic!() };
    let lines = message("eph-ssh", &pending, Some("SHA256:abc"), Some("eph-12021017-ab12"), Duration::from_secs(30));
    assert_eq!(
        lines,
        [
            "eph-ssh: approval needed for key SHA256:abc on eph-12021017-ab12.",
            "eph-ssh: the operator opens https://gw.example.org/a/ABCD-EFGH (code ABCD-EFGH).",
            "eph-ssh: waiting up to 30 s; if this ends first, run the same command again once approved.",
        ]
    );
    let keyless = message("eph-ssh", &pending, None, None, Duration::from_secs(600));
    assert_eq!(
        keyless[0],
        "eph-ssh: approval needed for this connection (no key) on the machine that the operator picks."
    );
    assert_eq!(keyless[2], "eph-ssh: waiting up to 600 s; an approval holds for this connection alone.");
    let cases = [
        (Refusal::Denied("no".into()), "eph-ssh: denied: no."),
        (Refusal::Denied(String::new()), "eph-ssh: denied."),
        (Refusal::Expired("gone".into()), "eph-ssh: the request expired: gone; run the same command again."),
        (
            Refusal::Held(Duration::from_secs(30)),
            "eph-ssh: no approval within 30 s; run the same command again once approved.",
        ),
        (Refusal::Failed, "eph-ssh: the approval service did not answer; run the same command again."),
    ];
    for (why, line) in cases {
        assert_eq!(refused("eph-ssh", &why), line);
    }
}

/// The service's URL: https:// anywhere, http:// to the loopback alone; no
/// user, query or fragment; a token that is not one printable word refuses,
/// and no line names it.
#[test]
fn the_service_url_and_token_are_checked() {
    let token = || Zeroizing::new("  s3cret-token\n".to_string());
    let https = Https::new("https://gw.example.org/api/gw/", token()).expect("https");
    assert_eq!((https.host.as_str(), https.port, https.base.as_str()), ("gw.example.org", 443, "/api/gw"));
    assert_eq!(https.token.as_str(), "s3cret-token", "trimmed");
    assert_eq!(https.shown(), "https://gw.example.org/...");
    let local = Https::new("http://127.0.0.1:8787/api/gw", token()).expect("http on the loopback");
    assert_eq!(local.host_header(), "127.0.0.1:8787");
    for (url, words) in [
        ("http://gw.example.org/api/gw", "only to an address of the loopback"),
        ("http://10.0.0.1/api/gw", "only to an address of the loopback"),
        ("ftp://gw.example.org/", "https:// URL"),
        ("https://u:p@gw.example.org/", "no user"),
        ("https://gw.example.org/api?x=1", "no user, query"),
        ("https://gw.example.org:0/api", "port 0"),
    ] {
        let why = Https::new(url, token()).err().unwrap_or_else(|| panic!("{url}"));
        assert!(why.contains(words), "{url}: {why}");
    }
    for bad in ["", "two words", "tab\there"] {
        let why = Https::new("https://gw.example.org/api/gw", Zeroizing::new(bad.to_string())).err().unwrap();
        assert!(!why.contains("words") && !why.contains("here"), "the token is never quoted: {why}");
    }
}
