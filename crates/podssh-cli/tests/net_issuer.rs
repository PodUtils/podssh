//! A credential of a member that the net's owner removed, at a node of that
//! net, through the real commands on the stand-in relay: a grant that the
//! member signed before its removal, a bearer that its old key signs after
//! it, each for itself and for a third person; and a grant and a bearer that
//! a member still in the net, or the node's own key, signs for the removed
//! one. Then the same after the node took its own binary again (SIGUSR2) and
//! after a new start of it; and the member taken back. Last the node itself
//! is removed, started again, and taken back by a client's newer document.
//! The doors of the other roads are `net_issuer_doors.rs`.
#![cfg(unix)]

mod ssh_harness;
mod throughput_harness;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use podssh_relay::grant::{self, Mint};
use podssh_relay::identity::Identity;
use throughput_harness::{command_in, lines_of, wait_for, Cell, Session};

fn ran(cmd: &mut Command) -> (i32, String, String) {
    let out = cmd.stdin(Stdio::null()).output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| w.to_string()).collect()
}

fn key_hex(seed: u8) -> String {
    Identity::from_seed(&[seed; 32]).public().hex()
}

/// A grant for `holder` of the node `NODE`, signed by `issuer`, in a file.
fn grant_file(dir: &Path, name: &str, issuer: u8, holder: u8) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let principals = vec![grant::principal(&Identity::from_seed(&[NODE; 32]).public(), None)];
    let once: &[(&str, &[u8])] = &[(grant::ONCE, &[])];
    let cert = Mint {
        nonce: rand::random(),
        key: Identity::from_seed(&[holder; 32]).public(),
        serial: rand::random(),
        key_id: name,
        principals: &principals,
        valid_after: now,
        valid_before: now + 3600,
        critical: once,
    }
    .sign(&Identity::from_seed(&[issuer; 32]));
    let path = dir.join(format!("{name}-cert.pub"));
    std::fs::write(&path, format!("{}\n", cert.to_line(name))).unwrap();
    path.display().to_string()
}

const NODE: u8 = 0x21;
const A: u8 = 0x31;
const B: u8 = 0x41;
/// A third person, never in the net.
const C: u8 = 0x51;

