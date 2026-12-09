//! The values of the `-o` keywords, as OpenSSH reads them: yes and no, a
//! port, seconds, words with their quotes, and the nearest keyword to an
//! unknown one (out of `options.rs`, for its length).

use crate::ssh::keywords;

pub fn yes_no(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "yes" | "true" => Some(true),
        "no" | "false" => Some(false),
        _ => None,
    }
}

pub fn parse_port(value: &str) -> Option<u16> {
    value.trim().parse::<u16>().ok().filter(|p| *p != 0)
}

/// Whole seconds; the whole string must be a number (no `30x`).
pub(super) fn parse_seconds(value: &str) -> Option<u64> {
    let v = value.trim();
    let v = v.strip_suffix('s').unwrap_or(v);
    v.parse::<u64>().ok()
}

/// Whether `value` is one that OpenSSH reads for `key` (lowercase), one of
/// the keywords that podssh accepts and does not apply: a bad value is bad
/// here as there, and not "not applied". `None` where podssh checks none,
/// else the words of what is expected.
pub(super) fn noted_value_bad(key: &str, value: &str) -> Option<&'static str> {
    let v = value.to_ascii_lowercase();
    let size = |w: &str| {
        let digits = w.strip_suffix(['k', 'm', 'g']).unwrap_or(w);
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
    };
    let time = |w: &str| matches!(w, "default" | "none") || crate::ssh::control::seconds(w).is_some();
    let qos = |w: &str| {
        let named = matches!(w, "none" | "ef" | "le" | "lowdelay" | "throughput" | "reliability")
            || matches!(w.as_bytes(), [b'a', b'f', b'1'..=b'4', b'1'..=b'3'] | [b'c', b's', b'0'..=b'7']);
        let number =
            w.strip_prefix("0x").map_or_else(|| w.parse::<u8>().is_ok(), |h| u8::from_str_radix(h, 16).is_ok());
        named || number
    };
    let ok = match key {
        "updatehostkeys" => matches!(v.as_str(), "yes" | "no" | "ask"),
        "tcpkeepalive" => yes_no(&v).is_some(),
        "ipqos" => (1..=2).contains(&v.split_whitespace().count()) && v.split_whitespace().all(qos),
        "rekeylimit" => {
            let w: Vec<&str> = v.split_whitespace().collect();
            match w.as_slice() {
                ["default" | "none"] => true,
                [bytes] => size(bytes),
                [bytes, secs] => (matches!(*bytes, "default" | "none") || size(bytes)) && time(secs),
                _ => false,
            }
        }
        _ => return None,
    };
    (!ok).then_some(match key {
        "updatehostkeys" => "expected yes, no or ask",
        "tcpkeepalive" => "expected yes or no",
        "ipqos" => "expected one or two of none, af11 to af43, cs0 to cs7, ef, le, lowdelay, throughput, reliability or a number",
        _ => "expected default, none, or a size (as 1G) and an optional time",
    })
}

/// Space-separated values, as OpenSSH splits them: a space inside double
/// quotes belongs to its value, and the quotes go.
pub fn words(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    for c in value.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_with(String::new);
            }
            c if c.is_whitespace() && !quoted => out.extend(word.take()),
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    out.extend(word);
    out
}

/// The keywords whose value is a list of words, a command or a forward,
/// which their own reading splits: their quotes stay for it.
pub(super) const SPLIT_LATER: &[&str] = &[
    "userknownhostsfile",
    "globalknownhostsfile",
    "sendenv",
    "setenv",
    "remotecommand",
    "localcommand",
    "proxycommand",
    "localforward",
    "dynamicforward",
    "remoteforward",
    "include",
];

/// The value of `key` (lowercase) as OpenSSH reads a value of one word:
/// double quotes group it and go, `"2201"` is `2201` and `"a b"` is `a b`.
/// A value of several words, and the keywords of [`SPLIT_LATER`], stay as
/// given.
pub(super) fn one_value<'a>(key: &str, value: &'a str) -> std::borrow::Cow<'a, str> {
    if !value.contains('"') || SPLIT_LATER.contains(&key) {
        return std::borrow::Cow::Borrowed(value);
    }
    match words(value).as_slice() {
        [one] => std::borrow::Cow::Owned(one.clone()),
        _ => std::borrow::Cow::Borrowed(value),
    }
}

pub(super) fn unquote(value: &str) -> String {
    let v = value.trim();
    v.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(v).to_string()
}

/// "unknown option", naming the nearest known keyword when one is close.
pub(super) fn unknown(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let best = keywords::known_names()
        .map(|k| (distance(&lower, &k.to_ascii_lowercase()), k))
        .min_by_key(|(d, _)| *d)
        .filter(|(d, _)| *d <= 3);
    match best {
        Some((_, k)) => format!("-o {name}: unknown option; did you mean {k}?"),
        None => format!("-o {name}: unknown option"),
    }
}

/// Levenshtein distance, for suggestions only.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}
