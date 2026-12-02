use super::*;

fn vsock(user: Option<&str>, cid: u32, port: Option<u16>) -> Target {
    Target { user: user.map(str::to_string), guest: Guest::Vsock(cid), port }
}

fn podvm(user: Option<&str>, name: &str, port: Option<u16>) -> Target {
    Target { user: user.map(str::to_string), guest: Guest::Podvm(name.into()), port }
}

/// One table for the grammar of the command line: each form that is a
/// guest, each that is a guest's form with a fault (and the words of the
/// fault), and each text that is no guest at all.
#[test]
fn each_guest_url_is_read_or_refused_by_one_table() {
    let read: &[(&str, Target)] = &[
        ("vsock://3", vsock(None, 3, None)),
        ("vsock://3:22", vsock(None, 3, Some(22))),
        ("vsock://3/", vsock(None, 3, None)),
        ("vsock://root@3:2222", vsock(Some("root"), 3, Some(2222))),
        ("vsock://1:65535", vsock(None, 1, Some(65535))),
        ("vsock://2", vsock(None, 2, None)),
        ("vsock://4294967294", vsock(None, u32::MAX - 1, None)),
        ("podvm://dev", podvm(None, "dev", None)),
        ("podvm://me@dev-1.box_2:2222/", podvm(Some("me"), "dev-1.box_2", Some(2222))),
    ];
    for (text, want) in read {
        assert_eq!(of_url(text), Some(Ok(want.clone())), "{text}");
    }
    let refused: &[(&str, &str)] = &[
        ("vsock://", "no CID"),
        ("vsock://0", "hypervisor"),
        ("vsock://4294967295", "wildcard"),
        ("vsock://4294967296", "is not a CID"),
        ("vsock://+3", "is not a CID"),
        ("vsock://x", "is not a CID"),
        ("vsock://3:0", "is not a port"),
        ("vsock://3:65536", "is not a port"),
        ("vsock://3:+22", "is not a port"),
        ("vsock://3:", "is not a port"),
        ("vsock://@3", "empty user name"),
        ("podvm://", "no box"),
        ("podvm://-x", "is not the name of a box"),
        ("podvm://a/b", "is not the name of a box"),
        ("podvm://a b", "is not the name of a box"),
        ("podvm://a:22:33", "is not a port"),
    ];
    for (text, says) in refused {
        match of_url(text) {
            Some(Err(why)) => assert!(why.contains(says), "{text}: {why}"),
            other => panic!("{text}: {other:?}"),
        }
    }
    // A user before the scheme is the command line's to refuse (T-828).
    for text in ["host", "ssh://host", "user@host:22", "vsock", "vsock:3", "xvsock://3", "root@vsock://3"] {
        assert_eq!(of_url(text), None, "{text}");
    }
}

/// The host on the wire is systemd's spelling, read back the same; a
/// wrong CID or name on the wire is a fault, and any other host is none.
#[test]
fn the_host_on_the_wire_reads_back_as_its_guest() {
    for guest in [Guest::Vsock(1), Guest::Vsock(3), Guest::Vsock(u32::MAX - 1), Guest::Podvm("dev".into())] {
        assert_eq!(Guest::of_host(&guest.host()), Some(Ok(guest.clone())), "{guest:?}");
        assert!(is_guest(&guest.host()));
    }
    assert_eq!(Guest::Vsock(3).host(), "vsock/3");
    assert_eq!(Guest::Podvm("dev".into()).url(), "podvm://dev");
    for host in ["vsock/0", "vsock/", "vsock/x", "podvm/", "podvm/a/b"] {
        assert!(matches!(Guest::of_host(host), Some(Err(_))), "{host}");
    }
    for host in ["example.org", "10.0.0.3", "::1", "vsock", "vsock3", "myvsock/3"] {
        assert_eq!(Guest::of_host(host), None, "{host}");
        assert!(!is_guest(host), "{host}");
    }
}
