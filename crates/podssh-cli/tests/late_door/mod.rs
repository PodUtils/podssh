//! The door of a road that comes up after the node's start (T-1377, T-1319):
//! the lists as they are then, never a copy of the start's. A key that was
//! taken off the allowlist while the road was away stays out, one that was put
//! on it comes in, an open session ends as its key is taken off, and a list
//! that is gone lets nobody new in and ends nothing.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use podssh_relay::identity::file::{self, Place};
use podssh_relay::session::OsEntropy;
#[cfg(feature = "iroh-test")]
use tokio::net::TcpListener;

use crate::open_cat::Open;
use crate::ssh_harness::GREETING;
use crate::throughput_harness::lines_of;
use crate::{failed_once, wait, Lab};

/// The allowlist holds `keys` alone from here on.
fn put(lab: &Lab, keys: &[&PathBuf]) {
    let print = |key: &&PathBuf| {
        let key = file::load(&Place::File(key.to_path_buf()), &mut OsEntropy).unwrap();
        format!("{}\n", key.identity.public().fingerprint())
    };
    let list: String = keys.iter().map(print).collect();
    podssh_relay::cache::replace_private(&lab.allow, list.as_bytes(), 0o600, false).unwrap();
}

/// `ssh KEY WORD` is a login over the late road alone. At the call no list was
/// touched since the start, and the road is away; `open` lets it come.
fn has_the_door_of_now(
    lab: &mut Lab,
    lines: &std::sync::mpsc::Receiver<String>,
    open: impl FnOnce(&mut Lab) -> String,
    ssh: impl Fn(&Lab, &str, &PathBuf, &str) -> Command,
) {
    let (first, second) = (lab.client.clone(), lab.client.with_file_name("second.key"));
    put(lab, &[&second]);
    let far = open(lab);
    let greets = |lab: &Lab, key: &PathBuf| {
        let out = ssh(lab, &far, key, "greet").stdin(Stdio::null()).output().unwrap();
        (out.status.success() && out.stdout == GREETING.as_bytes(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (in_, err) = greets(lab, &first);
    assert!(!in_, "a key taken off the list while the road was away came in: {err}");
    let (in_, err) = greets(lab, &second);
    assert!(in_, "a key put on the list while the road was away stayed out: {err}");

    put(lab, &[&first, &second]);
    let mut off = Open::new(&mut ssh(lab, &far, &second, "cat"));
    let mut on = Open::new(&mut ssh(lab, &far, &first, "cat"));
    std::fs::remove_file(&lab.allow).unwrap();
    wait(lines, "the open sessions go on by the last good one");
    assert!(!greets(lab, &first).0, "a new session came in with no list to read");
    assert!(off.echoes() && on.echoes(), "a list that is gone ended a session");
    put(lab, &[&first, &second]);
    wait(lines, "is read again");
    put(lab, &[&first]);
    assert_ne!(off.ended().0, 0);
    wait(lines, "the door lets its key in no more");
    assert!(on.echoes(), "a key that is on the list lost its session");
    assert!(!greets(lab, &second).0, "the key came in again");
}

#[test]
fn a_derp_road_that_came_late_has_the_door_as_it_is_now() {
    let Some(mut lab) = Lab::new("late-door", true) else { return };
    let mut node = lab.node(&[]).spawn().unwrap();
    let lines = lines_of(&mut node);
    lab.s.keep(node);
    wait(&lines, "ready: ");
    lab.status("derp", failed_once);
    let open = |lab: &mut Lab| {
        lab.open_the_gate();
        wait(&lines, "online at the DERP server");
        format!("tester@{}", lab.ticket)
    };
    has_the_door_of_now(&mut lab, &lines, open, |lab, far, key, word| lab.ssh(key, &[far, word]));
}

/// The same for a later round of the iroh road, whose gate asks for the key
/// before the channel does.
#[cfg(feature = "iroh-test")]
#[test]
fn an_iroh_road_that_came_late_has_the_door_as_it_is_now() {
    let Some(mut lab) = Lab::new("late-iroh-door", true) else { return };
    let relay = lab.s.runtime.block_on(pod_iroh::test_relay::spawn(&lab.s.home)).unwrap();
    let bundle = [std::fs::read_to_string(&lab.ca).unwrap(), std::fs::read_to_string(&relay.cert).unwrap()];
    std::fs::write(&lab.ca, bundle.join("\n")).unwrap();
    let gate = lab.s.runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
    let url = format!("https://localhost:{}", gate.local_addr().unwrap().port());
    let target = format!("127.0.0.1:{}", lab.s.port);
    let mut node = lab.command(&["node", "lab", &target, "--iroh", "--iroh-relay", &url].map(String::from));
    node.arg("--key").arg(&lab.key).arg("--allow").arg(&lab.allow).env("PODSSH_IROH_UDP", "off");
    let mut node = node.spawn().unwrap();
    let lines = lines_of(&mut node);
    lab.s.keep(node);
    wait(&lines, "ready: ");
    lab.status("iroh", failed_once);
    let port = relay.url.port().unwrap();
    let open = |lab: &mut Lab| {
        lab.forward(gate, format!("127.0.0.1:{port}"));
        let seen = wait(&lines, "online at the iroh relay");
        let line = seen.iter().find(|line| line.contains("ticket iroh:")).expect("the ticket before the road's line");
        format!("tester@{}", line[line.find("iroh:").unwrap()..].trim())
    };
    has_the_door_of_now(&mut lab, &lines, open, |lab, far, key, word| {
        let mut args: Vec<String> = ["ssh", "--iroh-relay", &url].map(String::from).to_vec();
        args.extend(lab.s.common());
        let mut cmd = lab.command(&args);
        cmd.env("PODSSH_IROH_UDP", "off").arg("--iroh-key").arg(key).args([far, word]);
        cmd
    });
    drop(relay);
}
