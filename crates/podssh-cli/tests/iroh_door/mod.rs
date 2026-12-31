//! The iroh road's node while its sessions are open (T-1319): a key taken
//! off `--iroh-allow` loses its session, with the end-to-end channel and with
//! `--no-e2e`, where the road alone knows the key; the session of another key
//! goes on, and a file that is gone for a while ends neither.

use std::process::Stdio;

use podssh_relay::identity::file::{self, Place};
use podssh_relay::session::OsEntropy;

use crate::open_cat::Open;
use crate::{command, line_with, lines_of, run, scratch, ssh_harness, wait_for, Node};

#[test]
fn a_key_taken_off_the_allowlist_loses_its_open_session_over_the_iroh_road() {
    let home = scratch("door");
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let relay = runtime.block_on(pod_iroh::test_relay::spawn(&home)).expect("a relay on the loopback");
    let text = |name: &str| home.join(name).to_string_lossy().into_owned();
    let (rc, _, err) = run(&home, &["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &text("host_key")]);
    assert_eq!(rc, 0, "{err}");
    let target = format!("127.0.0.1:{}", runtime.block_on(ssh_harness::start(&home.join("host_key"))));
    let (cert, url) = (relay.cert.to_string_lossy().into_owned(), relay.url.to_string());
    let keys = [text("off.key"), text("on.key")];
    let print = keys.each_ref().map(|path| {
        let key = file::load(&Place::File(path.into()), &mut OsEntropy).expect("a key");
        key.identity.public().fingerprint()
    });
    let (both, one) = (format!("{}\n{}\n", print[0], print[1]), format!("{}\n", print[1]));
    let put = |list: &str| {
        podssh_relay::cache::replace_private(&home.join("allow"), list.as_bytes(), 0o600, false).unwrap();
    };
    for bare in [false, true] {
        put(&both);
        let (allow, node_key) = (text("allow"), text("node.key"));
        let mut args = vec!["node", "lab", &target, "--iroh", "--iroh-relay", &url, "--ca-file", &cert];
        args.extend(["--iroh-allow", &allow, "--iroh-key", &node_key]);
        args.extend(bare.then_some("--no-e2e"));
        let mut child = command(&home, &args).stdin(Stdio::null()).stderr(Stdio::piped()).spawn().expect("the node");
        let lines = lines_of(&mut child);
        let _node = Node(child);
        let started = wait_for(&lines, "ticket iroh:");
        let line = line_with(&started, "ticket iroh:");
        let far = format!("tester@{}", line[line.find("iroh:").unwrap()..].trim());
        let known = format!("UserKnownHostsFile={}", text("known_hosts"));
        let ssh = |key: &str, word: &str| {
            let mut args = vec!["ssh", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new", "-o", &known];
            args.extend(["--ca-file", &cert, "--iroh-relay", &url, "--iroh-key", key]);
            args.extend(bare.then_some("--no-e2e"));
            args.extend([far.as_str(), word]);
            command(&home, &args)
        };
        let (mut off, mut on) = (Open::new(&mut ssh(&keys[0], "cat")), Open::new(&mut ssh(&keys[1], "cat")));
        std::fs::remove_file(home.join("allow")).unwrap();
        wait_for(&lines, "the open sessions go on by the last good one");
        let new = ssh(&keys[1], "greet").stdin(Stdio::null()).output().unwrap();
        assert!(!new.status.success(), "a new session came in with no list to read, --no-e2e {bare}");
        assert!(off.echoes() && on.echoes(), "a file that is gone ended a session, --no-e2e {bare}");
        put(&both);
        wait_for(&lines, "is read again");
        put(&one);
        assert_ne!(off.ended().0, 0);
        let words = if bare { "ended the open sessions of the client key" } else { "the door lets its key in no more" };
        let said = wait_for(&lines, words);
        assert!(!said.iter().any(|line| line.contains(" connected")), "a line of no connection: {said:#?}");
        assert!(on.echoes(), "a key that is on the list lost its session, --no-e2e {bare}");
        let again = ssh(&keys[0], "greet").stdin(Stdio::null()).output().unwrap();
        assert!(!again.status.success(), "the key came in again, --no-e2e {bare}");
    }
    drop(relay);
}
