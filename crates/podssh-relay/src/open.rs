//! Opening a forward session through the relay, with failover: `pod-relay` of
//! PodUtils/podcrates (T-684). podssh's request has no context: [`open`] gives
//! it the context of the process (`crate::context`). The variable that
//! forbids each connection is podssh's.

use std::sync::{Arc, Mutex};

use podssh_ws::Trust;

pub use pod_relay::open::*;

use crate::failover::Mode;
use crate::relay::RelayList;

/// Who refused an upgrade: a proxy's page is said as the way's (T-1258).
#[path = "open_way.rs"]
pub mod way;

/// Environment variable that forbids every network connection. Test suites
/// set it for the binaries they run, so no test can reach the relay by
/// accident; it is not meant for users.
pub const OFFLINE_ENV: &str = "PODSSH_OFFLINE";

/// Whether [`OFFLINE_ENV`] is set (to anything but empty or `0`).
pub fn offline() -> bool {
    std::env::var(OFFLINE_ENV).is_ok_and(|v| !v.is_empty() && v != "0")
}

/// The one line of each command that [`OFFLINE_ENV`] keeps from connecting
/// (T-1032): one wording, from this one place.
pub fn offline_line() -> String {
    format!("{OFFLINE_ENV} is set, so podssh does not connect anywhere")
}

/// What to open.
pub struct Request<'a> {
    pub relays: &'a RelayList,
    /// `/connect/<host>/<port>`, with the relay's connect knobs if any.
    pub path: &'a str,
    pub trust: &'a Trust,
    /// `host:port`, for messages.
    pub target: &'a str,
    /// Rounds over the whole list (`ConnectionAttempts`); at least one.
    pub rounds: u32,
    /// How the hosts of a round are tried (T-220).
    pub failover: Mode,
}

/// Open a session for `req` through the context of the process, as
/// `pod_relay::open` does; `notes` hears each step.
pub async fn open(req: &Request<'_>, notes: &mut (dyn FnMut(&str) + Send)) -> Result<Opened, Failure> {
    let ctx = crate::context::process();
    let Request { relays, path, trust, target, rounds, failover } = *req;
    pod_relay::open::open(&pod_relay::open::Request { ctx: &ctx, relays, path, trust, target, rounds, failover }, notes)
        .await
}

/// `pod-relay`'s words for an offline run and a rejected token, which name
/// no variable; podssh's name the one that the user sets.
const GENERIC_OFFLINE: &str = "the offline setting is on, so no connection goes anywhere";
const GENERIC_TOKEN: &str = "the relay token that was given was rejected";

/// The connect errors of `failure`, one for each host that failed by a
/// connection, for the kinds of a name that did not resolve (T-1120).
fn connects(failure: &Failure) -> impl Iterator<Item = &podssh_ws::ConnectError> {
    failure.attempts.iter().filter_map(|t| match &t.error {
        OpenError::Connect { error, .. } => Some(error),
        _ => None,
    })
}

/// The lines of `failure` for `target`, as `Failure::lines` gives them, in
/// podssh's words where `pod-relay`'s name no variable: `PODSSH_OFFLINE`
/// and `PODSSH_RELAY_TOKEN`, as before the crate moved (T-684). A name that
/// did not resolve is said in plain clauses by its kinds, a proxy's page as
/// the way's ([`way`]), and each "(os error N)" is gone.
pub fn words(failure: &Failure, target: &str) -> Vec<String> {
    way::told(failure, target, failure.lines(target)).into_iter().map(|line| word(failure, &line)).collect()
}

/// One line of `failure` in podssh's words, for [`words`].
fn word(failure: &Failure, line: &str) -> String {
    let line = strict_said(&named(line));
    let line = connects(failure).fold(line, |line, error| told(&line, error));
    // A dial's error of I/O ends in Rust's "(os error N)" inside the crate's
    // line; a proxy's page of markup is no word of the line (T-1274).
    podssh_ws::text::pages_said(&podssh_ws::text::plain(&line))
}