#[test]
fn a_removed_member_s_credentials_at_a_node_of_the_net() {
    let session = Session::start("net-issuer");
    let cell = match Cell::fake_relay_mode(&session, "normal", "the stand-in relay") {
        Ok(cell) => cell,
        // The step mux of the gate has Python, and asks for this test there.
        Err((_, why)) => {
            assert!(std::env::var_os("PODSSH_TEST_SSHD").is_none_or(|need| need != "need"), "did not run: {why}");
            let line = format!("{}:{} DID NOT RUN: {why}\n", file!(), line!());
            let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
            return;
        }
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (relay, ca) = (at("--relay-host"), at("--ca-file"));
    let pins = words(&["--relay-addr", "relay-a.test=127.0.0.1"]);
    let dir = session.home.join("private");
    podssh_relay::cache::private_dir(&dir).unwrap();
    let key_file = |name: &str, seed: u8| {
        let path = dir.join(name);
        let hex: String = [seed; 32].iter().map(|b| format!("{b:02x}")).collect();
        podssh_relay::cache::create_private(&path, format!("{hex}\n").as_bytes()).unwrap();
        path.display().to_string()
    };
    let node_key = key_file("node.key", NODE);
    let (a_key, b_key, c_key) = (key_file("a.key", A), key_file("b.key", B), key_file("c.key", C));
    let (owner_doc, node_doc, old_doc) = (dir.join("owner.doc"), dir.join("node.doc"), dir.join("old.doc"));
    let owner = dir.join("owner").display().to_string();
    let (rc, _, err) =
        ran(&mut command_in(&session.home, &words(&["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &owner])));
    assert_eq!(rc, 0, "{err}");
    let net = |doc: &PathBuf, args: &[&str]| {
        let (rc, _, err) = ran(command_in(&session.home, &words(args)).env("PODSSH_NET", doc));
        assert_eq!(rc, 0, "{args:?}: {err}");
        err
    };
    let give = |to: &PathBuf, name: &str| {
        let copy = dir.join(name);
        std::fs::copy(&owner_doc, &copy).unwrap();
        net(to, &["net", "take", &copy.display().to_string()]);
    };
    net(&owner_doc, &["net", "init", "home", "--owner-key", &owner]);
    for (name, seed) in [("lab", NODE), ("a", A), ("b", B)] {
        net(&owner_doc, &["net", "add", name, &key_hex(seed), "--owner-key", &owner]);
    }
    give(&node_doc, "with-b.1");
    give(&old_doc, "with-b.2");
    let end = |doc: &Path, args: &[String]| {
        let mut cmd = session.stand_in(&args[..1], &ca);
        cmd.args(&pins).args(&args[1..]).env("PODSSH_NET", doc);
        cmd
    };
    let (rc, _, err) = ran(&mut end(&node_doc, &words(&["relay", "pair", "lab", "--relay-host", &relay])));
    assert_eq!(rc, 0, "podssh relay pair: {err}");
    let target = format!("127.0.0.1:{}", session.port);
    let start = |more: &[&str]| {
        let args = [&["node", "lab", &target, "--key", &node_key][..], more].concat();
        let mut node = end(&node_doc, &words(&args)).stdin(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
        let pid = node.id();
        let lines = lines_of(&mut node);
        session.keep(node);
        wait_for(&lines, "online").expect("the node is online");
        (pid, lines)
    };
    let (pid, lines) = start(&[]);
    // The node's process and lines, of the one that runs now.
    let (pid, lines) = (std::cell::Cell::new(pid), std::cell::RefCell::new(lines));
    let again = |more: &[&str]| {
        let rc = Command::new("kill").arg(pid.get().to_string()).status().unwrap();
        assert!(rc.success());
        // Its lines end with the process.
        while lines.borrow().recv_timeout(Duration::from_secs(30)).is_ok() {}
        let (new, said) = start(more);
        pid.set(new);
        *lines.borrow_mut() = said;
    };
    let ssh_with = |doc: &Path, key: &str, more: &[&str]| {
        let mut args = words(&["ssh"]);
        args.extend(session.common());
        args.extend(words(&["--client-key", key]));
        args.extend(words(more));
        args.extend(words(&["tester@lab", "greet"]));
        let (rc, out, err) = ran(&mut end(doc, &args));
        let mut node = Vec::new();
        if rc != 0 {
            // The node says why before it answers: its line may still be on the way.
            node.push(wait_for(&lines.borrow(), "refused").unwrap_or_else(|none| none));
        }
        node.extend(lines.borrow().try_iter());
        (rc == 0 && out == ssh_harness::GREETING, format!("rc {rc}\n client: {err}\n node: {}", node.join("\n  ")))
    };
    let ssh = |key: &str, more: &[&str]| ssh_with(&old_doc, key, more);
    let mut wrong = Vec::new();
    let mut check = |what: &str, want: bool, (came, said): (bool, String)| {
        eprintln!("== {what}: {}\n {said}", if came { "accepted" } else { "refused" });
        if came != want {
            wrong.push(format!("{what}: came in {came}"));
        }
    };
    // Controls while b is a member: its grant and its bearer let c in.
    let g = grant_file(&dir, "control-b-for-c", B, C);
    check("before: c with b's grant", true, ssh(&c_key, &["--grant", &g]));
    check("before: c with b's bearer", true, ssh(&c_key, &["--bearer", &b_key]));
    check("before: c with nothing", false, ssh(&c_key, &[]));
    // Signed before the removal, not used yet.
    let early: Vec<(String, String)> = (0..3)
        .map(|n| (grant_file(&dir, &format!("early-b-b{n}"), B, B), grant_file(&dir, &format!("early-b-c{n}"), B, C)))
        .collect();
    // For b, before its removal, by a member that stays and by the node's own key.
    let stayed: Vec<(String, String)> = (0..3)
        .map(|n| {
            (grant_file(&dir, &format!("early-a-b{n}"), A, B), grant_file(&dir, &format!("early-node-b{n}"), NODE, B))
        })
        .collect();
    net(&owner_doc, &["net", "rm", "b", "--owner-key", &owner]);
    give(&node_doc, "without-b");
    for (n, when) in ["after rm", "after rm and SIGUSR2", "after rm and a new start"].iter().enumerate() {
        if n == 1 {
            let rc = Command::new("kill").args(["-USR2", &pid.get().to_string()]).status().unwrap();
            assert!(rc.success());
            let over = wait_for(&lines.borrow(), "hands its sessions over").expect("the node takes its binary again");
            let online = wait_for(&lines.borrow(), "online").expect("the node is online again");
            eprintln!("== {over}\n== {online}");
        }
        if n == 2 {
            again(&[]);
        }
        let what = |text: &str| format!("{when}: {text}");
        check(&what("b with nothing"), false, ssh(&b_key, &[]));
        check(&what("b with its own early grant"), false, ssh(&b_key, &["--grant", &early[n].0]));
        check(&what("c with b's early grant"), false, ssh(&c_key, &["--grant", &early[n].1]));
        let late = grant_file(&dir, &format!("late-b-b{n}"), B, B);
        check(&what("b with its own late grant"), false, ssh(&b_key, &["--grant", &late]));
        let late = grant_file(&dir, &format!("late-b-c{n}"), B, C);
        check(&what("c with b's late grant"), false, ssh(&c_key, &["--grant", &late]));
        check(&what("b with its own bearer"), false, ssh(&b_key, &["--bearer", &b_key]));
        check(&what("c with b's bearer"), false, ssh(&c_key, &["--bearer", &b_key]));
        check(&what("b with a's early grant"), false, ssh(&b_key, &["--grant", &stayed[n].0]));
        check(&what("b with the node's own early grant"), false, ssh(&b_key, &["--grant", &stayed[n].1]));
        // Of a member still in the net, for the removed one.
        let of_a = grant_file(&dir, &format!("a-for-b{n}"), A, B);
        let (came, said) = ssh(&b_key, &["--grant", &of_a]);
        assert!(said.contains("its owner removed this key in serial 5"), "the node's line: {said}");
        assert!(!said.split("node:").next().unwrap().contains("removed"), "the client hears no more: {said}");
        check(&what("b with a's grant"), false, (came, said));
        check(&what("b with a's bearer"), false, ssh(&b_key, &["--bearer", &a_key]));
        // The control: the same credentials of a member that stayed.
        let of_a = grant_file(&dir, &format!("a-for-c{n}"), A, C);
        check(&what("CONTROL c with a's grant"), true, ssh(&c_key, &["--grant", &of_a]));
        check(&what("CONTROL c with a's bearer"), true, ssh(&c_key, &["--bearer", &a_key]));
    }
    // A line of the node's own --allow stands, and the node says whom it let in.
    let allow = dir.join("allow");
    let line = Identity::from_seed(&[B; 32]).public().openssh();
    podssh_relay::cache::create_private(&allow, format!("{line}\n").as_bytes()).unwrap();
    again(&["--allow", &allow.display().to_string()]);
    let (came, said) = ssh(&b_key, &[]);
    assert!(said.contains("(serial 5), and a line of this node's --allow lets it in"), "the node's line: {said}");
    check("--allow b: b with nothing", true, (came, said));
    check("--allow b: c with nothing", false, ssh(&c_key, &[]));
    // Taken back: its key alone, and with what the others sign for it.
    net(&owner_doc, &["net", "add", "b", &key_hex(B), "--owner-key", &owner]);
    give(&node_doc, "with-b.3");
    check("taken back: b with nothing", true, ssh(&b_key, &[]));
    let of_a = grant_file(&dir, "back-a-b", A, B);
    check("taken back: b with a's grant", true, ssh(&b_key, &["--grant", &of_a]));
    let of_b = grant_file(&dir, "back-b-c", B, C);
    check("taken back: c with b's grant", true, ssh(&c_key, &["--grant", &of_b]));
    // The node itself removed: each client here holds the pair's token.
    net(&owner_doc, &["net", "rm", "lab", "--owner-key", &owner]);
    give(&node_doc, "without-lab");
    again(&[]);
    let (came, said) = ssh(&a_key, &[]);
    assert!(said.contains("removed this node's key in serial 7"), "the node's line: {said}");
    check("lab removed: a with nothing", false, (came, said));
    check("lab removed: c with nothing", false, ssh(&c_key, &[]));
    let of_a = grant_file(&dir, "no-lab-a-c", A, C);
    check("lab removed: c with a's grant", false, ssh(&c_key, &["--grant", &of_a]));
    again(&["--allow", &allow.display().to_string()]);
    // A client that comes in takes the node's document, so b has one of its own.
    let b_doc = dir.join("b.doc");
    std::fs::copy(&old_doc, &b_doc).unwrap();
    check("lab removed, --allow b: b with nothing", true, ssh_with(&b_doc, &b_key, &[]));
    check("lab removed, --allow b: a with nothing", false, ssh(&a_key, &[]));
    // Taken back: a client with the newer document brings it, and is in.
    again(&[]);
    net(&owner_doc, &["net", "add", "lab", &key_hex(NODE), "--owner-key", &owner]);
    let a_doc = dir.join("a.doc");
    give(&a_doc, "with-lab");
    let (came, said) = ssh_with(&a_doc, &a_key, &[]);
    assert!(said.contains("home's serial 8 from"), "the node takes a's document: {said}");
    check("lab taken back: a with the newer document", true, (came, said));
    check("lab taken back: b with the older one", true, ssh(&b_key, &[]));
    check("lab taken back: c with nothing", false, ssh(&c_key, &[]));
    assert!(wrong.is_empty(), "{wrong:#?}");
}
