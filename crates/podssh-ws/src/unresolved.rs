//! A name that did not resolve, said in plain words from the kinds that
//! `pod-dns` gives (`pod_dns::Unresolved`, T-1120): no parse of its line.
//!
//! The line of the crate says each source in its own words, and DNS over
//! HTTPS in the TLS library's ("each of 6 resolvers failed: TLS: invalid peer
//! certificate: ..."), which tell a user nothing to do. Each source here is
//! one clause that its kind chooses. The source's own words are the detail,
//! for `-v` (T-1054).

use std::error::Error;

use pod_dns::{Cause, Hint, Kind, Source, Unresolved};

use crate::text::plain;

/// What a user does when no source gave an address, in podssh's own options, from the hints that
/// `pod-dns` gives (`Unresolved::hints`, T-1245): the pin of an address, which `podssh doctor` says
/// too, and a line in the hosts file where the resolver reads none. `None` where the crate gives no
/// hint (a name that cannot be pinned).
pub fn hint(hints: &[Hint]) -> Option<String> {
    let pin = hints.contains(&Hint::Pin);
    // A hint that a later version of the crate adds has no option of podssh's: it is left out.
    let hosts = hints.contains(&Hint::HostsFile);
    match (pin, hosts) {
        (true, false) => Some("pin its address with --relay-addr HOST=IP, or keep one in relay-addresses.json".into()),
        (true, true) => Some(
            "pin its address with --relay-addr HOST=IP, or keep one in relay-addresses.json or in the hosts file"
                .into(),
        ),
        (false, true) => Some("put a line for its address in the hosts file".into()),
        (false, false) => None,
    }
}

/// The hint of a name that can be pinned, for a line that holds no `Unresolved` (`podssh doctor`).
pub fn pin_hint() -> String {
    hint(&[Hint::Pin]).unwrap_or_default()
}

/// The source as a user line names it.
fn who(source: Source) -> &'static str {
    match source {
        Source::System => "the system's resolver",
        other => other.words(),
    }
}

/// Whether [`clause`] holds all that the cause says, so that [`details`] has
/// nothing to add. The words of the system's resolver are short and its own.
/// The words of DNS over HTTPS name up to eight resolvers, and stay in the
/// detail.
fn says_all(cause: &Cause) -> bool {
    match cause.kind {
        Kind::Unreachable | Kind::Timeout | Kind::Unreadable | Kind::NotAsked => false,
        Kind::NoAddress | Kind::Said => cause.source == Source::System,
        // A kind that a later version of the crate adds: its words say it.
        _ => true,
    }
}

/// One source's failure, in a clause of the user line.
pub fn clause(cause: &Cause) -> String {
    let who = who(cause.source);
    match cause.kind {
        Kind::NoAddress => format!("{who} found no address"),
        Kind::Unreachable => format!("{who} could not be reached"),
        Kind::Timeout => format!("{who} gave no answer in time"),
        Kind::Unreadable => format!("{who} answered in a form that podssh does not read"),
        Kind::NotAsked => format!("{who} was not asked"),
        _ if says_all(cause) => format!("{who} said: {}", plain(&cause.words)),
        _ => format!("{who} answered with an error"),
    }
}

/// The clauses of `causes`, in the order asked, joined with `; `.
pub fn clauses(causes: &[Cause]) -> String {
    causes.iter().map(clause).collect::<Vec<_>>().join("; ")
}

/// The words of the sources whose clause leaves them out, `SOURCE: WORDS`
/// joined with `; `: what `-v` adds to the user line. `None` when each clause
/// holds its words already.
pub fn details(causes: &[Cause]) -> Option<String> {
    let more: Vec<String> = causes
        .iter()
        .filter(|cause| !says_all(cause))
        .map(|cause| format!("{}: {}", cause.source.words(), plain(&cause.words)))
        .collect();
    (!more.is_empty()).then(|| more.join("; "))
}

/// The line that the crate wrote for `unresolved` in `text`, in plain
/// clauses. `text` is the words of an error that holds `unresolved`
/// (`could not resolve HOST: LINE`); a text with no such line, and an
/// `Unresolved` with no source, stay as they are. The line ends with
/// [`hint`] of the hints that the crate gives (T-1161).
pub fn told(text: &str, unresolved: &Unresolved) -> String {
    let line = unresolved.line();
    if unresolved.causes.is_empty() || line.is_empty() {
        return text.to_string();
    }
    let clauses = clauses(&unresolved.causes);
    let told = match hint(unresolved.hints()) {
        Some(hint) => format!("{clauses}; {hint}"),
        None => clauses,
    };
    text.replacen(line, &told, 1)
}