/// A line of `pod-relay`'s as a note says it, and as [`Heard::words`] holds
/// it against what a note said: podssh's variables, a refusal of strict as
/// strict's, no "(os error N)" and no page of markup (T-1274).
fn shown(line: &str) -> String {
    podssh_ws::text::pages_said(&podssh_ws::text::plain(&strict_said(&named(line))))
}

/// `line` with podssh's variables in the place of the crate's generic words.
fn named(line: &str) -> String {
    line.replace(GENERIC_OFFLINE, &offline_line())
        .replace(GENERIC_TOKEN, &format!("the token in {} was rejected", crate::token::TOKEN_ENV))
}

/// pod-ws's words before a failed handshake's own.
const TLS_FAILED: &str = "TLS with the relay failed: ";

/// `line` with a refusal of `PODSSH_ECH=strict` said as what it is
/// (T-1275): no TLS with the relay failed; strict sent no plain hello, and
/// why (the read of the name's HTTPS record failed, the name publishes no
/// list, its sealed hello failed). pod-tls's words of the refusal are
/// `NAME: WHY` and its own end ([`podssh_ws::ech::Outcome::words`]). Any
/// other line as it came.
pub fn strict_said(line: &str) -> String {
    let strict = podssh_ws::ech::strict_words();
    let went = podssh_ws::ech::Outcome::Strict(String::new()).words(&strict);
    let Some(at) = line.find(&went) else { return line.to_string() };
    let (before, after) = (&line[..at], &line[at + went.len()..]);
    let Some(tls) = before.rfind(TLS_FAILED) else { return line.to_string() };
    let (head, why) = (&before[..tls], &before[tls + TLS_FAILED.len()..]);
    let Some((name, reason)) = why.split_once(": ") else { return line.to_string() };
    format!("{head}{strict} sent no plain hello to {name}, as {reason}{after}")
}

/// The notes of one open that a user saw, so that the lines of its failure
/// say no host twice (T-1126). `pod-relay` notes each host that fails while
/// the others go on, and its `Failure::lines` names each host again: the
/// note is said as it comes, and the end says only what no note said.
#[derive(Clone, Default)]
pub struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    /// `note` in a user's words, with no "(os error N)": what the sink says.
    /// It is kept only with `shown`: a note that the log level hides leaves
    /// its line to the end (`-o LogLevel=ERROR`).
    pub fn say(&self, note: &str, shown: bool) -> String {
        let words = self::shown(&way::note(note));
        if shown {
            self.0.lock().unwrap_or_else(|e| e.into_inner()).push(words.clone());
        }
        words
    }

    /// The lines of `failure` for `target`, as [`words`] gives them, less
    /// each host that a note already said. Once a note was shown, the marks
    /// of `pod-relay` (`Tried::noted`) say which hosts: `Failure::lines_unsaid`,
    /// with each hint kept. A line that a shown note said in the same words
    /// also goes, for a note that the crate did not mark. With no note shown
    /// (`-o LogLevel=ERROR`) the end says every host.
    pub fn words(&self, failure: &Failure, target: &str) -> Vec<String> {
        let said = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let unsaid = |line: &String| !said.contains(&shown(line));
        let lines = if said.is_empty() { failure.lines(target) } else { failure.lines_unsaid(target) };
        way::told(failure, target, lines).into_iter().filter(unsaid).map(|line| word(failure, &line)).collect()
    }
}

/// `line` with the line of a name that did not resolve, which `error`
/// holds, said in plain clauses; any other line as it came.
fn told(line: &str, error: &podssh_ws::ConnectError) -> String {
    match podssh_ws::resolve::Unresolved::of_error(error) {
        Some(unresolved) => podssh_ws::unresolved::told(line, unresolved),
        None => line.to_string(),
    }
}

/// What `-v` adds to [`words`]: the sources' own words of each name that did
/// not resolve (DNS over HTTPS names the resolvers and the TLS library's
/// failures), once each (T-1054).
pub fn details(failure: &Failure) -> Vec<String> {
    let mut out: Vec<String> = connects(failure).filter_map(|error| podssh_ws::unresolved::detail_of(error)).collect();
    out.dedup();
    out
}

