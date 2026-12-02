use super::*;
use crate::server::gateway::approve::testkit::{approval, host_key, Script};
use crate::server::gateway::approve::Net;

const NOW: u64 = 1_764_710_000;

fn grant_json(upstream: &str, key: &str, extra: &str) -> String {
    format!(
        r#"{{"decision": "granted", "until": {until}{extra},
            "machine": {{"name": "eph-12021017-ab12", "upstream": "{upstream}",
                         "host_key": "{key}", "principal": "root", "expires": {until}}}}}"#,
        until = NOW + 3600
    )
}

/// Each answer of the contract reads to its decision; each part that does
/// not hold refuses with its words; a status other than 200 is a refusal
/// whatever its body says.
#[test]
fn each_answer_reads_to_its_decision_or_refuses() {
    let key = host_key();
    let Decision::Granted(grant) =
        Decision::read(200, grant_json("100.101.102.103:8022", &key, "").as_bytes(), NOW).expect("a grant")
    else {
        panic!("not a grant")
    };
    assert_eq!(grant.name, "eph-12021017-ab12");
    assert_eq!((grant.host.to_string(), grant.port), ("100.101.102.103".to_string(), 8022));
    assert_eq!(grant.principal, "root");
    assert_eq!(grant.host_key.to_openssh().unwrap(), key);
    assert_eq!(grant.until, Some(NOW + 3600));

    let pending = r#"{"decision": "pending", "request": "r_abc-1", "code": "ABCD-EFGH",
                      "url": "https://gw.example.org/a/ABCD-EFGH", "expires": 1764710600}"#;
    let want = Pending {
        request: "r_abc-1".into(),
        code: "ABCD-EFGH".into(),
        url: "https://gw.example.org/a/ABCD-EFGH".into(),
        expires: Some(1_764_710_600),
    };
    assert_eq!(Decision::read(200, pending.as_bytes(), NOW), Ok(Decision::Pending(want)));

    let refusals: [(u16, &str, Decision); 6] = [
        (200, r#"{"decision": "denied", "why": "no\u001b[2J"}"#, Decision::Denied("no[2J".into())),
        (200, r#"{"decision": "unknown"}"#, Decision::Unknown(String::new())),
        (200, r#"{"decision": "expired", "why": "gone"}"#, Decision::Expired("gone".into())),
        (403, r#"{"decision": "denied", "why": "x"}"#, Decision::Denied("x".into())),
        (
            500,
            &grant_json("100.101.102.103:8022", &key, ""),
            Decision::Unknown("the approval service answered HTTP 500".into()),
        ),
        (502, "<html>bad gateway</html>", Decision::Unknown("the approval service answered HTTP 502".into())),
    ];
    for (status, body, want) in refusals {
        assert_eq!(Decision::read(status, body.as_bytes(), NOW), Ok(want), "{status} {body}");
    }

    let faults: Vec<(String, &str)> = vec![
        ("not json".into(), "not JSON"),
        ("[1]".into(), "not a JSON object"),
        (r#"{"decision": "maybe"}"#.into(), "maybe"),
        (r#"{"why": "x"}"#.into(), "no decision"),
        (grant_json("eph.example:8022", &key, ""), "not an IP address"),
        (grant_json("100.101.102.103:0", &key, ""), "not a TCP port"),
        (grant_json("100.101.102.103:8022", "ssh-ed25519 !!", ""), "host_key"),
        (grant_json("100.101.102.103:8022", &key, "").replace("\"root\"", "\"a,b\""), "principal"),
        (grant_json("100.101.102.103:8022", &key, "").replace("eph-12021017-ab12", "../etc"), "machine's name"),
        (grant_json("100.101.102.103:8022", &key, "").replace(&(NOW + 3600).to_string(), "5"), "ended"),
        (r#"{"decision": "granted"}"#.into(), "no machine"),
        (r#"{"decision": "pending", "request": "r/../x", "code": "A", "url": "https://h/a"}"#.into(), "request id"),
        (r#"{"decision": "pending", "request": "r", "code": "A B", "url": "https://h/a"}"#.into(), "code"),
        (r#"{"decision": "pending", "request": "r", "code": "A", "url": "http://h/a"}"#.into(), "URL"),
        (r#"{"decision": "pending", "request": "r", "code": "A", "url": "https://h/a b"}"#.into(), "URL"),
        (
            r#"{"decision": "pending", "request": "r", "code": "A", "url": "https://h/a", "expires": "soon"}"#.into(),
            "time",
        ),
    ];
    for (body, words) in faults {
        let why = Decision::read(200, body.as_bytes(), NOW).expect_err(&body);
        assert!(why.contains(words), "{body}: {why}");
    }
}

/// A grant's route: the upstream only inside the allowed networks, the
/// pinned key, the principal and the gateway's CA.
#[test]
fn a_grant_routes_only_inside_the_allowed_networks() {
    let mut gateway = approval(Script::new(Vec::new()));
    let key = host_key();
    let read = |upstream: &str| match Decision::read(200, grant_json(upstream, &key, "").as_bytes(), NOW) {
        Ok(Decision::Granted(grant)) => grant,
        other => panic!("{upstream}: {other:?}"),
    };
    let route = read("100.101.102.103:8022").route(&gateway).expect("inside the tailnet");
    assert_eq!((route.host.as_str(), route.port, route.principal.as_str()), ("100.101.102.103", 8022, "root"));
    assert_eq!(route.pattern, "eph-12021017-ab12");
    assert_eq!(route.host_key.to_openssh().unwrap(), key);
    assert!(Arc::ptr_eq(&route.ca, &gateway.ca));
    assert!(route.keys.is_empty() && route.source_address.is_none());
    for outside in ["10.0.0.5:22", "127.0.0.1:8022", "169.254.169.254:80", "[::1]:22", "100.128.0.1:22"] {
        let why = read(outside).route(&gateway).err().unwrap_or_else(|| panic!("{outside} was routed"));
        assert!(why.contains("--gateway-upstream-net (100.64.0.0/10)"), "{why}");
    }
    gateway.nets.push(Net::parse("127.0.0.0/8").unwrap());
    assert!(read("127.0.0.1:8022").route(&gateway).is_ok());
}
