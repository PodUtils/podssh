//! The door of a node of the DERP road while its sessions are open (T-1319).
//! A member whose key the net's owner removed loses its open session, and
//! gets no new one, while the session of another member goes on; so does a
//! key that the owner of the node takes off `--allow`, and a guest whose
//! grant's serial goes into the file of `--revoked`. A list that is gone or
//! damaged ends no session and lets nobody new in, and the next good one
//! counts. An upgrade in place keeps each session at the same door.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use crate::derp_net::{key_file, key_hex, node_hex, ssh_as, Owner, NODE_SEED};
use crate::derp_resume::Gate;
use crate::open_cat::Open;
use crate::ssh_harness::GREETING;
use crate::{command, run, ticket_in, wait_for, Lab, Node};

/// `podssh ssh` through `servers` as the end of `key`, whose net is `doc`.
fn as_end(lab: &Lab, servers: &str, key: &str, doc: &Path, words: &[&str]) -> Command {
    let mut cmd = lab.ssh(&[&["--derp-server", servers], words].concat());
    // The last --client-key counts, so each end has its own.
    let args: Vec<std::ffi::OsString> = cmd.get_args().map(|arg| arg.to_os_string()).collect();
    let swapped = args.iter().map(|arg| if *arg == *lab.client_key { key.into() } else { arg.clone() });
    let words: Vec<String> = swapped.map(|arg| arg.to_string_lossy().into_owned()).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    cmd = command(&lab.client_home, &words);
    cmd.env("PODSSH_NET", doc);
    cmd
}

/// The net home with the node lab and two members, at each end.
struct Members {
    lab: Lab,
    owner: Owner,
    node_doc: PathBuf,
    client_doc: PathBuf,
    keys: [String; 2],
    ticket: String,
    #[cfg_attr(not(unix), allow(dead_code))]
    node: Node,
    lines: Receiver<String>,
    servers: String,
}

fn members(tag: &str) -> Members {
    let lab = Lab::new(tag);
    let servers = lab.servers();
    members_at(lab, servers)
}

/// [`members`] whose ends know the DERP servers `servers` alone.
fn members_at(lab: Lab, servers: String) -> Members {
    let owner = Owner::new(&lab.node_home.parent().unwrap().join("owner"));
    key_file(&lab.node_home.join("node.key"), NODE_SEED);
    let second = lab.client_home.join("second.key").to_string_lossy().into_owned();
    let keys = [lab.client_key.clone(), second];
    owner.says(&["init", "home"]);
    owner.says(&["add", "lab", node_hex().as_str()]);
    owner.says(&["add", "gone", key_hex(&keys[0]).as_str()]);
    owner.says(&["add", "stays", key_hex(&keys[1]).as_str()]);
    let (node_doc, client_doc) = (lab.node_home.join("net.doc"), lab.client_home.join("net.doc"));
    owner.give(&lab.node_home, &node_doc, "first");
    let (node, lines, started) = lab.node_with(&[], Some(&node_doc), &["--derp", "--derp-server", &servers]);
    let ticket = ticket_in(&started, "ticket derp:");
    owner.says(&["add", "lab", node_hex().as_str(), "--derp-ticket", ticket.as_str()]);
    owner.give(&lab.client_home, &client_doc, "with-ticket");
    owner.give(&lab.node_home, &node_doc, "with-ticket-too");
    Members { lab, owner, node_doc, client_doc, keys, ticket, node, lines, servers }
}

impl Members {
    fn open(&self, who: usize) -> Open {
        let words = ["tester@lab", "cat"];
        Open::new(&mut as_end(&self.lab, &self.servers, &self.keys[who], &self.client_doc, &words))
    }

    /// Whether a new session of `who` comes in, and its words.
    fn comes_in(&self, who: usize) -> (bool, String) {
        let (rc, out, err) = ssh_as(&self.lab, &self.keys[who], &self.client_doc, &["tester@lab", "greet"]);
        (rc == 0 && out == GREETING, err)
    }

