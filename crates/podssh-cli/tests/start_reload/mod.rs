//! `podssh serve reload NAME` while the pair's road of serve NAME waits
//! between two rounds, as another node holds its pair (T-1377, T-1076): the
//! new pair is taken at once, and no line says that the road has ended.

use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::throughput_harness::lines_of;
use crate::{failed_once, store_an_unknown_pair, update_support, wait, words, Lab};

#[test]
fn a_reload_gives_a_held_pair_s_road_its_new_pair_at_once() {
    let Some(mut lab) = Lab::new("held-reload", true) else { return };
    lab.open_the_gate();
    let pair = lab.command(&words(&["relay", "pair", "next", "--relay-host", &lab.relay])).output().unwrap();
    assert!(pair.status.success(), "{}", String::from_utf8_lossy(&pair.stderr));
    let target = format!("127.0.0.1:{}", lab.s.port);
    let mut holder = lab.command(&words(&["node", "lab", &target, "--ephemeral-key"])).spawn().unwrap();
    let holder_lines = lines_of(&mut holder);
    lab.s.keep(holder);
    wait(&holder_lines, "online: ");

    let keys = lab.s.home.join("authorized_keys");
    std::fs::copy(lab.s.home.join("host_key.pub"), &keys).unwrap();
    let mut serve = lab.command(&words(&["serve", "lab", "--derp", "--derp-server", &lab.server]));
    serve.arg("--authorized-keys").arg(&keys).arg("--key").arg(&lab.key).arg("--allow").arg(&lab.allow);
    let mut serve = serve.spawn().unwrap();
    let lines = lines_of(&mut serve);
    lab.s.keep(serve);
    wait(&lines, "online at the DERP server");
    // The first conflict's window is over: the road waits 30 s at least.
    std::thread::sleep(podssh_relay::reverse::FIRST_CONFLICT + Duration::from_secs(3));
    lab.status("pair", failed_once);

    let dirs = [lab.s.home.join("cache").join("podssh")];
    let next = podssh_relay::pair::load_from(&dirs, "next").unwrap().expect("the second pair");
    podssh_relay::pair::store_in_first(&dirs, "lab", &next).unwrap();
    let at = Instant::now();
    let reload = lab.command(&words(&["serve", "reload", "lab"])).stdout(Stdio::null()).output().unwrap();
    assert!(reload.status.success(), "{}", String::from_utf8_lossy(&reload.stderr));
    let seen = wait(&lines, "online: the relay takes this pair's sessions");
    assert!(at.elapsed() < Duration::from_secs(15), "{:?}", at.elapsed());
    assert!(seen.iter().any(|line| line.contains("the pair's road cycled")), "{seen:#?}");
}

/// A relay that refuses for load is left alone for a minute or two; a reload
/// that gives the road a pair of another relay does not wait for that.
#[test]
fn a_reload_ends_the_rest_from_a_relay_that_is_overloaded() {
    let Some(mut lab) = Lab::new("busy-reload", true) else { return };
    lab.open_the_gate();
    let dirs = [lab.s.home.join("cache").join("podssh")];
    let good = podssh_relay::pair::load_from(&dirs, "lab").unwrap().expect("the good pair");
    let busy_home = lab.s.home.join("busy");
    podssh_relay::cache::private_dir(&busy_home).unwrap();
    let busy = lab.s.runtime.block_on(update_support::Server::start(&busy_home));
    let roots = [std::fs::read_to_string(&lab.ca).unwrap(), std::fs::read_to_string(&busy.ca_file).unwrap()];
    std::fs::write(&lab.ca, roots.join("\n")).unwrap();
    let name = store_an_unknown_pair(&lab.s, &busy.addr.to_string());
    let path = format!("/v1/node/{name}");
    busy.route(&path, update_support::Answer::Status(429));

    let keys = lab.s.home.join("authorized_keys");
    std::fs::copy(lab.s.home.join("host_key.pub"), &keys).unwrap();
    let mut serve = lab.command(&words(&["serve", "lab", "--derp", "--derp-server", &lab.server]));
    serve.arg("--authorized-keys").arg(&keys).arg("--key").arg(&lab.key).arg("--allow").arg(&lab.allow);
    let mut serve = serve.spawn().unwrap();
    let lines = lines_of(&mut serve);
    lab.s.keep(serve);
    wait(&lines, "online at the DERP server");
    lab.status("pair", |road| road["last_failure"].as_str().is_some_and(|why| why.contains("HTTP 429")));

    podssh_relay::pair::store_in_first(&dirs, "lab", &good).unwrap();
    let at = Instant::now();
    let reload = lab.command(&words(&["serve", "reload", "lab"])).stdout(Stdio::null()).output().unwrap();
    assert!(reload.status.success(), "{}", String::from_utf8_lossy(&reload.stderr));
    wait(&lines, "online: the relay takes this pair's sessions");
    assert!(at.elapsed() < Duration::from_secs(15), "{:?}", at.elapsed());
}
