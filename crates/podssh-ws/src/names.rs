//! The names that go into a relay path: a host for the forward path, and the
//! name of a reverse pair. Each one is checked, never encoded: a `/`, `?`,
//! `#`, `..`, a space or a line break would change the request (another path,
//! a query string, a fragment, a broken request line), and a percent-encoded
//! `/` hides a different path. One definition, for `podssh-relay`, which
//! builds the relay paths.

/// A host name or IPv4 literal: letters, digits, `.`, `-` and `_`, not
/// starting with `-` or `.`, at most 253 characters.
pub fn check_host(host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Err("the host is empty".into());
    }
    if host.len() > 253 {
        return Err("the host name is longer than 253 characters".into());
    }
    if host.starts_with(['-', '.']) {
        return Err(format!("{host:?} is not a host name"));
    }
    if let Some(bad) = host.chars().find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))) {
        // A proxy and the relay take a name in ASCII, and podssh has no
        // IDNA of its own: the name's ASCII form is the remedy (T-503).
        if !bad.is_ascii() {
            return Err(format!(
                "{host:?} is not a host name ({bad:?} is not allowed: give the name in its ASCII form, whose \
                 labels beyond ASCII begin xn--)"
            ));
        }
        return Err(format!("{host:?} is not a host name ({bad:?} is not allowed)"));
    }
    Ok(())
}

/// A host for the relay to dial: what [`check_host`] accepts, or an IPv6
/// literal with no brackets. A zone id (`%eth0`) does not parse, and a zone
/// names a link-local address, which the relay refuses anyway.
pub fn check_target(host: &str) -> Result<(), String> {
    if host.contains(':') {
        return match host.parse::<std::net::Ipv6Addr>() {
            Ok(_) => Ok(()),
            Err(_) => Err(format!("{host:?} is not a host name or an IPv6 address")),
        };
    }
    check_host(host)
}

/// The longest zone of an IPv6 literal that [`check_direct_target`] takes:
/// an interface's name is 15 bytes on Linux, its index a few digits.
const MOST_ZONE: usize = 64;

/// A host that this host dials itself, or an SSH server for it (T-503):
/// what [`check_target`] accepts, or an IPv6 literal with a zone
/// (`fe80::1%eth0`, `fe80::1%12`), whose interface only a dial from that
/// host can name. The zone is letters, digits, `.`, `-` and `_`.
pub fn check_direct_target(host: &str) -> Result<(), String> {
    let Some((address, zone)) = host.split_once('%') else { return check_target(host) };
    let named = !zone.is_empty()
        && zone.len() <= MOST_ZONE
        && zone.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    match (address.parse::<std::net::Ipv6Addr>(), named) {
        (Ok(_), true) => Ok(()),
        (Ok(_), false) => Err(format!("{host:?}: the zone after '%' is not an interface's name or index")),
        (Err(_), _) => Err(format!("{host:?} is not a host name or an IPv6 address ('%' names the zone of one)")),
    }
}

/// The name of a reverse pair, in `/v1/node/<name>` and `/v1/connect/<name>`,
/// and of a route, a share or a label: 1 to 128 bytes of lower-case letters,
/// digits, `.`, `-` and `_`, not starting with `-` or `.`. `pod-core`'s
/// rule, which pod-relay and pod-e2e apply too: the live relay refuses an
/// upper-case letter with HTTP 400, and a node reads no route word with one,
/// so each name is refused here, before a request or a start.
pub use pod_core::names::check_node_name;

/// The rule of [`check_node_name`] in words, as the manual says it.
pub const NODE_NAME_RULE: &str = "1 to 128 lower-case letters, digits, '.', '-' and '_', not first '-' or '.'";

/// The longest name that [`check_node_name`] takes, in bytes.
pub const NODE_NAME_MOST: usize = 128;

/// The characters of a name, in the words of a refusal.
const CHARACTERS: &str = "a name takes lower-case letters, digits, '.', '-' and '_' alone";

/// The first character of a name, in the words of a refusal.
const FIRST: &str = "a name begins with a lower-case letter, a digit or '_'";

/// `NAME is not WHAT: CAUSE` when [`check_node_name`] refuses `name`, else
/// `None`. The cause is the real one (T-1123): the length, the first
/// character, or the character that is not allowed, which pod-core's words
/// leave out or say as the relay's rule where no relay reads the name.
/// pod-core alone decides; a refusal whose cause this does not find keeps
/// pod-core's words.
pub fn node_name_refusal(name: &str, what: &str) -> Option<String> {
    let crate_words = check_node_name(name).err()?.to_string();
    let cause = node_name_cause(name).unwrap_or(crate_words);
    Some(format!("{} is not {what}: {cause}", shown(name)))
}

/// [`check_node_name`], its refusal said as [`node_name_refusal`] says it:
/// `NAME is not WHAT: CAUSE`.
pub fn check_named(name: &str, what: &str) -> Result<(), String> {
    node_name_refusal(name, what).map_or(Ok(()), Err)
}

/// The cause of a name that [`check_node_name`] refuses, as a clause; `None`
/// for a name with none of these causes.
pub fn node_name_cause(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("it is empty".into());
    }
    // A long name beyond ASCII is said by its first such character: its
    // bytes are more than its characters.
    if name.len() > NODE_NAME_MOST && name.is_ascii() {
        return Some(format!("it has {} characters, {NODE_NAME_MOST} at most", name.len()));
    }
    if let Some(first) = name.chars().next().filter(|c| matches!(c, '-' | '.')) {
        return Some(format!("it begins with {first:?}: {FIRST}"));
    }
    let allowed = |c: &char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_');
    let bad = name.chars().find(|c| !allowed(c))?;
    Some(match bad.is_ascii_uppercase() {
        true => format!("{bad:?} is upper case: {CHARACTERS}"),
        false => format!("{bad:?} is not allowed: {CHARACTERS}"),
    })
}