#[cfg(test)]
mod words_tests {
    use super::*;

    #[test]
    fn the_lines_name_podssh_s_variables() {
        let failure = Failure { attempts: vec![Tried::unnoted("relay.example", OpenError::Offline)] };
        let lines = words(&failure, "host:22");
        assert!(lines.iter().any(|l| l.contains("PODSSH_OFFLINE is set")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains(&offline_line())), "the one wording (T-1032): {lines:?}");
        assert!(!lines.iter().any(|l| l.contains(GENERIC_OFFLINE)), "{lines:?}");
    }

    /// A refused dial at each of several hosts, as a proxy that is not
    /// there gives it: `pod-relay`'s words for two hosts and more.
    fn refused(hosts: &[&str]) -> Failure {
        let said = "could not connect to 127.0.0.1:1: Connection refused (os error 111)";
        let error = || podssh_ws::ConnectError::Config(said.into());
        let origin = crate::token::Origin::Minted;
        Failure {
            attempts: hosts.iter().map(|h| Tried::unnoted(*h, OpenError::Connect { error: error(), origin })).collect(),
        }
    }

    /// One rule for each host of a failure (T-1126): a host that a shown
    /// note named is not said again at the end; a note that the log level
    /// hid leaves its line; no line keeps "(os error N)".
    #[test]
    fn a_host_that_a_note_said_is_not_said_again() {
        let failure = refused(&["a.example", "b.example", "c.example"]);
        let all = failure.lines("host:22");
        for (shown, notes, left) in [(true, 0, 3), (true, 2, 1), (true, 3, 0), (false, 3, 3)] {
            let heard = Heard::default();
            for line in all.iter().take(notes) {
                let said = heard.say(line, shown);
                assert!(!said.contains("os error"), "{said}");
            }
            let lines = heard.words(&failure, "host:22");
            assert_eq!(lines.len(), left, "shown {shown}, {notes} notes: {lines:?}");
            assert!(lines.iter().all(|l| !l.contains("os error")), "{lines:?}");
            assert_eq!(lines, words(&failure, "host:22")[all.len() - left..], "the end keeps its order");
        }
    }

