use podssh_ws::http::request;

use super::*;
use crate::serve::{tokens::Tokens, Mint};

fn cfg(mint: Mint) -> Config {
    Config {
        version: "podssh 9.9.9".into(),
        mint,
        tokens: Tokens::new([3; 32]),
        policy: Default::default(),
        egress: Default::default(),
        limits: Default::default(),
        pairs: Default::default(),
        resumes: Default::default(),
        answered: Default::default(),
        brake: Default::default(),
        usage: Default::default(),
        cover: None,
        events: None,
    }
}

fn head(host: &str) -> Request {
    let text = format!("GET /llms-full.txt HTTP/1.1\r\nHost: {host}\r\n\r\n");
    request::parse_request(text.as_bytes()).unwrap()
}

/// The lines of the section whose heading begins with `name`, up to the
/// next heading of its level.
fn section<'a>(doc: &'a str, name: &str) -> Vec<&'a str> {
    let mut lines = doc.lines().skip_while(|l| !l.strip_prefix("## ").is_some_and(|h| h.starts_with(name)));
    let first = lines.next().unwrap_or_else(|| panic!("no section {name:?}: {doc}"));
    std::iter::once(first).chain(lines.take_while(|l| !l.starts_with("## "))).collect()
}

/// T-1125: the role's document names its own host and its own facts, and
/// none of the default relay's deployment; each line that `podssh relay
/// spec` checks stands in its section, with the role's numbers.
#[test]
fn the_document_is_this_deployments_and_keeps_the_checked_lines() {
    let doc = document(&cfg(Mint::Anyone), &head("relay-a.test:8443"));
    assert!(doc.starts_with("# relay-a.test:8443 — WebSocket ⇄ TCP relay\n"), "{doc}");
    assert!(doc.contains("This deployment: **podssh**, a `podssh relay serve` role (podssh 9.9.9)"), "{doc}");
    assert!(doc.contains("https://relay-a.test:8443/v1/mint"), "{doc}");
    for word in ["ajam.dev", "Workers", "Cloudflare", "colo", "VPC", "default**", "Durable", "relay.mjs"] {
        assert!(!doc.contains(word), "the default relay's {word:?} in the role's document: {doc}");
    }
    let exact = section(&doc, "Exact addresses");
    assert!(exact.iter().any(|l| l.contains("/v1/node/<name>")), "{exact:?}");
    assert!(exact.iter().any(|l| l.contains("/v1/connect/<name>")), "{exact:?}");
    let protocol = section(&doc, "Protocol (for other clients)");
    assert!(protocol.iter().any(|l| l.contains("no subprotocol")), "{protocol:?}");
    assert!(protocol.iter().any(|l| l.contains("**binary** frames carry raw TCP bytes verbatim")), "{protocol:?}");
    let codes = section(&doc, "Reverse close codes");
    assert!(codes[0].contains(CONTRACT), "the contract's version in the heading: {}", codes[0]);
    assert!(codes.iter().any(|l| l.contains("No `ready` within 15 s of `open`")), "{codes:?}");
    let frame = codes.iter().find(|l| l.contains("| 1009 | bad multiplex frame | node |")).expect("the row");
    assert!(frame.contains("over 65568 (32-byte id plus 65536 payload)"), "{frame}");
}

/// Who mints, in this role's words for each mode; a `Host` that is no
/// authority goes into no document.
#[test]
fn the_mint_and_the_host_are_the_roles() {
    let nobody = document(&cfg(Mint::Nobody), &head("relay-a.test"));
    assert!(nobody.contains("This role mints for no one: `POST /v1/mint` answers 503"), "{nobody}");
    assert!(!nobody.contains("curl -sS -X POST"), "{nobody}");
    let anyone = document(&cfg(Mint::Anyone), &head("relay-a.test"));
    assert!(anyone.contains("curl -sS -X POST \"https://relay-a.test/v1/mint\""), "{anyone}");
    for hostile in ["a b", "x<script>", "relay-a.test/../x"] {
        let doc = document(&cfg(Mint::Anyone), &head(hostile));
        assert!(doc.starts_with(&format!("# {NO_HOST} ")), "{hostile:?}: {}", doc.lines().next().unwrap_or(""));
    }
}
