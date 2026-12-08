use super::*;

#[test]
fn the_target_and_options_of_a_connect_path_are_read() {
    let a = asked("/connect/github.com/22").unwrap();
    assert_eq!((a.host.as_str(), a.port, a.lazy, a.family), ("github.com", 22, false, None));
    let b = asked("/connect/2001:db8::1/22?family=6&dial=lazy&precheck=9999").unwrap();
    assert_eq!((b.host.as_str(), b.family, b.lazy, b.precheck), ("2001:db8::1", Some(6), true, PRECHECK_CAP));
    assert_eq!(asked("/connect/[::1]/443").unwrap().host, "::1");
    assert_eq!(asked("/connect/h/22?precheck=soon").unwrap().precheck, Duration::ZERO);
    // T-1136: digits and dots that are no IPv4 address of four parts are a bad target.
    for bad in [
        "/connect/h",
        "/connect//22",
        "/connect/h/0",
        "/connect/h/x",
        "/health",
        "/connect/a/b/22",
        "/connect/127.1/22",
        "/connect/1.2.3.4.5/22",
        "/connect/999.1.1.1/22",
    ] {
        assert!(asked(bad).is_none(), "{bad}");
    }
    assert_eq!(asked("/connect/127.0.0.1/22").unwrap().host, "127.0.0.1");
    // T-1140: one segment, `[v6]:PORT` or `HOST:PORT`.
    let one = asked("/connect/[2606:4700:4700::1111]:22").unwrap();
    assert_eq!((one.host.as_str(), one.port), ("2606:4700:4700::1111", 22));
    let named = asked("/connect/github.com:22?dial=lazy").unwrap();
    assert_eq!((named.host.as_str(), named.port, named.lazy), ("github.com", 22, true));
    for bad in ["/connect/2606:4700::1111", "/connect/[::1]", "/connect/github.com"] {
        assert!(asked(bad).is_none(), "{bad}");
    }
    assert_eq!(oversize(), "frame larger than 262144 bytes");
}

#[test]
fn a_half_closed_session_ends_in_the_contracts_words() {
    let idle = super::super::Limits::default().half_closed;
    assert_eq!(half_closed(idle), "client half-closed, target idle for 15s");
}
