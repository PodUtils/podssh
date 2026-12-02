//! Opening the TCP connection to the relay: `pod-proxy` of PodUtils/podcrates
//! with podssh's settings ([`settings`]) and podssh's resolver (`pod-dns`, the
//! order of [`crate::resolve`]). Directly, or through an HTTP CONNECT
//! proxy (`http://`, or `https://` with TLS to the proxy itself) or a SOCKS5
//! proxy named by the environment (`https_proxy`, `HTTPS_PROXY`,
//! `all_proxy`, `ALL_PROXY`, minus anything `no_proxy`/`NO_PROXY`
//! excludes), read at each dial.
//!
//! On the hosts podssh is for, the proxy is often the only way out: a direct
//! `connect()` is refused or silently dropped and DNS does not resolve, while
//! the proxy accepts `CONNECT name:443` and resolves the name itself. So an
//! HTTP proxy and a `socks5h://` proxy get the relay's *name*, never an
//! address, and this host needs no DNS. A `socks5://` proxy gets the address
//! that podssh's resolver gives, as curl does.

use std::time::Duration;

use pod_proxy::{Dialer, Environment, Settings};
use tokio::net::TcpStream;

pub use pod_proxy::env::{is_loopback, no_proxy_entry, no_proxy_matches, NO_PROXY_VARS, PROXY_VARS};
pub use pod_proxy::host::{authority, check_name, split_host_port};
pub use pod_proxy::http::parse_status_line;
pub use pod_proxy::{interleave, Carrier, DialError, HttpProxy, Multipath, Proxy, ProxyKind, Stream, ATTEMPT_DELAY};
// The stage of a [`DialError::Timeout`]: the proxy, the connection, the
// resolution.
pub use pod_core::Stage;

use crate::resolve;

/// How to reach the relay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyChoice {
    /// Use the proxy the environment names, if any (the default).
    FromEnvironment,
    /// Connect directly and ignore the environment.
    Direct,
    /// Use this proxy.
    Via(Proxy),
}

/// podssh's settings of the dial for `proxy`: the program in the words of a
/// refusal, its user agent, the unsent bytes of each socket, the attempt
/// delay; the environment of the process read now. Multipath TCP is asked
/// for with `multipath` alone.
pub fn settings(proxy: &ProxyChoice, multipath: bool) -> Settings {
    let proxy = match proxy {
        ProxyChoice::FromEnvironment => pod_proxy::ProxyChoice::FromEnvironment(environment()),
        ProxyChoice::Direct => pod_proxy::ProxyChoice::Direct,
        ProxyChoice::Via(p) => pod_proxy::ProxyChoice::Via(p.clone()),
    };
    let mut settings = Settings::new("podssh", proxy);
    settings.user_agent = Some(user_agent());
    settings.multipath = multipath;
    settings
}

/// `podssh/VERSION`: the `User-Agent` of a CONNECT and of each request.
pub fn user_agent() -> String {
    format!("podssh/{}", env!("CARGO_PKG_VERSION"))
}

/// The proxy variables of the process, read now: a test or a command that
/// sets one sees it at its next dial.
fn environment() -> Environment {
    Environment::read(&|name| std::env::var_os(name))
}

/// The dialer of `proxy`, over podssh's resolver ([`resolve::resolver`]).
/// An `https://` proxy gets TLS to itself with the process's context and
/// the default trust (T-1097): its certificate is checked for its host, as
/// curl checks one; `--ca-file` names the roots of the relay, not of the
/// proxy.
pub fn dialer(proxy: &ProxyChoice, multipath: bool) -> Dialer {
    Dialer::new(settings(proxy, multipath), resolve::resolver())
        .with_proxy_tls(crate::tls::context().clone(), crate::tls::Trust::Default)
}

/// The proxy, if any, the process environment selects for `target_host`. A
/// loopback target never goes through a proxy (as in Go's net/http): the
/// proxy's loopback is not this host's, and podvm measured a proxy answering
/// 405 to `CONNECT 127.0.0.1`. A name that `--relay-addr` or
/// `PODSSH_RELAY_ADDR` pins to loopback addresses alone is such a target too
/// (T-318).
pub fn proxy_from_env(target_host: &str) -> Result<Option<Proxy>, String> {
    environment().proxy_for(target_host, &resolve::pinned(target_host))
}

