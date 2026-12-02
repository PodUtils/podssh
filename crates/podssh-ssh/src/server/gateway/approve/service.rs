//! The gateway's calls to the approval service (T-1087), and the words that
//! the client is shown. `POST BASE/login` asks once for a login; `GET
//! BASE/wait/REQUEST?timeout=25` waits for the operator, again and again
//! until the hold ends. Each call carries `Authorization: Bearer TOKEN`, and
//! no line ever holds the token: an error of the exchange quotes no header.
//!
//! The service is `https://` through `HTTPS_PROXY` where it is set, with the
//! system's trust, as each other call of podssh is; `http://` only to an
//! address of the loopback, a service on the gateway's own host.

use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use podssh_ws::{ProxyChoice, Trust};
use russh::keys::PublicKey;
use serde_json::json;
use tokio::time::Instant;
use zeroize::Zeroizing;

use super::{printable, Arrival, Decision, Pending};

/// The longest answer read.
pub const MOST_BODY: usize = 64 << 10;

/// The time limit of a login's call.
pub const LOGIN_LIMIT: Duration = Duration::from_secs(15);

/// How long one wait asks the service to hold, and what the call may take
/// beyond it.
pub const POLL: u64 = 25;
const POLL_SLACK: Duration = Duration::from_secs(10);

/// The least time between two waits, for a service that answers at once.
const POLL_LEAST: Duration = Duration::from_secs(1);

/// The failures in a row that end a wait; a pause between them.
const FAILS: usize = 3;
const FAIL_PAUSE: Duration = Duration::from_secs(2);

/// One call's answer: its HTTP status and its body.
pub type Calling<'a> = Pin<Box<dyn Future<Output = Result<(u16, Vec<u8>), String>> + Send + 'a>>;

/// The approval service: a call of `method` to `path` under its base, with
/// `body`, within `limit`. `Err` is one line that names no secret.
pub trait Service: Send + Sync {
    fn call<'a>(&'a self, method: &'static str, path: &'a str, body: Option<&'a [u8]>, limit: Duration) -> Calling<'a>;
    /// Where it is, for a line: its scheme and host alone.
    fn shown(&self) -> String;
}

/// The service at an `https://` URL (or `http://` on the loopback).
pub struct Https {
    host: String,
    port: u16,
    tls: bool,
    /// The path under which `login` and `wait/` are, with no `/` at its end.
    base: String,
    token: Zeroizing<String>,
    trust: Trust,
}

