//! A net that cannot be read, from end to end (T-1412): `podssh operator`
//! to a node at the other end of a program's stdio, so that no relay and no
//! network is needed. The node lets nobody in and TARGET is not reached; a
//! client takes no key by a first sight; each says the file. Unix, whose
//! `env` gives each end its own variables.

#![cfg(unix)]

mod pair_harness;

use std::io::{Read, Write};
use std::net::TcpListener;

use pair_harness::{podssh, scratch};

const BIN: &str = env!("CARGO_BIN_EXE_podssh");

/// The port of a TARGET that answers one line.
fn target() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let _ = stream.write_all(b"reached\n");
            let _ = stream.shutdown(std::net::Shutdown::Write);
            let _ = stream.read(&mut [0; 64]);
        }
    });
    port
}

#[test]
fn a_net_that_cannot_be_read_lets_nobody_in_and_vouches_for_no_key() {
    let home = scratch("door");
    let gone = home.join("gone.doc").display().to_string();
    let port = target();
    // The node with its own word of the net; none has the word of the client.
    let node = |net: &str| format!("exec:env {net} '{BIN}' node --carrier stdio box 127.0.0.1:{port}");
    let run = |net: &str, set: &[(&str, &str)]| podssh(&home, &["operator", "--carrier", &node(net), "box"], set);
    let (unset, named) = ("-u PODSSH_NET", format!("PODSSH_NET={gone}"));

    // The client first: a key that it never saw is not pinned by a guess.
    let (code, out, err) = run(unset, &[("PODSSH_NET", &gone)]);
    assert!(code == 77 && out.is_empty(), "{code}: {out}{err}");
    assert!(err.contains("cannot say whose key") && err.contains(&gone) && err.contains("--node-key"), "{err}");
    assert!(!err.contains("pinned at its first sight"), "{err}");

    // The node: with no net it has the door of its road, and with one that
    // cannot be read it has none.
    let (code, out, err) = run(unset, &[]);
    assert!(code == 0 && out == "reached\n", "{code}: {out}{err}");
    for net in [named.as_str(), "PODSSH_NET=some/doc"] {
        let (code, out, err) = run(net, &[]);
        assert!(code == 77 && out.is_empty(), "{net}: {code}: {out}{err}");
        assert!(err.contains("so it lets nobody in") && err.contains("PODSSH_NET"), "{net}: {err}");
    }
}

/// A document of the net `home` that ended, or that leaves the node out,
/// does not shut the node's owner out: a member that connects brings the
/// newer document, and comes in by it.
#[test]
fn a_member_with_the_newer_document_opens_a_door_that_an_old_one_shut() {
    let home = scratch("door-newer");
    let at = |name: &str| home.join(name).display().to_string();
    let port = target();
    let (rc, _, err) = podssh(&home, &["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &at("owner")], &[]);
    assert_eq!(rc, 0, "{err}");
    let public = std::fs::read_to_string(home.join("owner.pub")).unwrap();
    let public = public.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    let key = |name: &str, seed: u8| {
        let file = home.join(name);
        std::fs::write(&file, format!("{}\n", format!("{seed:02x}").repeat(32))).unwrap();
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        podssh_relay::identity::Identity::from_seed(&[seed; 32]).public().hex()
    };
    let (box_key, me) = (key("box.key", 0x41), key("me.key", 0x42));
    let document = |name: &str, serial: u8, expires: u64, members: &[(&str, &str)]| {
        let members: Vec<String> =
            members.iter().map(|(n, k)| format!("{{\"name\":\"{n}\",\"key\":\"{k}\",\"roles\":[\"node\"]}}")).collect();
        let text = format!(
            "{{\"podssh-net\":1,\"name\":\"home\",\"serial\":{serial},\"issued\":1793577600,\"expires\":{expires},\
             \"owner\":\"{public}\",\"members\":[{}]}}\n",
            members.join(",")
        );
        std::fs::write(home.join("unsigned"), &text).unwrap();
        let signed = ["keygen", "-Y", "sign", "-f", &at("owner"), "-n", "podssh-net", &at("unsigned")];
        let (rc, _, err) = podssh(&home, &signed, &[]);
        assert_eq!(rc, 0, "{err}");
        let signature = std::fs::read_to_string(home.join("unsigned.sig")).unwrap();
        std::fs::remove_file(home.join("unsigned.sig")).unwrap();
        std::fs::write(home.join(name), text + &signature).unwrap();
        std::fs::set_permissions(home.join(name), std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    };
    let both = [("box", box_key.as_str()), ("me", me.as_str())];
    document("newer.doc", 9, 4_102_444_800, &both);
    let flags = format!("--key '{}'", at("box.key"));
    let net = format!("PODSSH_NET={}", at("node.doc"));
    let carrier = format!("exec:env {net} '{BIN}' node --carrier stdio box 127.0.0.1:{port} {flags}");
    let run = |mine: &str| {
        let args = ["operator", "--carrier", &carrier, "--client-key", &at("me.key"), "box"];
        podssh(&home, &args, &[("PODSSH_NET", mine)])
    };
    document("node.doc", 2, 1_793_577_601, &both);
    let (code, out, err) = run(&at("newer.doc"));
    assert!(code == 0 && out == "reached\n", "a net that ended: {code}: {out}{err}");
    assert!(err.contains("so it lets nobody in") && err.contains("home's serial 9 from"), "{err}");
    // The same client with no newer document stays out.
    document("node.doc", 2, 1_793_577_601, &both);
    std::fs::copy(home.join("node.doc"), home.join("same.doc")).unwrap();
    let (code, out, err) = run(&at("same.doc"));
    assert!(code == 77 && out.is_empty(), "{code}: {out}{err}");
}
