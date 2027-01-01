//! Who refused a WebSocket upgrade, by its answer (T-1258). `pod-relay`'s
//! lines read a refusal whose body says "blocked" or "not allowed" as the
//! relay's policy, and echo the body: a proxy's page of HTML then reads as
//! the relay's rule. The relay's own refusals are plain words that begin
//! with their path's word, or name a token or its allow list
//! (`pod_relay::way_refusal`), or name its policy in a line of plain text
//! that names no proxy and no upgrade (the live relay's `blocked address
//! range`). Any other page with a status of a refusal came from the way:
//! podssh says it as the way's, as the manual calls it, and echoes no HTML.
//! A tag of markup, and the words of a page, are `podssh_ws::text`'s, the
//! one rule of a proxy's answer at CONNECT and at the upgrade (T-1274).

use podssh_ws::client::{plain_words, relay_words};
use podssh_ws::text::markup;
use podssh_ws::ConnectError;

use super::{is_policy_refusal, Failure, OpenError};

/// Who answered a refused upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The relay's own words, or an answer with no page, or a 426 (the
    /// relay got the request with its Upgrade taken off): `pod-relay`'s
    /// line stays.
    Relay,
    /// A page of Cloudflare Access in front of the relay.
    Access,
    /// A page of a proxy, or of another server, on the way.
    Proxy,
}

/// The source of a refusal with `status` and `body`.
pub fn source(status: u16, body: &str) -> Source {
    let refused = ConnectError::Refused { status, body: body.to_string(), relay: false };
    if status == 426 || body.trim().is_empty() || !pod_relay::way_refusal::upgrade_refused(&refused) {
        return Source::Relay;
    }
    if podssh_ws::access::names_access(body) {
        return Source::Access;
    }
    if !markup(body) && is_policy_refusal(body) && !names_the_way(body) {
        return Source::Relay;
    }
    Source::Proxy
}

/// Whether a refusal with `status` and `body` is the relay's own refusal by
/// its policy: `pod-ws`'s words of a policy, from the relay, not a proxy's
/// page that says "blocked"; or a `400` in the relay's words, which the
/// contract gives for a target alone, in words that change.
pub fn policy(status: u16, body: &str) -> bool {
    let words = matches!(status, 400 | 403) && is_policy_refusal(body) || status == 400 && relay_words(body);
    words && source(status, body) == Source::Relay
}

/// podssh's line of a refusal of `source` with `status` and `body`; `None`
/// where `pod-relay`'s stays. A page of markup gives its title alone; a
/// proxy's line of plain text is said as one line, after its source.
pub fn line(source: Source, status: u16, body: &str) -> Option<String> {
    said(UPGRADE, source, status, body)
}

/// What the way refused: the upgrade, or a request of the HTTP road.
const UPGRADE: &str = "the WebSocket upgrade";
const REQUEST: &str = "the HTTP road's request";

/// What a refused upgrade says where no `Failure` holds it: the leg of
/// `ping` and of `relay rank`'s probes (T-1274), by its source as [`told`]
/// says it in each other command; the relay's own refusal in `pod-ws`'s
/// words, with no page of markup.
pub fn upgrade(status: u16, body: &str) -> String {
    match line(source(status, body), status, body) {
        Some(ours) => ours,
        None => podssh_ws::text::said(&ConnectError::Refused { status, body: body.to_string(), relay: false }),
    }
}

/// [`line`] of a refusal of `what`.
fn said(what: &str, source: Source, status: u16, body: &str) -> Option<String> {
    match source {
        Source::Relay => None,
        Source::Access => Some(format!("Cloudflare Access refused {what} (HTTP {status}) before the relay saw it")),
        // `pod-relay`'s words of the same refusal, so that a note says it as the end does.
        Source::Proxy => {
            let way = format!("{WAY} refused {what} to the relay (HTTP {status})");
            Some(plain_words(body).map_or(way.clone(), |words| format!("{way}: {words}")))
        }
    }
}

/// `lines` of `failure` for `target`, as `pod-relay` gave them, with the
/// line of each attempt whose upgrade the way refused in podssh's words;
/// the hints of the last such attempt (a token that "was rejected") go, as
/// no relay saw the token.
pub fn told(failure: &Failure, target: &str, mut lines: Vec<String>) -> Vec<String> {
    let last = failure.attempts.len().saturating_sub(1);
    for (i, tried) in failure.attempts.iter().enumerate() {
        let OpenError::Connect { error: ConnectError::Refused { status, body, .. }, .. } = &tried.error else {
            continue;
        };
        let Some(ours) = line(source(*status, body), *status, body) else { continue };
        let theirs = tried.error.lines(target);
        let Some(first) = theirs.first().filter(|first| !first.is_empty()) else { continue };
        for said in lines.iter_mut().filter(|said| said.contains(first.as_str())) {
            *said = said.replace(first.as_str(), &ours);
        }
        if i == last {
            lines.retain(|said| !theirs[1..].contains(said));
        }
    }
    lines
}

/// The line of a refused request on the HTTP road, or `None` for
/// `pod-ws`'s own words: the same sources as the upgrade's.
pub fn refused(e: &ConnectError) -> Option<String> {
    match e {
        ConnectError::Refused { status, body, .. } => said(REQUEST, source(*status, body), *status, body),
        _ => None,
    }
}

/// The leads of `pod-relay`'s lines of a refused upgrade, which a note
/// carries as it comes, before the failure that holds its error.
const POLICY: &str = "the relay's policy does not allow ";
const REFUSED: &str = "the relay refused the session: HTTP ";
/// The lead of its line of a refusal on the way, and of podssh's.
const WAY: &str = "a proxy or a filter on the way";

/// A note of `pod-relay`'s in podssh's words, as [`told`] says the same
/// attempt at the end: a refusal's line holds its status and body, so its
/// source is read as at the end; the policy's line holds only the cause, so
/// there markup (a `<` and then a `>`), which no word of the relay holds,
/// marks the proxy's page. Any other note as it came.
pub fn note(note: &str) -> String {
    if let Some(at) = note.find(REFUSED) {
        let said = &note[at + REFUSED.len()..];
        let status = said.get(..3).and_then(|n| n.parse::<u16>().ok());
        let body = said.get(3..).unwrap_or_default().trim_start_matches(':').trim_start();
        if let Some(ours) = status.and_then(|status| line(source(status, body), status, body)) {
            return format!("{}{ours}", &note[..at]);
        }
    }
    // Cloudflare Access's page, which the end names.
    if let Some(at) = note.find(WAY).filter(|at| podssh_ws::access::names_access(&note[*at..])) {
        let status = note[at..].split_once("(HTTP ").and_then(|(_, n)| n.get(..3)).and_then(|n| n.parse().ok());
        if let Some(ours) = status.and_then(|status| line(Source::Access, status, "")) {
            return format!("{}{ours}", &note[..at]);
        }
    }
    if let Some(at) = note.find(POLICY) {
        let said = &note[at..];
        let status = said.rfind("(HTTP ").and_then(|n| said.get(n + 6..n + 9)).and_then(|n| n.parse().ok());
        if let Some(status) = status.filter(|_| markup(said)) {
            return format!("{}{}", &note[..at], line(Source::Proxy, status, said).unwrap_or_default());
        }
    }
    note.to_string()
}

/// Whether `body` names a proxy or the upgrade, which the relay's policy
/// never does: it names a target.
fn names_the_way(body: &str) -> bool {
    let body = body.to_ascii_lowercase();
    ["proxy", "websocket", "upgrade"].iter().any(|word| body.contains(word))
}

#[cfg(test)]
#[path = "open_way_tests.rs"]
mod tests;