/// The label of the proxy that `proxy` names when it is an `https://` one
/// (no credentials): for a road whose library dials the proxy itself, in
/// cleartext, and so must refuse it rather than send its CONNECT and its
/// credentials to a TLS port (T-1097). The environment's proxy is the one
/// of a connection of `https://` ([`pod_proxy::Scheme::Https`]), before
/// `NO_PROXY`: such a road names no single target here.
pub fn proxy_over_tls(proxy: &ProxyChoice) -> Option<String> {
    let chosen = match proxy {
        ProxyChoice::Direct => None,
        ProxyChoice::Via(p) => Some(p.clone()),
        ProxyChoice::FromEnvironment => {
            environment().proxy_of(pod_proxy::Scheme::Https).and_then(|given| given.value.as_ref().ok().cloned())
        }
    };
    chosen.filter(|p| p.kind() == ProxyKind::Https).map(|p| p.label())
}

/// Open a TCP connection to `host:port`, through the proxy `proxy` selects.
/// The whole operation (resolution, connect, and the exchange with a proxy)
/// is bounded by `timeout`. An `https://` proxy gives no plain TCP
/// connection: the dial fails with a line that says so (the stage `Proxy`,
/// a setting that cannot be used here), never a CONNECT in cleartext to its
/// TLS port; a caller that can take it asks [`stream`].
pub async fn dial(host: &str, port: u16, proxy: &ProxyChoice, timeout: Duration) -> Result<TcpStream, DialError> {
    dialer(proxy, false).tcp(host, port, timeout).await
}

/// [`dial`], with Multipath TCP asked for (T-172, [`crate::mptcp`]): only a
/// connection with no proxy can carry it, and only Linux makes it. Else, and
/// where the kernel refuses it, the stream is plain TCP, as [`dial`] gives
/// it; the second value says which, and why.
pub async fn dial_multipath(
    host: &str,
    port: u16,
    proxy: &ProxyChoice,
    timeout: Duration,
) -> Result<(TcpStream, Multipath), DialError> {
    dialer(proxy, true).tcp_multipath(host, port, timeout).await
}

/// [`dial`], as a stream of any kind (T-1097): TCP, or the TLS to an
/// `https://` proxy with the tunnel inside it, or a proxy on a Unix socket.
/// A caller that needs the bytes alone, not a socket of its own, takes this
/// form, so that each proxy that the environment can name carries it. Its
/// TCP socket, plain or under the proxy's TLS, already has `TCP_NODELAY`
/// and the unsent bytes of `pod-proxy` ([`settings`]).
pub async fn stream(host: &str, port: u16, proxy: &ProxyChoice, timeout: Duration) -> Result<Stream, DialError> {
    dialer(proxy, false).stream(host, port, timeout).await.map(|(stream, _)| stream)
}

/// [`stream`], with Multipath TCP asked for, as [`dial_multipath`] asks.
pub async fn stream_multipath(
    host: &str,
    port: u16,
    proxy: &ProxyChoice,
    timeout: Duration,
) -> Result<(Stream, Multipath), DialError> {
    dialer(proxy, true).stream(host, port, timeout).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// podssh's words and its user agent: a refusal names podssh.
    #[test]
    fn the_settings_are_podssh_s() {
        let direct = settings(&ProxyChoice::Direct, true);
        assert_eq!((direct.app.as_str(), direct.multipath), ("podssh", true));
        assert_eq!(direct.proxy, pod_proxy::ProxyChoice::Direct);
        assert_eq!(direct.user_agent, Some(format!("podssh/{}", env!("CARGO_PKG_VERSION"))));
        assert_eq!(direct.lowat, Some(pod_proxy::lowat::LOWAT));
        let via = Proxy::parse("socks5h://proxy.example:1080").unwrap();
        let chosen = settings(&ProxyChoice::Via(via.clone()), false);
        assert_eq!((chosen.proxy, chosen.multipath), (pod_proxy::ProxyChoice::Via(via), false));
    }

    /// Only an `https://` proxy is named as one over TLS, by its label with
    /// no credentials; no proxy and the other kinds are not (T-1097).
    #[test]
    fn a_proxy_over_tls_is_named_without_its_credentials() {
        let tls = Proxy::parse("https://user:secret@proxy.example:3129").unwrap();
        let named = proxy_over_tls(&ProxyChoice::Via(tls)).expect("an https:// proxy");
        assert_eq!(named, "https://proxy.example:3129");
        assert!(!named.contains("secret"), "{named}");
        for plain in ["http://proxy.example:3128", "socks5h://proxy.example:1080"] {
            let proxy = Proxy::parse(plain).unwrap();
            assert_eq!(proxy_over_tls(&ProxyChoice::Via(proxy)), None, "{plain}");
        }
        assert_eq!(proxy_over_tls(&ProxyChoice::Direct), None);
    }
}
