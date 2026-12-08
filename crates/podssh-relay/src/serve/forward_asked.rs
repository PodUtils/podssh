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
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port: u16 = port.parse().ok().filter(|p| *p != 0)?;
    if host.is_empty() || host.contains('/') {
        return None;
    }
    // Digits and dots are an IPv4 address of four parts: `127.1`, which a
    // resolver may read as 127.0.0.1, is a bad target, as the default relay
    // refuses it (T-1136).
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') && host.parse::<std::net::Ipv4Addr>().is_err() {
        return None;
    }
    let mut asked = Asked { host: host.to_string(), port, family: None, lazy: false, precheck: Duration::ZERO };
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
