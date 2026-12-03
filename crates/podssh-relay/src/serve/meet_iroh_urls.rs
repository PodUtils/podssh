//! The URLs by which a client of iroh's relay protocol v3 names this role
//! (T-1122). From v3 on, a client signs its challenge together with the URL
//! that it dialed, and the relay checks the signature against its own URLs,
//! so that a signature that one relay saw cannot be replayed at another.
//! The role takes the names that it holds, set once at its start (the DNS
//! names of its certificate, the name of `--acme`, `--resume-host`), and a
//! name of the request (its SNI, its `Host`) only where that name is one of
//! those or one label under a wildcard of them: a name that the request
//! alone gave would let a relay replay here a signature for its own name.
//! With no name (a bare address), the role offers v2 and v1 alone, as
//! iroh-relay's own server does with no relay URL.

use std::sync::{PoisonError, RwLock};

use iroh_base::RelayUrl;
use iroh_relay::server::RelayUrls;

/// At most this many names: a signature that fails is checked against each
/// URL of each name.
const MOST_NAMES: usize = 16;

/// The names and the ports of the role, as the start set them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    /// In lower case with no trailing dot; `*.zone` for a wildcard of the
    /// certificate, which a request's name fills.
    names: Vec<String>,
    /// The ports beside the default ones: the listener's.
    ports: Vec<u16>,
}

/// The names of this process's role: one role serves iroh's protocol.
static NAMES: RwLock<Names> = RwLock::new(Names { names: Vec::new(), ports: Vec::new() });

/// Hold `names` from now on: each handshake after this reads them.
pub fn set(names: Names) {
    *NAMES.write().unwrap_or_else(PoisonError::into_inner) = names;
}

/// The names held now.
pub fn current() -> Names {
    NAMES.read().unwrap_or_else(PoisonError::into_inner).clone()
}

impl Names {
    /// The names of `given` that a URL can hold, each once and at most
    /// [`MOST_NAMES`], and the ports of `ports` but 0. A text that is no
    /// name (an empty one, one with a port or a path) is skipped.
    pub fn new(given: impl IntoIterator<Item = String>, ports: impl IntoIterator<Item = u16>) -> Names {
        let mut names = Vec::new();
        for name in given.into_iter().filter_map(|name| normal(&name)) {
            if !names.contains(&name) && names.len() < MOST_NAMES {
                names.push(name);
            }
        }
        let mut kept = Vec::new();
        for port in ports {
            if port != 0 && !kept.contains(&port) {
                kept.push(port);
            }
        }
        Names { names, ports: kept }
    }

    /// Whether the role holds no name: v3 is not offered.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The names, as the start's line says them.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// `asked`, a name of the request, where it is one of these names or one
    /// label under a wildcard of them; else none.
    fn held(&self, asked: &str) -> Option<String> {
        let asked = normal(asked).filter(|asked| !asked.starts_with("*."))?;
        let under = |zone: &str| {
            let label = asked.strip_suffix(zone).and_then(|rest| rest.strip_suffix('.'));
            label.is_some_and(|label| !label.is_empty() && !label.contains('.'))
        };
        let held = self.names.iter().any(|name| *name == asked || name.strip_prefix("*.").is_some_and(under));
        held.then_some(asked)
    }

    /// The URLs of the role for one request whose TLS asked for `sni` and
    /// whose head names `host`: each name that it holds, by `https` and
    /// `http` (the cleartext road), at the default port and at each of its
    /// ports. None where it holds no name for this request: v3 is then not
    /// offered.
    pub fn urls(&self, sni: Option<&str>, host: Option<&str>) -> Option<RelayUrls> {
        let mut hosts: Vec<String> = Vec::new();
        let mut ports = self.ports.clone();
        // The request's own name first: a good signature names it.
        if let Some((name, port)) = host.and_then(authority)
            && let Some(name) = self.held(&name)
        {
            hosts.push(name);
            if let Some(port) = port.filter(|port| !ports.contains(port)) {
                ports.push(port);
            }
        }
        if let Some(name) = sni.and_then(|sni| self.held(sni)).filter(|name| !hosts.contains(name)) {
            hosts.push(name);
        }
        for name in self.names.iter().filter(|name| !name.starts_with("*.")) {
            if !hosts.contains(name) {
                hosts.push(name.clone());
            }
        }
        let mut urls = Vec::new();
        for host in &hosts {
            for scheme in ["https", "http"] {
                urls.push(format!("{scheme}://{host}/"));
                urls.extend(ports.iter().map(|port| format!("{scheme}://{host}:{port}/")));
            }
        }
        let parsed = urls.iter().filter_map(|url| url.parse::<RelayUrl>().ok());
        RelayUrls::new(parsed.filter(|url| url.signature_canonical().is_some())).ok()
    }
}

/// `name` in lower case with no trailing dot, where a URL can hold it as its
/// host alone: a DNS name, an address, or `*.` and a DNS name of two labels
/// or more.
fn normal(name: &str) -> Option<String> {
    let name = name.trim().trim_end_matches('.').to_ascii_lowercase();
    let (wild, rest) = match name.strip_prefix("*.") {
        Some(rest) => (true, rest),
        None => (false, name.as_str()),
    };
    // A port is no part of a name, also the default one, which the URL drops.
    let bracketed = rest.starts_with('[') && rest.ends_with(']');
    if rest.is_empty() || rest.contains(['/', '?', '#', '@', '*']) || (rest.contains(':') && !bracketed) {
        return None;
    }
    let url: RelayUrl = format!("https://{rest}/").parse().ok()?;
    if url.port().is_some() || url.path() != "/" {
        return None;
    }
    let host = url.host_str()?.to_string();
    let address = host.starts_with('[') || host.parse::<std::net::Ipv4Addr>().is_ok();
    match wild {
        false => Some(host),
        true if !address && host.contains('.') => Some(format!("*.{host}")),
        true => None,
    }
}

/// The name and the port of a `Host` header, `NAME[:PORT]` or
/// `[ADDRESS][:PORT]`; none for a text that is no authority.
fn authority(host: &str) -> Option<(String, Option<u16>)> {
    let url: RelayUrl = format!("http://{}/", host.trim()).parse().ok()?;
    if url.path() != "/" || !url.username().is_empty() {
        return None;
    }
    Some((url.host_str()?.to_string(), url.port()))
}
