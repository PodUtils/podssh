//! The settings that podssh gives the resolver (T-1161): a host with no
//! working resolver reaches the pin, the hosts file and the cache without
//! waiting for a resolver's deadline.

use std::path::PathBuf;
use std::time::Duration;

use pod_dns::{Resolver, Settings, Source};
use tokio::time::Instant;

use super::*;

/// One rule: each bound that a dead resolver can cost is set, and the hosts
/// file is read before the system's resolver.
#[test]
fn a_dead_resolver_costs_no_more_than_its_bounds() {
    let s = settings(Vec::new());
    assert_eq!(s.system, Some(SYSTEM_WITHIN), "the system resolver is bounded");
    assert!(s.step.is_some_and(|step| step <= Duration::from_secs(1)), "one bound for all of DNS over HTTPS");
    assert!(s.hosts.is_some() || !cfg!(unix), "the hosts file is given on Unix");
    assert!(s.memory, "the cache is on");
    assert!(
        Source::ORDER.iter().position(|x| *x == Source::Pin) < Source::ORDER.iter().position(|x| *x == Source::System)
    );
    assert!(
        Source::ORDER.iter().position(|x| *x == Source::Hosts)
            < Source::ORDER.iter().position(|x| *x == Source::System)
    );
}

/// A name of a hosts file resolves with no resolver asked, and a file with a
/// line that is not UTF-8 still gives its other lines.
#[tokio::test]
async fn a_name_in_the_hosts_file_resolves_first() {
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "podssh-hosts-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("hosts");
    let mut text = b"\xff\xfe not a line of text\n".to_vec();
    text.extend_from_slice(b"192.0.2.9 relay.hosts-test.invalid # a comment\n");
    std::fs::write(&file, text).unwrap();
    let resolver = Resolver::new(Settings { hosts: Some(file), ..settings(Vec::new()) });
    let deadline = Instant::now() + Duration::from_secs(5);
    let found = resolver.find("relay.hosts-test.invalid", 443, deadline, None).await.unwrap();
    assert_eq!(found.source, Source::Hosts);
    assert_eq!(found.addrs[0].ip().to_string(), "192.0.2.9");
    std::fs::remove_dir_all(&dir).ok();
}
