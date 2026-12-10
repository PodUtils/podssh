//! A TLS road whose TCP step is timed apart (T-1272): `podssh ping`,
//! `podssh relay rank` and a session's rank in its background say the
//! connect and the TLS of a relay host each, and open through the rule of
//! every other road ([`super::open_tls_offering`]: pod-tls's `open`, sealed
//! as the process's `PODSSH_ECH` asks, refused under strict where a plain
//! hello would go), never a TLS over a stream of their own, which no mode
//! seals.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pod_core::{BoxFuture, Connected, Dial, Failure, Target};
use tokio::time::Instant;

use super::{way, ConnectError, RelayStream};
use crate::dial::{self, ProxyChoice};
use crate::tls::Trust;

/// What [`open_tls_timed`] opened, with the time of its last dial.
pub struct Timed {
    pub tls: RelayStream,
    /// The address that the TCP reached (a proxy's, through a proxy).
    pub peer: Option<SocketAddr>,
    /// The last dial's time, from its start to its stream: a road that
    /// dials again (a sealed hello refused, then a plain one) is timed by
    /// the dial that carried the session. `None` where no dial was seen.
    pub connect: Option<Duration>,
    /// From the end of that dial to the end of the handshake.
    pub tls_took: Duration,
}

/// A dialer that keeps the time of its last dial, and is the dialer under it
/// in all else.
struct Clocked {
    inner: Arc<dyn Dial>,
    last: Mutex<Option<(Duration, Instant)>>,
}

impl Clocked {
    fn last(&self) -> Option<(Duration, Instant)> {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn timed(&self, dialed: BoxFuture<'_, Result<Connected, Failure>>) -> Result<Connected, Failure> {
        let started = Instant::now();
        let dialed = dialed.await;
        if dialed.is_ok() {
            *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some((started.elapsed(), Instant::now()));
        }
        dialed
    }
}

impl Dial for Clocked {
    fn label(&self) -> String {
        self.inner.label()
    }

    fn proxy_label(&self, target: &Target) -> Option<String> {
        self.inner.proxy_label(target)
    }

    fn dial<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.timed(self.inner.dial(target, deadline)))
    }

    fn dial_http<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.timed(self.inner.dial_http(target, deadline)))
    }

    fn dial_addrs<'a>(
        &'a self,
        host: &'a str,
        addrs: &'a [SocketAddr],
        deadline: Instant,
    ) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.timed(self.inner.dial_addrs(host, addrs, deadline)))
    }

    fn names_inside(&self) -> bool {
        self.inner.names_inside()
    }
}

/// [`super::open_tls_offering`] with no ALPN, as a relay's upgrade is
/// HTTP/1.1, and the time of its dial apart from its handshake. The read of
/// a name's HTTPS record, where ECH reads one, comes before the dial and is
/// in neither time.
pub async fn open_tls_timed(
    host: &str,
    port: u16,
    server_name: &str,
    trust: &Trust,
    proxy: &ProxyChoice,
    timeout: Duration,
) -> Result<Timed, ConnectError> {
    let clocked = Arc::new(Clocked { inner: Arc::new(dial::dialer(proxy, false)), last: Mutex::new(None) });
    let mut road = way(proxy);
    road.dial = clocked.clone() as Arc<dyn Dial>;
    let started = Instant::now();
    let (tls, peer) = road.open_tls(host, port, server_name, trust, timeout, &[]).await?;
    let (connect, tls_took) = match clocked.last() {
        Some((took, ended)) => (Some(took), ended.elapsed()),
        None => (None, started.elapsed()),
    };
    Ok(Timed { tls, peer, connect, tls_took })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dialer whose dial takes `wait`, then fails, as a test needs no
    /// stream.
    struct Slow(Duration);

    impl Dial for Slow {
        fn label(&self) -> String {
            "slow".into()
        }

        fn dial<'a>(&'a self, _: &'a Target, _: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
            Box::pin(async move {
                tokio::time::sleep(self.0).await;
                Err(Failure::new(pod_core::Stage::Connect, pod_core::Class::Unavailable, "no stream here"))
            })
        }
    }

    /// A failed dial keeps no time, and the clocked dialer is the one under
    /// it in its label and its failure.
    #[tokio::test(start_paused = true)]
    async fn a_failed_dial_keeps_no_time_and_says_the_inner_failure() {
        let clocked = Clocked { inner: Arc::new(Slow(Duration::from_millis(40))), last: Mutex::new(None) };
        let target = Target::new("relay.example.dev", 443);
        let failed = clocked.dial(&target, Instant::now() + Duration::from_secs(1)).await;
        assert!(failed.is_err_and(|f| f.text().contains("no stream here")));
        assert_eq!(clocked.last(), None, "no time for a dial that gave no stream");
        assert_eq!(clocked.label(), "slow");
    }
}