impl Https {
    /// The service at `url` with the bearer `token`; `Err` says what is
    /// wrong with the URL, never the token.
    pub fn new(url: &str, token: Zeroizing<String>) -> Result<Https, String> {
        let token = Zeroizing::new(token.trim().to_string());
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("the token is empty, or holds a space or a byte that is not printable ASCII".into());
        }
        let lower = url.get(..8).unwrap_or(url).to_ascii_lowercase();
        let (tls, rest) = if lower.starts_with("https://") {
            (true, &url[8..])
        } else if lower.starts_with("http://") {
            (false, &url[7..])
        } else {
            return Err(format!("{url:?}: give the service's https:// URL"));
        };
        let end = rest.find('/').unwrap_or(rest.len());
        let (authority, path) = rest.split_at(end);
        if authority.contains('@') || path.contains(['?', '#']) {
            return Err(format!("{url:?}: give https://HOST[:PORT]/PATH, with no user, query or fragment"));
        }
        if path.bytes().any(|b| !b.is_ascii_graphic()) {
            return Err(format!("{url:?}: the path holds a space or a byte that is not printable ASCII"));
        }
        let (host, port) = podssh_ws::dial::split_host_port(authority).map_err(|why| format!("{url:?}: {why}"))?;
        let port = port.unwrap_or(if tls { 443 } else { 80 });
        if port == 0 {
            return Err(format!("{url:?}: port 0"));
        }
        podssh_ws::names::check_target(&host).map_err(|why| format!("{url:?}: the host {why}"))?;
        // In clear only to this host: the token and each grant cross no
        // network unsealed.
        if !tls && !host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
            return Err(format!("{url:?}: http:// only to an address of the loopback; give https://"));
        }
        let base = path.trim_end_matches('/').to_string();
        Ok(Https { host, port, tls, base, token, trust: Trust::Default })
    }

    /// The `Host` header: the port where it is not the scheme's own.
    fn host_header(&self) -> String {
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        match (self.tls, self.port) {
            (true, 443) | (false, 80) => host,
            (_, port) => format!("{host}:{port}"),
        }
    }

    async fn exchange(
        &self,
        method: &'static str,
        path: &str,
        body: Option<&[u8]>,
        limit: Duration,
    ) -> Result<(u16, Vec<u8>), String> {
        let target = format!("{}/{path}", self.base);
        let bearer = Zeroizing::new(format!("Bearer {}", self.token.as_str()));
        let mut headers: Vec<(&str, &str)> = vec![("Authorization", bearer.as_str()), ("Accept", "application/json")];
        if body.is_some() {
            headers.push(("Content-Type", "application/json"));
        }
        let host = self.host_header();
        let body = body.unwrap_or_default();
        let shown = self.shown();
        let answer = if self.tls {
            let proxy = ProxyChoice::FromEnvironment;
            let mut tls = podssh_ws::client::open_tls(&self.host, self.port, &self.host, &self.trust, &proxy, limit)
                .await
                .map_err(|e| format!("{shown}: {}", podssh_ws::text::said(&e)))?;
            podssh_ws::http::exchange(&mut tls, method, &host, &target, &headers, body, MOST_BODY).await
        } else {
            let mut tcp = tokio::net::TcpStream::connect((self.host.as_str(), self.port))
                .await
                .map_err(|e| format!("{shown}: {}", podssh_ws::text::said(&e)))?;
            podssh_ws::http::exchange(&mut tcp, method, &host, &target, &headers, body, MOST_BODY).await
        };
        let answer = answer.map_err(|e| format!("{shown}: {}", podssh_ws::text::said(&e)))?;
        Ok((answer.status, answer.body))
    }
}

impl Service for Https {
    fn call<'a>(&'a self, method: &'static str, path: &'a str, body: Option<&'a [u8]>, limit: Duration) -> Calling<'a> {
        let shown = self.shown();
        Box::pin(async move {
            match tokio::time::timeout(limit, self.exchange(method, path, body, limit)).await {
                Ok(answer) => answer,
                Err(_) => Err(format!("{shown} did not answer within {} s", limit.as_secs())),
            }
        })
    }

    fn shown(&self) -> String {
        let scheme = if self.tls { "https" } else { "http" };
        format!("{scheme}://{}/...", self.host_header())
    }
}

/// Seconds since 1970 now.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The body of `POST login`: the machine where the login names one, the
/// login name, the lane, the key that signed (none for a login with no
/// key), and the client as the gateway saw it.
pub fn login_body(target: Option<&str>, user: &str, arrival: &Arrival, key: Option<&PublicKey>) -> String {
    let key = key.and_then(|key| {
        let mut bare = key.clone();
        bare.set_comment("");
        bare.to_openssh().ok()
    });
    let user: String = user.chars().take(256).collect();
    let body = json!({
        "target": target,
        "user": user,
        "lane": arrival.lane.word(),
        "key": key,
        "client": {
            "ip": arrival.client.map(|ip| ip.to_canonical().to_string()),
            "version": arrival.version,
        },
    });
    body.to_string()
}

/// Ask the service for a login.
pub async fn login(service: &dyn Service, body: &str) -> Result<Decision, String> {
    let (status, answer) = service.call("POST", "login", Some(body.as_bytes()), LOGIN_LIMIT).await?;
    Decision::read(status, &answer, now())
}

/// How a wait ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Waited {
    Decided(Decision),
    /// The hold ended with the request still pending.
    Held,
}