    /// [`Members::comes_in`] of a member that has no document of the net, which
    /// would put the node's right.
    fn comes_in_without(&self, who: usize) -> (bool, String) {
        let far = format!("tester@{}", self.ticket);
        let (rc, out, err) = ssh_as(&self.lab, &self.keys[who], Path::new("no"), &[&far, "greet"]);
        (rc == 0 && out == GREETING, err)
    }
}

#[test]
fn a_removed_member_loses_its_open_session_and_the_other_goes_on() {
    let net = members("door-rm");
    let (mut gone, mut stays) = (net.open(0), net.open(1));
    net.owner.says(&["rm", "gone"]);
    net.owner.give(&net.lab.node_home, &net.node_doc, "without");
    let taken = Instant::now();
    let (code, said) = gone.ended();
    eprintln!("the session ended {:?} after the take: {code}: {said}", taken.elapsed());
    assert_ne!(code, 0, "{said}");
    assert!(!said.contains("removed"), "the client learns more than a refusal tells: {said}");
    let line = wait_for(&net.lines, "the door lets its key in no more").pop().unwrap();
    assert!(line.contains("its owner removed this key in serial"), "{line}");
    assert!(stays.echoes(), "the session of another member ended: {}", stays.said());
    let (in_, err) = net.comes_in(0);
    assert!(!in_ && err.contains("refused this client's key"), "{err}");
    assert!(net.comes_in(1).0);
}

/// The member is cut off from the node while the owner removes it: its client
/// comes back to resume, and gets the end; that of the other member goes on.
#[test]
fn a_removed_member_that_was_cut_off_resumes_nothing() {
    let lab = Lab::new("door-resume");
    let gate = lab.runtime.block_on(Gate::start(lab.a.port));
    let net = members_at(lab, format!("127.0.0.1:{}", gate.port));
    gate.node_in.store(true, Ordering::SeqCst);
    let (mut gone, mut stays) = (net.open(0), net.open(1));
    gate.shut();
    net.owner.says(&["rm", "gone"]);
    net.owner.give(&net.lab.node_home, &net.node_doc, "without");
    wait_for(&net.lines, "the door lets its key in no more");
    gate.open();
    assert_ne!(gone.ended().0, 0);
    assert!(stays.echoes(), "the other member did not resume: {}", stays.said());
}

#[test]
fn a_list_that_is_gone_or_damaged_ends_no_session_and_the_next_good_one_counts() {
    let net = members("door-fault");
    let (mut gone, mut stays) = (net.open(0), net.open(1));
    let good = std::fs::read(&net.node_doc).unwrap();
    for fault in ["gone", "damaged"] {
        match fault {
            "gone" => std::fs::remove_file(&net.node_doc).unwrap(),
            _ => std::fs::write(&net.node_doc, &good[..good.len() / 2]).unwrap(),
        }
        wait_for(&net.lines, "the open sessions go on by the last good one");
        let (in_, err) = net.comes_in_without(1);
        assert!(!in_ && err.contains("refused this client's key"), "{fault}: {err}");
        assert!(gone.echoes() && stays.echoes(), "{fault}: a session ended");
        podssh_relay::cache::replace_private(&net.node_doc, &good, 0o600, false).unwrap();
        wait_for(&net.lines, "is read again");
        assert!(net.comes_in(1).0, "{fault}: the list is good again");
    }
    net.owner.says(&["rm", "gone"]);
    net.owner.give(&net.lab.node_home, &net.node_doc, "without");
    assert_ne!(gone.ended().0, 0);
    assert!(stays.echoes());
}

