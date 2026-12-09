//! The line of a relay host whose name does not resolve, said from the kinds
//! of pod-dns and not from its words (T-1120, T-1054): through a real
//! resolver that asks no DNS over HTTPS, so that no test depends on a network.

use std::time::Duration;

use pod_core::Resolve;
use podssh_relay::open::{Failure, OpenError};
use podssh_relay::token::Origin;
use podssh_ws::{ConnectError, DialError};

async fn unresolved(host: &str) -> Failure {
    let resolver = pod_dns::Resolver::new(pod_dns::Settings::default());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let failed = resolver.resolve(host, 443, deadline).await.expect_err("a name that is not there");
    let error = ConnectError::Dial(DialError::resolve(host, failed));
    Failure {
        attempts: vec![podssh_relay::open::Tried::unnoted(host, OpenError::Connect { error, origin: Origin::Minted })],
    }
}

#[tokio::test]
async fn a_relay_host_that_does_not_resolve_is_said_in_plain_clauses() {
    let failure = unresolved("relay.invalid").await;
    let lines = podssh_relay::open::words(&failure, "host:22");
    let first = &lines[0];
    assert!(first.starts_with("could not resolve relay.invalid: the system's resolver "), "{first}");
    let hint = format!("; DNS over HTTPS was not asked; {}", podssh_ws::unresolved::PIN_HINT);
    assert!(first.ends_with(&hint), "the line ends with the hint that names --relay-addr: {first}");
    for raw in ["system resolver:", "DNS over HTTPS: ", "(os error"] {
        assert!(!first.contains(raw), "{raw:?} in {first}");
    }
    // What -v adds: the words that the clause left out, once.
    let more = podssh_relay::open::details(&failure);
    assert_eq!(more.len(), 1, "{more:?}");
    assert!(more[0].contains("DNS over HTTPS: not asked for this name"), "{more:?}");
}

/// Two hosts that fail the same way give one detail.
#[tokio::test]
async fn the_same_detail_of_two_hosts_is_said_once() {
    let mut failure = unresolved("relay.invalid").await;
    let second = unresolved("relay.invalid").await.attempts.remove(0);
    failure.attempts.push(second);
    assert_eq!(podssh_relay::open::details(&failure).len(), 1);
}

/// `--direct`'s line of a name that did not resolve (T-1126): the plain
/// clauses of each source, as the relay's lines have them, never the crate's
/// words, which quoted a description as a name ("the address of the resolver").
#[tokio::test]
async fn the_direct_road_says_a_name_that_did_not_resolve_in_plain_clauses() {
    let host = "nohost.invalid";
    let resolver = pod_dns::Resolver::new(pod_dns::Settings::default());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let failed = resolver.resolve(host, 22, deadline).await.expect_err("a name that is not there");
    let log = podssh_ssh::Log::new(podssh_ssh::LogLevel::Error);
    let line = super::unsaid(&DialError::resolve(host, failed), &log);
    assert!(line.starts_with("could not resolve nohost.invalid: the system's resolver "), "{line}");
    for raw in ["system resolver:", "DNS over HTTPS: ", "the address of the resolver", "(os error"] {
        assert!(!line.contains(raw), "{raw:?} in {line}");
    }
    assert!(line.ends_with(podssh_ws::unresolved::PIN_HINT), "{line}");
}