/// The words of `error` as a user line: the system's own, with no
/// "(os error N)", and a name that did not resolve in plain clauses where the
/// chain of `error` holds the kinds (a dial's, a `Failure` of `Stage::Dns`).
pub fn said(error: &(dyn Error + 'static)) -> String {
    let text = error.to_string();
    match Unresolved::of_error(error) {
        Some(unresolved) => plain(&told(&text, unresolved)),
        None => plain(&text),
    }
}

/// [`details`] of the name that did not resolve in the chain of `error`.
pub fn detail_of(error: &(dyn Error + 'static)) -> Option<String> {
    Unresolved::of_error(error).and_then(|unresolved| details(&unresolved.causes))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use pod_core::Resolve;
    use pod_dns::{Resolver, Settings};

    use super::*;

    fn cause(source: Source, kind: Kind, words: &str) -> Cause {
        Cause { source, kind, words: words.to_string() }
    }

    /// One rule for each kind of each source: the user line says the kind,
    /// never the TLS library's words; the words stay for `-v`.
    #[test]
    fn each_kind_is_one_plain_clause_and_its_words_stay_for_the_detail() {
        let tls = "8 resolvers failed: 4 with TLS: invalid peer certificate: UnknownIssuer";
        let system = "failed to lookup address information: Name or service not known (os error -2)";
        let doh = |kind, words: &str| cause(Source::Doh, kind, words);
        for (c, clause_is, detail_is) in [
            (
                cause(Source::System, Kind::Said, system),
                "the system's resolver said: failed to lookup address information: Name or service not known",
                None,
            ),
            (
                cause(Source::System, Kind::NoAddress, "the system resolver: no addresses"),
                "the system's resolver found no address",
                None,
            ),
            (
                doh(Kind::Unreachable, tls),
                "DNS over HTTPS could not be reached",
                Some(format!("DNS over HTTPS: {tls}")),
            ),
            (
                doh(Kind::NoAddress, "1.1.1.1: NXDOMAIN"),
                "DNS over HTTPS found no address",
                Some("DNS over HTTPS: 1.1.1.1: NXDOMAIN".to_string()),
            ),
            (
                doh(Kind::Said, "1.1.1.1: SERVFAIL"),
                "DNS over HTTPS answered with an error",
                Some("DNS over HTTPS: 1.1.1.1: SERVFAIL".to_string()),
            ),
            (
                doh(Kind::Timeout, "1.1.1.1: timed out"),
                "DNS over HTTPS gave no answer in time",
                Some("DNS over HTTPS: 1.1.1.1: timed out".to_string()),
            ),
            (
                doh(Kind::Unreadable, "bad form"),
                "DNS over HTTPS answered in a form that podssh does not read",
                Some("DNS over HTTPS: bad form".to_string()),
            ),
            (
                doh(Kind::NotAsked, "not asked for this name"),
                "DNS over HTTPS was not asked",
                Some("DNS over HTTPS: not asked for this name".to_string()),
            ),
        ] {
            assert_eq!(clause(&c), clause_is, "{c:?}");
            assert!(!clause(&c).contains("TLS") && !clause(&c).contains("os error"), "{c:?}");
            assert_eq!(details(std::slice::from_ref(&c)), detail_is, "{c:?}");
        }
    }

    /// The sources join in the order asked, and the detail names the sources
    /// whose words the line left out, with no "(os error N)".
    #[test]
    fn the_sources_join_in_order() {
        let causes = [
            cause(Source::System, Kind::Said, "Name or service not known (os error -2)"),
            cause(Source::Doh, Kind::Unreachable, "8 resolvers failed: 8 with TLS: UnknownIssuer"),
        ];
        assert_eq!(
            clauses(&causes),
            "the system's resolver said: Name or service not known; DNS over HTTPS could not be reached"
        );
        assert_eq!(details(&causes).as_deref(), Some("DNS over HTTPS: 8 resolvers failed: 8 with TLS: UnknownIssuer"));
        assert_eq!(details(&causes[..1]), None, "the words of the system's resolver are in its clause");
    }

    /// A real lookup that fails at each source: the kinds come from the
    /// crate through a dial's failure, and the line of the crate is the
    /// part of the words that changes.
    #[tokio::test]
    async fn the_line_of_a_failed_lookup_is_replaced_by_its_clauses() {
        let resolver = Resolver::new(Settings::default());
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        let failure = resolver.resolve("podssh-test.invalid", 443, deadline).await.unwrap_err();
        let unresolved = Unresolved::of_error(&failure).expect("the kinds are the cause of the failure");
        let words = failure.to_string();
        let shown = said(&failure);
        assert!(!shown.contains("system resolver:") && !shown.contains("DNS over HTTPS: "), "{shown}");
        assert!(shown.contains("the system's resolver "), "{shown}");
        assert!(shown.contains("DNS over HTTPS was not asked"), "a resolver with no DNS over HTTPS: {shown}");
        let told = format!("{}; {}", clauses(&unresolved.causes), hint(unresolved.hints()).expect("a name to pin"));
        assert_eq!(shown, plain(&words.replacen(unresolved.line(), &told, 1)));
        assert!(shown.contains("--relay-addr HOST=IP, or keep one in relay-addresses.json"), "{shown}");
        assert_eq!(shown.matches("--relay-addr").count(), 1, "one hint: {shown}");
        assert!(detail_of(&failure).is_some_and(|d| d.contains("DNS over HTTPS: not asked for this name")));
        // An error with no kinds is its words, as `text::said` gives them.
        let other = std::io::Error::from_raw_os_error(111);
        assert_eq!(said(&other), crate::text::said(&other));
        assert_eq!(detail_of(&other), None);
    }

    /// One rule for the hints: the words of each set that the crate gives, as the lines said them
    /// before the crate gave the hints (T-1161), and none where it gives none.
    #[test]
    fn each_set_of_hints_is_one_line_of_podssh_options() {
        let pin = "pin its address with --relay-addr HOST=IP, or keep one in relay-addresses.json";
        let cases: [(&[Hint], Option<String>); 5] = [
            (&[Hint::Pin], Some(pin.to_string())),
            (&[Hint::Pin, Hint::HostsFile], Some(format!("{pin} or in the hosts file"))),
            (&[Hint::HostsFile], Some("put a line for its address in the hosts file".to_string())),
            (&[], None),
            (&[Hint::Pin, Hint::Pin], Some(pin.to_string())),
        ];
        for (hints, want) in cases {
            assert_eq!(hint(hints), want, "{hints:?}");
        }
        assert_eq!(pin_hint(), pin);
    }
}