/// A name as a refusal shows it: quoted, and cut after 32 characters when
/// it is longer than a name can be.
fn shown(name: &str) -> String {
    match name.len() > NODE_NAME_MOST {
        true => format!("{:?}...", name.chars().take(32).collect::<String>()),
        false => format!("{name:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule on each road (T-503): the relay's names, and on the direct
    /// road also the zone of an IPv6 literal; each other character, a blank
    /// and a control character are refused, and a name beyond ASCII is told
    /// its ASCII form.
    #[test]
    fn names_of_each_road_and_their_refusals() {
        for good in ["example.org", "a-b_c.example", "example.org.", "10.0.0.1", "2001:db8::1", "::1"] {
            assert_eq!(check_target(good), Ok(()), "{good}");
            assert_eq!(check_direct_target(good), Ok(()), "{good}, directly");
        }
        for bad in ["a$b", "a!b", "a/b", "a b", " ", "a\tb", "a\u{1b}b", "a;b", "a`b", "a@b", "a%b", "-a", ".a", ""] {
            assert!(check_target(bad).is_err(), "{bad:?}");
            assert!(check_direct_target(bad).is_err(), "{bad:?}, directly");
        }
        assert_eq!(check_direct_target("fe80::1%eth0"), Ok(()));
        assert_eq!(check_direct_target("fe80::1%12"), Ok(()));
        assert!(check_target("fe80::1%eth0").is_err(), "the relay cannot use a zone of this host");
        for bad in ["fe80::1%", "fe80::1%eth 0", "fe80::1%a/b", "fe80::1%eth0%1", "host%eth0"] {
            assert!(check_direct_target(bad).is_err(), "{bad:?}");
        }
        let why = check_target("bücher.example").unwrap_err();
        assert!(why.contains("ASCII form") && why.contains("xn--"), "{why}");
        assert_eq!(check_host("a$b").unwrap_err(), "\"a$b\" is not a host name ('$' is not allowed)");
    }

    /// A pair's name, a route's and a label's: the relay's rule, lower case
    /// alone; an upper-case letter is refused before a request with its own
    /// word, and each rule of the name stays. The refusal's words and the
    /// rule's agree.
    #[test]
    fn a_pair_name_takes_lower_case_letters_alone() {
        for good in ["lab", "web-1", "a.b-c_d", "0x", &"a".repeat(128)[..]] {
            assert_eq!(check_node_name(good), Ok(()), "{good}");
        }
        for (bad, says) in [
            ("Lab", "'L' is upper case"),
            ("labS", "'S' is upper case"),
            ("LAB-1", "'L' is upper case"),
            ("", "it is empty"),
            ("-a", "it begins with '-'"),
            (".a", "it begins with '.'"),
            ("a/b", "'/' is not allowed"),
            ("a b", "' ' is not allowed"),
            ("\u{fc}ber", "is not allowed"),
            (&"a".repeat(129)[..], "it has 129 characters, 128 at most"),
        ] {
            let why = check_node_name(bad).expect_err(bad).to_string();
            assert!(why.contains(says), "{bad:?}: {why}");
        }
        let why = check_node_name("Lab").unwrap_err().to_string();
        assert!(why.contains("a name takes lower-case letters"), "the line says what a name takes: {why}");
        assert!(NODE_NAME_RULE.contains("128") && NODE_NAME_RULE.contains("not first '-' or '.'"));
    }

    /// Each refusal says its real cause (T-1123), and only pod-core decides:
    /// a name has a refusal exactly when pod-core refuses it, and each name
    /// that pod-core refuses has a cause here, so its words never fall back.
    #[test]
    fn a_refused_name_says_its_cause() {
        let long = "a".repeat(129);
        let long_wide = "\u{fc}".repeat(100);
        for (name, says) in [
            ("lab", None),
            ("_x", None),
            ("0.a-b_c", None),
            (&"a".repeat(128)[..], None),
            ("", Some("\"\" is not a pair name: it is empty")),
            (&long[..], Some("is not a pair name: it has 129 characters, 128 at most")),
            (".lab", Some("\".lab\" is not a pair name: it begins with '.': a name begins with a lower-case")),
            ("-x", Some("\"-x\" is not a pair name: it begins with '-'")),
            ("Lab", Some("\"Lab\" is not a pair name: 'L' is upper case: a name takes lower-case letters")),
            ("laB", Some("'B' is upper case")),
            ("a/b", Some("'/' is not allowed: a name takes lower-case letters, digits")),
            ("a b", Some("' ' is not allowed")),
            (&long_wide[..], Some("'\u{fc}' is not allowed")),
        ] {
            let said = node_name_refusal(name, "a pair name");
            assert_eq!(said.is_some(), check_node_name(name).is_err(), "{name:?}: pod-core decides");
            match (said, says) {
                (None, None) => {}
                (Some(line), Some(says)) => {
                    assert!(line.contains(says), "{name:?}: {line}");
                    assert!(node_name_cause(name).is_some(), "{name:?} has a cause of its own");
                    assert!(!line.contains("the relay takes"), "no relay reads a local name: {line}");
                    assert!(line.chars().count() < 160, "a long name is cut: {line}");
                }
                (said, says) => panic!("{name:?}: {said:?}, wanted {says:?}"),
            }
        }
    }
}
