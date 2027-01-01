use podssh_ws::ConnectError;

use super::*;
use crate::open::{words, Heard, Tried};
use crate::token::Origin;

const TARGET: &str = "127.0.0.1:22221";
const HTML: &str = "<html><body>Blocked by corporate proxy</body></html>";

/// A refused upgrade at `host`, with a token that the user gave, so that
/// `pod-relay` adds its hint of a rejected token to a bare 403.
fn refused(host: &str, status: u16, body: &str) -> Tried {
    let error = ConnectError::Refused { status, body: body.into(), relay: false };
    Tried::unnoted(host, OpenError::Connect { error, origin: Origin::Environment })
}

/// One table of the refusals' sources and their lines (T-1258): the
/// relay's own words keep `pod-relay`'s line, its policy in plain words
/// too; a proxy's page is the way's line, with no word of a page of markup
/// and one line of a page of plain text, and no hint of a token; Cloudflare
/// Access's page is its own; no page, and a 426, stay as they were.
#[test]
fn each_refusal_is_said_by_its_source_and_no_html_is_echoed() {
    use Source::{Access, Proxy, Relay};
    // (status, body, source, the words of the page that the line keeps)
    #[rustfmt::skip]
    let rows: &[(u16, &str, Source, Option<&str>)] = &[
        (403, HTML, Proxy, None),
        (403, "<!DOCTYPE html><title>Access denied</title><p>Request blocked.</p>", Proxy, None),
        (405, "<html>Method Not Allowed</html>", Proxy, None),
        (400, "<h1>Bad Request</h1>", Proxy, None),
        (403, "Forbidden: WebSocket upgrades are not allowed by policy", Proxy,
            Some("Forbidden: WebSocket upgrades are not allowed by policy")),
        (403, "WebSocket upgrades are not allowed by this proxy", Proxy,
            Some("WebSocket upgrades are not allowed by this proxy")),
        (403, "Forbidden", Proxy, Some("Forbidden")),
        (403, "Forbidden: this application is behind Cloudflare Access", Access, None),
        (403, "forward: 127.0.0.1:22221 not in the ALLOW list: port 22221 is refused", Relay, None),
        (400, "forward: 127.0.0.1:25 not in the ALLOW list: port 25 is refused", Relay, None),
        (400, "blocked address range", Relay, None),
        (400, "forward: private, loopback and link-local addresses are refused", Relay, None),
        (403, "forward: missing or wrong token", Relay, None),
        (403, "invalid token", Relay, None),
        (403, "connect: refused by fault injection", Relay, None),
        (403, "", Relay, None),
        (426, "Upgrade Required", Relay, None),
        (502, "<html>Bad Gateway</html>", Relay, None),
    ];
    for &(status, body, want, kept) in rows {
        let row = format!("{status} {body:?}");
        assert_eq!(source(status, body), want, "{row}");
        let failure = Failure { attempts: vec![refused("relay.test", status, body)] };
        let raw = failure.lines(TARGET);
        let said = words(&failure, TARGET);
        // The leg of `ping` and `relay rank` (T-1274): the same line, and
        // no markup where the relay's line stays.
        let leg = upgrade(status, body);
        assert!(!leg.contains('<'), "{row}: {leg}");
        let Some(ours) = line(want, status, body) else {
            assert_eq!(told(&failure, TARGET, raw.clone()), raw, "{row}: pod-relay's lines stay");
            assert!(leg.starts_with("the relay refused the session: HTTP "), "{row}: {leg}");
            continue;
        };
        assert_eq!(leg, ours, "{row}: the leg says it as each other command");
        assert_eq!(said, std::slice::from_ref(&ours), "{row}: one line, no hint of a token");
        assert!(ours.contains(&format!("(HTTP {status})")), "{row}: {ours}");
        assert!(!ours.contains('<') && !ours.contains("policy does not"), "{row}: {ours}");
        assert!(!ours.contains("corporate") && !ours.contains("DOCTYPE"), "{row}: {ours}");
        match kept {
            Some(words) => assert!(ours.ends_with(&format!(": {words}")), "{row}: {ours}"),
            None => assert!(!ours.contains(body), "{row}: {ours}"),
        }
        let on_the_road = super::refused(&ConnectError::Refused { status, body: body.into(), relay: false });
        let alike = ours.replace("the WebSocket upgrade", "the HTTP road's request");
        assert_eq!(on_the_road.as_deref(), Some(alike.as_str()), "{row}: the HTTP road says it alike");
    }
    // The relay's policy, which ends the fallback to the forwarders, is the
    // relay's own words alone: a proxy's page that says "blocked" is not.
    assert!(policy(400, "blocked address range") && policy(403, "forward: 127.0.0.1:1 not in the ALLOW list"));
    for why in [
        "private, loopback and link-local addresses are refused",
        "db.internal is an internal-only name and is refused",
    ] {
        assert!(policy(400, &format!("forward: {why}")), "{why}");
    }
    assert!(!policy(400, "") && !policy(400, "Bad Request") && !policy(400, "<h1>forward: Bad Request</h1>"));
    assert!(!policy(403, "forward: missing or wrong token") && !policy(403, "invalid token"));
    assert!(!policy(403, HTML) && !policy(403, "WebSocket upgrades are not allowed by policy"));
    assert!(!policy(403, "Forbidden") && !policy(502, "relay: blocked") && !policy(426, "blocked"));
}

/// Of two hosts, each is said by its own source; a note of the way's page
/// as it comes is the end's words of that host, so a shown note leaves the
/// end with no second line of it (T-1126).
#[test]
fn a_note_of_a_page_is_the_end_s_words_of_its_host() {
    let policy = "forward: 127.0.0.1:22221 not in the ALLOW list: port 22221 is refused";
    let failure = Failure { attempts: vec![refused("a.test", 403, HTML), refused("b.test", 403, policy)] };
    let said = words(&failure, TARGET);
    let way = line(Source::Proxy, 403, HTML).unwrap();
    assert_eq!(said[0], format!("a.test: {way}"), "{said:?}");
    assert!(said[1].starts_with("b.test: the relay's policy does not allow"), "the relay's own: {said:?}");
    let raw = failure.lines(TARGET);
    assert_eq!(note(&raw[0]), said[0], "the note and the end agree");
    assert_eq!(note(&raw[1]), raw[1], "the relay's line as it came");
    let heard = Heard::default();
    heard.say(&raw[0], true);
    let end = heard.words(&failure, TARGET);
    assert!(!end.iter().any(|l| l.starts_with("a.test:")), "said once: {end:?}");
    // A note of a refusal's line reads its body as the end does.
    let bare = format!("a.test: the relay refused the session: HTTP 403: {HTML}");
    assert_eq!(note(&bare), format!("a.test: {way}"));
    let relay_s = "a.test: the relay refused the session: HTTP 403: layer: missing or wrong token";
    assert_eq!(note(relay_s), relay_s);
    assert_eq!(note("retrying in 1.0 s (round 2 of 3)"), "retrying in 1.0 s (round 2 of 3)");
}
