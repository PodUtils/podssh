//! The target and the options of a request-target `/connect/...` of the
//! forward road (T-169), as the contract writes them (T-1136, T-1140).

use std::time::Duration;

use super::PRECHECK_CAP;

/// What `/connect/` was asked: the target and its options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub host: String,
    pub port: u16,
    pub family: Option<u8>,
    pub lazy: bool,
    pub precheck: Duration,
}

/// The target and options of a request-target `/connect/<host>/<port>?...`;
/// an IPv6 literal comes bare or in brackets.
pub fn asked(target: &str) -> Option<Asked> {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let rest = path.strip_prefix("/connect/")?;
    // `[v6]:PORT` and `HOST:PORT` in one segment, as the contract takes them.
    let (host, port) = match rest.rsplit_once('/') {
        Some(split) => split,
        None => match rest.strip_prefix('[').and_then(|r| r.split_once("]:")) {
            Some(bracketed) => bracketed,
            None if rest.matches(':').count() == 1 => rest.split_once(':')?,
            None => return None,
        },
    };
    let port: u16 = port.parse().ok().filter(|p| *p != 0)?;
    let host = host_of(host)?;
    let mut asked = Asked { host, port, family: None, lazy: false, precheck: Duration::ZERO };
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key {
            "family" => asked.family = value.parse().ok().filter(|f| *f == 4 || *f == 6),
            "dial" => asked.lazy = value == "lazy",
            // A value that is not a number is 0, as the default relay reads it.
            "precheck" => asked.precheck = Duration::from_millis(value.parse().unwrap_or(0)).min(PRECHECK_CAP),
            _ => {}
        }
    }
    Some(asked)
}

/// The host of a target as the default relay takes one (T-1136, T-1143): in
/// brackets, or with a colon, an IPv6 literal with no zone (`[not-an-ip]`,
/// `[fe80::1%eth0]` and `1::2::3` are no names); else a name of letters,
/// digits, dots and hyphens; and a host of digits and dots, or one that
/// starts `0x`, an IPv4 address of four parts in its plain form, as `127.1`,
/// `2130706433`, `0177.0.0.1` and `0x7f.0.0.1` are read as addresses by some
/// resolvers.
fn host_of(raw: &str) -> Option<String> {
    let bracketed = raw.starts_with('[') || raw.ends_with(']');
    if bracketed || raw.contains(':') {
        let inner = raw.strip_prefix('[').and_then(|r| r.strip_suffix(']')).unwrap_or(raw);
        if bracketed && !(raw.starts_with('[') && raw.ends_with(']')) {
            return None;
        }
        return inner.parse::<std::net::Ipv6Addr>().is_ok().then(|| inner.to_ascii_lowercase());
    }
    let named = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'-';
    let edge = |b: Option<&u8>| b.is_some_and(u8::is_ascii_alphanumeric);
    if raw.len() > 253 || !raw.bytes().all(named) || !edge(raw.as_bytes().first()) || !edge(raw.as_bytes().last()) {
        return None;
    }
    let numeric = raw.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if (numeric || raw.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("0x")))
        && raw.parse::<std::net::Ipv4Addr>().is_err()
    {
        return None;
    }
    Some(raw.to_string())
}