/// A key of `--allow`, a guest whose serial is revoked, and the guest and
/// the key that stay.
#[test]
fn a_key_taken_off_the_allowlist_and_a_revoked_serial_end_their_sessions() {
    let lab = Lab::new("door-allow");
    key_file(&lab.node_home.join("node.key"), NODE_SEED);
    let key = |name: &str| lab.client_home.join(name).to_string_lossy().into_owned();
    let keys = ["off", "on", "revoked", "guest"].map(key);
    let hex = keys.each_ref().map(|path| key_hex(path));
    std::fs::write(&lab.allow, format!("{}\n{}\n", hex[0], hex[1])).unwrap();
    let revoked = lab.node_home.join("revoked");
    std::fs::write(&revoked, "# none\n").unwrap();
    #[cfg(unix)]
    for path in [&lab.allow, &revoked] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let (allow, revoked_text) = (lab.allow.to_string_lossy().into_owned(), revoked.to_string_lossy().into_owned());
    let door = ["--allow", allow.as_str(), "--revoked", revoked_text.as_str()];
    let servers = lab.servers();
    let (_node, lines, started) = lab.node_with(&door, None, &["--derp", "--derp-server", &servers]);
    let ticket = ticket_in(&started, "ticket derp:");
    let node_key = lab.node_home.join("node.key").to_string_lossy().into_owned();
    // The serial of the grant that the node signs for the key `to`.
    let grant = |to: &str, name: &str| {
        let args = ["node", "lab", "--grant-to", to, "--key", node_key.as_str()];
        let (rc, out, err) = run(&mut command(&lab.node_home, &args));
        assert_eq!(rc, 0, "{err}");
        let file = lab.client_home.join(name);
        std::fs::write(&file, out).unwrap();
        let serial = err.split("serial ").nth(1).unwrap().split(',').next().unwrap().to_string();
        (file.to_string_lossy().into_owned(), serial)
    };
    let ((bad, serial), (good, _)) = (grant(&hex[2], "bad.grant"), grant(&hex[3], "good.grant"));
    let far = format!("tester@{ticket}");
    let no_net = Path::new("no");
    let open = |key: &str, more: &[&str]| {
        Open::new(&mut as_end(&lab, &servers, key, no_net, &[more, &[far.as_str(), "cat"]].concat()))
    };
    let (mut off, mut on) = (open(&keys[0], &[]), open(&keys[1], &[]));
    let (mut revoked_one, mut guest) = (open(&keys[2], &["--grant", &bad]), open(&keys[3], &["--grant", &good]));
    // A file that a full disk or an editor left empty is no list: the change
    // of the other one asks each session, and ends the one that it names.
    std::fs::write(&lab.allow, "").unwrap();
    let line = wait_for(&lines, "the open sessions go on by the last good one").pop().unwrap();
    assert!(line.contains("it is empty (a line with # alone lets nobody in)"), "{line}");
    std::fs::write(&revoked, format!("{serial}\n")).unwrap();
    assert_ne!(revoked_one.ended().0, 0);
    let line = wait_for(&lines, "is revoked").pop().unwrap();
    assert!(line.contains(&format!("serial {serial}")), "{line}");
    assert!(off.echoes() && on.echoes() && guest.echoes(), "a session ended with the revoked one");
    std::fs::write(&lab.allow, format!("{}\n{}\n", hex[0], hex[1])).unwrap();
    wait_for(&lines, "is read again");
    std::fs::write(&lab.allow, format!("{}\n", hex[1])).unwrap();
    assert_ne!(off.ended().0, 0);
    assert!(on.echoes(), "a key that is on the list lost its session");
    assert!(guest.echoes(), "a guest lost its session by a change of the allowlist");
}

/// The sessions go on in the binary after, at the same door.
#[cfg(unix)]
#[test]
fn a_removal_after_an_upgrade_in_place_ends_the_session_that_moved() {
    let net = members("door-upgrade");
    let (mut gone, mut stays) = (net.open(0), net.open(1));
    crate::upgrade_support::ask(net.node.0.id());
    let took = wait_for(&net.lines, "sessions over from").pop().unwrap();
    assert!(took.contains("took 2 of 2"), "{took}");
    assert!(gone.echoes() && stays.echoes(), "a session ended with the upgrade");
    net.owner.says(&["rm", "gone"]);
    net.owner.give(&net.lab.node_home, &net.node_doc, "without");
    assert_ne!(gone.ended().0, 0);
    let line = wait_for(&net.lines, "the door lets its key in no more").pop().unwrap();
    assert!(line.contains("its owner removed this key in serial"), "{line}");
    assert!(stays.echoes());
    let (rc, _, err) = crate::derp_net::net(&net.lab.node_home, &net.node_doc, &["net", "ls"]);
    assert_eq!(rc, 0, "{err}");
}
