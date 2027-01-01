//! What a node says as it starts (T-1377): `starting ...` at once, `serving
//! ...` and `ready:` with the first road that stands, and never `serving` where
//! none does. `podssh status` says of each road what the lines say.

use crate::throughput_harness::lines_of;
use crate::{code, wait, Lab};

/// The place of the one line of `seen` that the node starts with `word`.
fn at(seen: &[String], word: &str) -> usize {
    let start = format!("podssh node: lab: {word}");
    let found: Vec<usize> = (0..seen.len()).filter(|i| seen[*i].starts_with(&start)).collect();
    assert_eq!(found.len(), 1, "{word}: {seen:#?}");
    found[0]
}

/// The pair's road stands at once, and the DERP server never says a word.
#[test]
fn serving_comes_with_the_first_road_while_another_never_stands() {
    let Some(lab) = Lab::new("first-road", true) else { return };
    let mut node = lab.node(&[]).spawn().unwrap();
    let lines = lines_of(&mut node);
    lab.s.keep(node);
    let mut seen = wait(&lines, "online: the relay takes this pair's sessions");
    let order =
        ["starting 127.0.0.1:", "key ", "serving 127.0.0.1:", "ready: ", "online: "].map(|word| at(&seen, word));
    assert!(order.is_sorted() && order[0] == 0, "{order:?}: {seen:#?}");
    for word in ["starting", "serving"] {
        let line = &seen[at(&seen, word)];
        assert!(line.contains(" over the DERP road and the pair's road through "), "{line}");
    }
    assert!(seen[order[2]].contains(" until Ctrl-C"), "{}", seen[order[2]]);
    assert!(seen[order[3]].contains("derp connecting (") && seen[order[3]].ends_with(", pair online"), "{seen:#?}");

    // The file of the roads says the same, now and after the first failure.
    lab.status("pair", |road| road["state"] == "online" && road["last_failure"].is_null());
    assert_eq!(lab.status("derp", |_| true)["state"], "connecting");
    seen = wait(&lines, "derp does not stand yet: ");
    let (_, why) = seen.last().unwrap().split_once("derp does not stand yet: ").unwrap();
    let derp = lab.status("derp", |road| road["last_failure"].is_string());
    let last = derp["last_failure"].as_str().unwrap();
    assert!(derp["state"] == "connecting" && !last.is_empty() && why.starts_with(last), "{derp} against {why}");
}

/// The line `serving` comes before the ticket, as in v1.1.0-beta.5: a script
/// waits for the one and then reads the other.
#[test]
fn a_ticket_comes_after_the_word_serving() {
    let Some(mut lab) = Lab::new("ticket-order", false) else { return };
    lab.open_the_gate();
    let mut node = lab.node(&[]).spawn().unwrap();
    let lines = lines_of(&mut node);
    lab.s.keep(node);
    let seen = wait(&lines, "online at the DERP server");
    let order = ["starting ", "serving ", "ticket derp:", "ready: ", "online at "].map(|word| at(&seen, word));
    assert!(order.is_sorted(), "{order:?}: {seen:#?}");
}

#[test]
fn a_start_with_no_road_says_starting_and_never_serving() {
    let Some(lab) = Lab::new("no-road", false) else { return };
    let mut node = lab.node(&[]).spawn().unwrap();
    let lines = lines_of(&mut node);
    assert_eq!(code(&mut node), Some(69));
    let seen = wait(&lines, "no road came online: ");
    assert_eq!(at(&seen, "starting 127.0.0.1:"), 0);
    assert!(!seen.iter().any(|line| line.contains("serving") || line.contains("ready: ")), "{seen:#?}");
}
