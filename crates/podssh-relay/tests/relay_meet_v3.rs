//! iroh's relay protocol v3 at podssh's relay role (T-1122), against
//! clients of n0's own code (iroh 1.6's `ClientBuilder`): a v3 client signs
//! its challenge with the URL that it dialed, and the role checks it
//! against the URLs of its names. A role whose names hold the client's URL
//! takes clients of v3 alone, which meet; a role whose names do not hold it
//! refuses the signature; a role with no name (a bare address) offers v2
//! and v1 alone; names that change while the role runs bind the next
//! handshake. Its own binary, apart from `relay_meet.rs`: the names of
//! the role are the process's, and this test changes them step by step.
#![cfg(feature = "iroh-serve")]

mod meet_support;

use iroh_relay::http::ProtocolVersion;
use meet_support::{client, client_from, id, meet, role};
use podssh_relay::serve::meet::{set_iroh_names, IrohNames};
use podssh_relay::serve::Mint;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_v3_client_meets_where_the_role_holds_its_name_and_is_refused_where_it_does_not() {
    let (url, events) = role(Mint::Anyone).await;
    let port = url.port().expect("a port");

    // Names that do not hold the URL that the client dialed: a signature for
    // another relay's URL, as a relay that replays it would send.
    set_iroh_names(IrohNames::new(["relay.invalid".to_string()], [port]));
    let why = client_from(&url, 31, ProtocolVersion::V3).await.expect_err("a signature for another URL");
    assert!(why.contains("signature invalid"), "{why}");
    let said = events.lock().unwrap().clone();
    let failed = said.iter().any(|l| l.starts_with("iroh: a handshake of iroh-relay-v3 failed"));
    assert!(failed, "{said:?}");
    assert!(!said.iter().any(|l| l.ends_with(" is up")), "{said:?}");

    // The role's names hold the client's URL: two clients of v3 alone meet,
    // and one that offers each version is taken at v3 too.
    set_iroh_names(IrohNames::new(["127.0.0.1".to_string()], [port]));
    let mut a = client_from(&url, 32, ProtocolVersion::V3).await.expect("a client of v3");
    let mut b = client_from(&url, 33, ProtocolVersion::V3).await.expect("a client of v3");
    meet(&mut a, &mut b, id(33)).await;
    meet(&mut b, &mut a, id(32)).await;
    let mut c = client(&url, 34).await.expect("a client of each version");
    meet(&mut a, &mut c, id(34)).await;

    // No name: v2 and v1 alone. A client of v3 alone finds no version in
    // common; a client that offers each meets at v2.
    set_iroh_names(IrohNames::default());
    let refused = client_from(&url, 35, ProtocolVersion::V3).await.expect_err("no v3 with no name");
    assert!(!refused.contains("signature invalid"), "a version in common, not a signature: {refused}");
    let mut d = client(&url, 36).await.expect("a client of v2");
    meet(&mut a, &mut d, id(36)).await;

    // The names change while the role runs, as `relay serve` holds them again
    // at each change of its certificate: the next handshake of v3 takes the
    // new name, with no restart.
    set_iroh_names(IrohNames::new(["localhost.invalid".to_string(), "127.0.0.1".into()], [port]));
    let mut e = client_from(&url, 37, ProtocolVersion::V3).await.expect("a client of v3 for the new name");
    meet(&mut a, &mut e, id(37)).await;
}
