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

/// T-1145: a name's label decides the subject where its road is on; the
/// port is no label.
#[test]
fn a_name_of_ts_or_iroh_gets_its_road_s_document() {
    use roads::{subject, Subject};
    let table = [
        ("mw-lax-1.ts.relay.example", true, true, Subject::Derp),
        ("mw-lax-1.TS.relay.example:8443", true, false, Subject::Derp),
        ("mw-lax-1.ts.relay.example", false, true, Subject::Forward),
        ("mw-lax-1.iroh.relay.example", true, true, Subject::Iroh),
        ("mw-lax-1.iroh.relay.example", true, false, Subject::Forward),
        ("mw-lax-1.ssh.relay.example", true, true, Subject::Forward),
        ("tsx.example", true, true, Subject::Forward),
        ("[::1]:443", true, true, Subject::Forward),
    ];
    for (host, derp, iroh, want) in table {
        assert_eq!(subject(host, derp, iroh), want, "{host}");
    }
}

/// T-1145: DERP's and iroh's documents name their road first, with the
/// deployment's host of each as the guide, the admission and the fallback,
/// and the host's other roads after them.
#[test]
fn the_documents_of_derp_and_of_iroh_name_their_road_and_the_fallback() {
    let mut owner = cfg(Mint::Anyone);
    let plain = roads::document(&owner, "mw.ts.relay.example", roads::Subject::Derp, false);
    assert!(plain.starts_with("# mw.ts.relay.example — Tailscale DERP relay\n"), "{plain}");
    assert!(plain.contains("closed with `1008 not authorized`") && !plain.contains("/v1/admit"), "{plain}");
    let _ = roads::FALLBACKS.derp.set("https://derp-home.example/".into());
    let _ = roads::FALLBACKS.iroh.set("https://iroh-home.example".into());
    let derp = roads::document(&owner, "mw.ts.relay.example", roads::Subject::Derp, true);
    for want in [
        "https://mw.ts.relay.example/derp (`Upgrade: DERP`, or a WebSocket of the subprotocol `derp`)",
        "https://mw.ts.relay.example/derp/latency-check",
        "curl -sS -X POST https://derp-home.example/v1/admit --data",
        "https://derp-home.example/derpmap.json",
        "[https://derp-home.example/llms.txt](https://derp-home.example/llms.txt)",
        "## Also on this host",
        "| Arbitrary target (WebSocket) | wss://mw.ts.relay.example/connect/<host>/<port> |",
    ] {
        assert!(derp.contains(want), "{want:?}: {derp}");
    }
    let open = roads::document(&owner, "mw.iroh.relay.example", roads::Subject::Iroh, false);
    assert!(open.starts_with("# mw.iroh.relay.example — iroh relay\n") && open.contains("admits each endpoint"));
    owner.tokens = Tokens::new([3; 32]).with_secret(crate::serve::tokens::Scope::Iroh, b"iroh-secret".to_vec());
    let iroh = roads::document(&owner, "mw.iroh.relay.example", roads::Subject::Iroh, false);
    for want in [
        "Its relay URL is\n> `https://mw.iroh.relay.example`",
        "`POST https://mw.iroh.relay.example/v1/mint` with `{}`",
        "A token of `https://iroh-home.example/v1/mint` is taken here too",
        "`Authorization: Bearer TOKEN`",
        "- `https://iroh-home.example`: the deployment's own relay",
    ] {
        assert!(iroh.contains(want), "{want:?}: {iroh}");
    }
    assert!(!iroh.contains("| Arbitrary target"), "the index names the other roads in a line: {iroh}");
}
