//! A net that cannot be read, from end to end (T-1412): `podssh operator`
//! to a node at the other end of a program's stdio, so that no relay and no
//! network is needed. The node lets nobody in and TARGET is not reached; a
//! client takes no key by a first sight; each says the file. Unix, whose
//! `env` gives each end its own variables.

#![cfg(unix)]

mod pair_harness;

use std::fs::Permissions;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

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

/// The files of a net and its two members, in a home of the test's.
struct Net {
    home: PathBuf,
    /// The keys of the node `box` and of the client `me`, in hex.
    both: [(&'static str, String); 2],
}

impl Net {
    fn new(tag: &str) -> Net {
        let home = scratch(tag);
        let both = [("box", 0x41u8), ("me", 0x42)].map(|(name, seed)| {
            let file = home.join(format!("{name}.key"));
            std::fs::write(&file, format!("{}\n", format!("{seed:02x}").repeat(32))).unwrap();
            std::fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
            (name, podssh_relay::identity::Identity::from_seed(&[seed; 32]).public().hex())
        });
        let net = Net { home, both };
        for owner in ["owner", "other"] {
            let (rc, _, err) =
                podssh(&net.home, &["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &net.at(owner)], &[]);
            assert_eq!(rc, 0, "{err}");
        }
        net
    }

    fn at(&self, name: &str) -> String {
        self.home.join(name).display().to_string()
    }

    /// The file `name`: a document of `owner` with the two members, of the net
    /// `home`, or `work` in a file of that name.
    fn document(&self, name: &str, owner: &str, serial: u8, expires: u64) {
        let public = std::fs::read_to_string(self.home.join(format!("{owner}.pub"))).unwrap();
        let public = public.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
        let member = |(n, k): &(&str, String)| format!("{{\"name\":\"{n}\",\"key\":\"{k}\",\"roles\":[\"node\"]}}");
        let members: Vec<String> = self.both.iter().map(member).collect();
        let net = if name.starts_with("work") { "work" } else { "home" };
        let text = format!(
            "{{\"podssh-net\":1,\"name\":\"{net}\",\"serial\":{serial},\"issued\":1793577600,\"expires\":{expires},\
             \"owner\":\"{public}\",\"members\":[{}]}}\n",
            members.join(",")
        );
        let (unsigned, signature) = (self.home.join("unsigned"), self.home.join("unsigned.sig"));
        std::fs::write(&unsigned, &text).unwrap();
        let signed = ["keygen", "-Y", "sign", "-f", &self.at(owner), "-n", "podssh-net", &self.at("unsigned")];
        let (rc, _, err) = podssh(&self.home, &signed, &[]);
        assert_eq!(rc, 0, "{err}");
        let whole = text + &std::fs::read_to_string(&signature).unwrap();
        std::fs::remove_file(signature).unwrap();
        std::fs::write(self.home.join(name), whole).unwrap();
        std::fs::set_permissions(self.home.join(name), Permissions::from_mode(0o600)).unwrap();
    }

    /// The client `me` to the node `box`, a new process with `vars`, in front
    /// of `port`; the client reads its net in the file `mine`.
    fn run(&self, vars: &str, port: u16, mine: &str) -> (i32, String, String) {
        let node = format!("node --carrier stdio box 127.0.0.1:{port} --key '{}'", self.at("box.key"));
        let carrier = format!("exec:env {vars} '{BIN}' {node}");
        let args = ["operator", "--carrier", &carrier, "--client-key", &self.at("me.key"), "box"];
        podssh(&self.home, &args, &[("PODSSH_NET", mine)])
    }
}

const LATER: u64 = 4_102_444_800;

/// A document of the net `home` that ended does not shut the node's owner
/// out: a member that connects brings the newer document, and comes in by it.
#[test]
fn a_member_with_the_newer_document_opens_a_door_that_an_old_one_shut() {
    let net = Net::new("door-newer");
    let port = target();
    let node = format!("PODSSH_NET={}", net.at("node.doc"));
    net.document("newer.doc", "owner", 9, LATER);
    net.document("node.doc", "owner", 2, 1_793_577_601);
    let (code, out, err) = net.run(&node, port, &net.at("newer.doc"));
    assert!(code == 0 && out == "reached\n", "a net that ended: {code}: {out}{err}");
    assert!(err.contains("so it lets nobody in") && err.contains("home's serial 9 from"), "{err}");
    // The same client with no newer document stays out.
    net.document("node.doc", "owner", 2, 1_793_577_601);
    std::fs::copy(net.home.join("node.doc"), net.home.join("same.doc")).unwrap();
    let (code, out, err) = net.run(&node, port, &net.at("same.doc"));
    assert!(code == 77 && out.is_empty(), "{code}: {out}{err}");
}

/// A member who holds another net of the same owner leaves the node's own as it
/// is, though the serial of the other is higher, and comes in by it.
#[test]
fn a_member_with_another_net_of_the_owner_leaves_the_node_s_own() {
    let net = Net::new("door-two");
    let port = target();
    net.document("node.doc", "owner", 2, LATER);
    net.document("work.doc", "owner", 9, LATER);
    let held = std::fs::read(net.home.join("node.doc")).unwrap();
    let (code, out, err) = net.run(&format!("PODSSH_NET={}", net.at("node.doc")), port, &net.at("work.doc"));
    assert!(code == 0 && out == "reached\n", "{code}: {out}{err}");
    assert!(err.contains("it is the net work, and this end holds the net home"), "{err}");
    assert_eq!(std::fs::read(net.home.join("node.doc")).unwrap(), held, "the node's own stays");
}

/// The net stays the node's door while its document is missing: whoever
/// reaches its road stays out, and a member with the document, or a later
/// one of its owner, brings it and comes in.
/// The node's owner has no net by the variable.
#[test]
fn a_net_stays_the_door_until_a_member_brings_its_document() {
    let net = Net::new("door-gone");
    let port = target();
    let (unset, doc) = ("-u PODSSH_NET", pair_harness::cache_dir(&net.home).join("net.doc"));
    podssh_relay::cache::private_dir(doc.parent().unwrap()).unwrap();
    for (name, owner, serial) in [("one", "owner", 1), ("two", "owner", 2), ("other", "other", 9)] {
        net.document(&format!("{name}.doc"), owner, serial, LATER);
    }
    // With no net yet, the road is the door.
    let (code, out, err) = net.run(unset, port, "no");
    assert!(code == 0 && out == "reached\n", "{code}: {out}{err}");
    std::fs::copy(net.home.join("two.doc"), &doc).unwrap();
    std::fs::set_permissions(&doc, Permissions::from_mode(0o600)).unwrap();
    let (code, _, err) = net.run(unset, port, "no");
    assert_eq!(code, 0, "a member: {err}");
    std::fs::remove_file(&doc).unwrap();
    for mine in ["no".to_string(), net.at("one.doc"), net.at("other.doc")] {
        let (code, out, err) = net.run(unset, port, &mine);
        assert!(code == 77 && out.is_empty(), "{mine}: {code}: {out}{err}");
        assert!(err.contains("the net home (serial 2) was this node's door"), "{mine}: {err}");
        assert!(!err.contains("connect token may come in") && !doc.exists(), "{mine}: {err}");
    }
    let (code, out, err) = net.run("PODSSH_NET=no", port, "no");
    assert!(code == 0 && out == "reached\n", "{code}: {out}{err}");
    let (code, out, err) = net.run(unset, port, &net.at("two.doc"));
    assert!(code == 0 && out == "reached\n", "{code}: {out}{err}");
    assert!(err.contains("home's serial 2 from") && doc.exists(), "{err}");
    // A damaged one is as one that went.
    std::fs::write(&doc, "half of a docu").unwrap();
    for (mine, want) in [("no".to_string(), 77), (net.at("one.doc"), 77), (net.at("two.doc"), 0), ("no".into(), 0)] {
        let (code, out, err) = net.run(unset, port, &mine);
        assert!(code == want && out.is_empty() == (want != 0), "{mine}: {code}: {out}{err}");
    }
    // The last one counts, or a later one.
    std::fs::write(&doc, std::fs::read(net.home.join("one.doc")).unwrap()).unwrap();
    for (mine, want) in [("no".to_string(), 77), (net.at("one.doc"), 77), (net.at("two.doc"), 0), ("no".into(), 0)] {
        let (code, out, err) = net.run(unset, port, &mine);
        assert!(code == want && out.is_empty() == (want != 0), "{mine}: {code}: {out}{err}");
        assert_eq!(err.contains("its serial 1 is older than 2"), want != 0 || mine != "no", "{mine}: {err}");
    }
}

/// A grant that the node's own key signed lets a guest in while the net's
/// document is in force, and not once it ended; a key of `--allow` comes in
/// all the while. A grant refused so is not spent.
#[test]
fn a_grant_waits_for_a_document_in_force_and_a_key_of_allow_does_not() {
    let net = Net::new("door-grant");
    let port = target();
    let guest = net.at("guest.key");
    std::fs::write(&guest, format!("{}\n", "43".repeat(32))).unwrap();
    std::fs::set_permissions(&guest, Permissions::from_mode(0o600)).unwrap();
    let key = podssh_relay::identity::Identity::from_seed(&[0x43; 32]).public().hex();
    let grant = net.at("guest.grant");
    let mint = ["node", "box", "--key", &net.at("box.key"), "--grant-to", &key];
    let (rc, line, err) = podssh(&net.home, &mint, &[]);
    assert_eq!(rc, 0, "{err}");
    std::fs::write(&grant, line).unwrap();
    let allow = net.at("allow");
    std::fs::write(&allow, format!("{key}\n")).unwrap();
    let run = |flags: &str, more: &[&str]| {
        let node = format!("node --carrier stdio box 127.0.0.1:{port} --key '{}' {flags}", net.at("box.key"));
        let carrier = format!("exec:env PODSSH_NET={} '{BIN}' {node}", net.at("node.doc"));
        let args = [&["operator", "--carrier", &carrier, "--client-key", &guest], more, &["box"]].concat();
        podssh(&net.home, &args, &[("PODSSH_NET", "no")])
    };
    net.document("node.doc", "owner", 2, 1_793_577_601);
    let (code, out, err) = run("", &["--grant", &grant]);
    assert!(code == 77 && out.is_empty(), "{code}: {out}{err}");
    assert!(err.contains("no grant and no bearer lets a key in") && err.contains("podssh net renew"), "{err}");
    let (code, out, err) = run(&format!("--allow '{allow}'"), &[]);
    assert!(code == 0 && out == "reached\n", "{code}: {out}{err}");
    net.document("node.doc", "owner", 3, LATER);
    let (code, out, err) = run("", &["--grant", &grant]);
    assert!(code == 0 && out == "reached\n", "{code}: {out}{err}");
}