/// Wait for `request` until `until()`, which may move later while it waits:
/// one call after another, each held by the service up to [`POLL`] s.
/// A call that fails is tried again after a pause, [`FAILS`] times in a row
/// at most; `Err` then, as no failure ever lets anyone in.
pub async fn wait(
    service: &dyn Service,
    request: &str,
    until: &(dyn Fn() -> Instant + Sync),
) -> Result<Waited, String> {
    let mut failed = 0;
    loop {
        let left = until().saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(Waited::Held);
        }
        let hold = left.as_secs().clamp(1, POLL);
        let path = format!("wait/{request}?timeout={hold}");
        let began = Instant::now();
        let answer = service.call("GET", &path, None, Duration::from_secs(hold) + POLL_SLACK).await;
        let read = answer.and_then(|(status, body)| Decision::read(status, &body, now()));
        match read {
            Ok(Decision::Pending(_)) => {
                failed = 0;
                let pause = POLL_LEAST.saturating_sub(began.elapsed());
                tokio::time::sleep_until((Instant::now() + pause).min(until())).await;
            }
            Ok(decided) => return Ok(Waited::Decided(decided)),
            Err(why) => {
                failed += 1;
                if failed >= FAILS {
                    return Err(why);
                }
                tokio::time::sleep_until((Instant::now() + FAIL_PAUSE).min(until())).await;
            }
        }
    }
}

/// The words of a pending request, a line each, ended by `end` (`\r\n` on a
/// pty): who waits, the URL that the operator opens, and how long it waits.
/// `key` is the fingerprint of the key that signed; none for a login with
/// no key, whose approval holds for its connection alone.
pub fn message(label: &str, pending: &Pending, key: Option<&str>, target: Option<&str>, hold: Duration) -> Vec<String> {
    let on = target.map_or("the machine that the operator picks".to_string(), |t| printable(t, 64));
    let who = match key {
        Some(key) => format!("key {key}"),
        None => "this connection (no key)".to_string(),
    };
    let after = match key {
        Some(_) => "if this ends first, run the same command again once approved",
        None => "an approval holds for this connection alone",
    };
    vec![
        format!("{label}: approval needed for {who} on {on}."),
        format!("{label}: the operator opens {} (code {}).", pending.url, pending.code),
        format!("{label}: waiting up to {} s; {after}.", hold.as_secs()),
    ]
}

/// The line of a wait that let nobody in.
pub fn refused(label: &str, why: &Refusal) -> String {
    let said = |words: &str, why: &str| match why {
        "" => format!("{label}: {words}"),
        why => format!("{label}: {words}: {why}"),
    };
    match why {
        Refusal::Denied(why) => format!("{}.", said("denied", why)),
        Refusal::Unknown(why) => format!("{}.", said("refused", why)),
        Refusal::Expired(why) => format!("{}; run the same command again.", said("the request expired", why)),
        Refusal::Held(hold) => {
            format!("{label}: no approval within {} s; run the same command again once approved.", hold.as_secs())
        }
        Refusal::Failed => format!("{label}: the approval service did not answer; run the same command again."),
        Refusal::Upstream => {
            format!("{label}: approved, but the machine did not let the gateway in; run the same command again.")
        }
    }
}

/// Why a pending session let nobody in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Denied(String),
    Unknown(String),
    Expired(String),
    /// The hold ended.
    Held(Duration),
    /// The service failed, or answered what does not read.
    Failed,
    /// The grant came, and its upstream did not let the gateway in.
    Upstream,
}

impl Refusal {
    /// The refusal of a decision that is not a grant; None for a grant or a
    /// request still pending.
    pub fn of(decision: &Decision) -> Option<Refusal> {
        match decision {
            Decision::Denied(why) => Some(Refusal::Denied(why.clone())),
            Decision::Unknown(why) => Some(Refusal::Unknown(why.clone())),
            Decision::Expired(why) => Some(Refusal::Expired(why.clone())),
            Decision::Granted(_) | Decision::Pending(_) => None,
        }
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