    /// T-1275: a refusal of strict ECH is said as strict's, never as a TLS
    /// of the relay that failed: by pod-tls's own words of it and pod-ws's of
    /// a failed handshake, in a failure's lines and in a note; any other
    /// line stays as it came.
    #[test]
    fn a_refusal_of_strict_ech_is_said_as_strict_s() {
        let strict = podssh_ws::ech::strict_words();
        let strict = strict.as_str();
        let refusal = |why: &str| {
            let why = podssh_ws::ech::Outcome::Strict(why.to_string()).words(strict);
            podssh_ws::ConnectError::Tls(podssh_ws::TlsFailure { why, cut: None }).to_string()
        };
        let read = "relay.test: the read of its HTTPS record failed (a certificate for default.domain, not 1.1.1.1)";
        let rows: [(String, String); 5] = [
            (
                refusal(read),
                format!(
                    "{strict} sent no plain hello to relay.test, as the read of its HTTPS record failed (a \
                     certificate for default.domain, not 1.1.1.1)"
                ),
            ),
            (
                format!("relay.test:8443: {}", refusal("relay.test: the name publishes no list")),
                format!("relay.test:8443: {strict} sent no plain hello to relay.test, as the name publishes no list"),
            ),
            (
                format!("the relay token: {}", refusal("relay.test: the sealed hello failed (reset)")),
                format!(
                    "the relay token: {strict} sent no plain hello to relay.test, as the sealed hello failed (reset)"
                ),
            ),
            (
                "TLS with the relay failed: invalid peer certificate: UnknownIssuer".to_string(),
                "TLS with the relay failed: invalid peer certificate: UnknownIssuer".to_string(),
            ),
            (format!("x; with {strict} no plain hello went"), format!("x; with {strict} no plain hello went")),
        ];
        for (line, want) in rows {
            assert_eq!(strict_said(&line), want, "{line}");
        }
        // A failure of one host, and its note.
        let error = podssh_ws::ConnectError::Tls(podssh_ws::TlsFailure {
            why: podssh_ws::ech::Outcome::Strict(read.to_string()).words(strict),
            cut: None,
        });
        let origin = crate::token::Origin::Cache;
        let failure = Failure { attempts: vec![Tried::unnoted("relay.test", OpenError::Connect { error, origin })] };
        let lines = words(&failure, "host:22");
        assert!(lines[0].starts_with(&format!("{strict} sent no plain hello to relay.test, as the read")), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains(TLS_FAILED)), "{lines:?}");
        let said = Heard::default().say(&failure.lines("host:22")[0], true);
        assert_eq!(said, lines[0], "a note says it alike");
    }

    /// T-1274: a proxy's 403 or 405 to CONNECT with its page of HTML is said
    /// as a page of the proxy's, in the end's lines and in a note alike, so
    /// a note that said it leaves the end with no second line of its host;
    /// a proxy's words in plain text stay.
    #[test]
    fn a_proxy_s_page_at_connect_is_said_as_a_page_once() {
        let page = "<!DOCTYPE html><html><head><script>x()</script></head><body>Blocked</body></html>";
        let refused = |host: &str, status: u16, reason: &str| {
            let (proxy, target) = ("127.0.0.1:3128".to_string(), "relay.test:443".to_string());
            let error = podssh_ws::DialError::ProxyRefused { proxy, target, status, reason: reason.to_string() };
            let error = podssh_ws::ConnectError::Dial(error);
            Tried::unnoted(host, OpenError::Connect { error, origin: crate::token::Origin::Environment })
        };
        let ours = podssh_ws::text::PROXY_PAGE;
        let plain = "not on the egress allowlist";
        for (status, reason, kept) in [
            (403, format!("Forbidden: {page}"), format!("403 Forbidden ({ours})")),
            (405, format!("Method Not Allowed: {page}"), format!("405 Method Not Allowed ({ours})")),
            (403, format!("Forbidden: {plain}"), format!("403 Forbidden: {plain}")),
        ] {
            let attempts = vec![refused("a.test", status, &reason), refused("b.test", status, &reason)];
            let failure = Failure { attempts };
            let lines = words(&failure, "host:22");
            assert!(lines.iter().all(|l| !l.contains('<') && !l.contains("the relay refused")), "{lines:?}");
            assert!(lines[0].starts_with("a.test: ") && lines[0].ends_with(&kept), "{lines:?}");
            let heard = Heard::default();
            let said = heard.say(&failure.lines("host:22")[0], true);
            assert_eq!(said, lines[0], "a note says it as the end does");
            let end = heard.words(&failure, "host:22");
            assert!(!end.iter().any(|l| l.starts_with("a.test:")), "said once: {end:?}");
            assert!(end.iter().any(|l| l.starts_with("b.test:") && l.ends_with(&kept)), "{end:?}");
        }
    }

    /// T-1201: with a note shown, the end follows the crate's marks: the host
    /// that a note said is gone, the other host stays alone, and the hints
    /// of the last error are kept.
    #[test]
    fn the_end_names_the_host_that_no_note_said_with_each_hint() {
        let mut failure = refused(&["a.example", "b.example"]);
        failure.attempts[0].noted = true;
        let all = failure.lines("host:22");
        let heard = Heard::default();
        heard.say(&all[0], true);
        let lines = heard.words(&failure, "host:22");
        assert!(lines[0].starts_with("b.example:"), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("a.example")), "{lines:?}");
        assert_eq!(lines.len(), all.len() - 1, "each hint stays: {lines:?}");
        let hidden = Heard::default();
        hidden.say(&all[0], false);
        assert_eq!(hidden.words(&failure, "host:22"), words(&failure, "host:22"), "a hidden note leaves its line");
    }
}
