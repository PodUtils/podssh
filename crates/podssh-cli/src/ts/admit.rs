//! The node admits its own key to a relay that lists the keys it lets in
//! (T-1141): one `POST /v1/admit` before the node dials, and the same POST
//! again before the admission ends, while the run lasts.
//!
//! A relay of the default fleet takes no key it was not told of: its Worker
//! answers the POST and admits at once, and its middlewares read the Worker's
//! list each minute, so a middleware lets the key in within about two
//! minutes. Until then it closes the node's DERP link with 1008, and the node
//! dials again (`retry_refused`). A relay that a user names may offer the
//! same road on its own host; one that answers 404 or 405 offers none, and the
//! node goes on as before, to be listed by its operator.
//!
//! The key sent is the node's public key, its address on each DERP server; no
//! private key and no auth key leaves the state file here.

use std::io::Write;
use std::time::Duration;

use podssh_ts::config::TsMode;
use podssh_ws::ProxyChoice;

/// The lifetime asked for: long enough that a renewal is rare, short enough
/// that a key whose node stopped leaves the list within the day. The Worker
/// clamps it to 120 s .. 72 h.
pub const ASKED: Duration = Duration::from_secs(6 * 3600);

/// How long one POST may take, connect and answer.
const POST_WAIT: Duration = Duration::from_secs(15);

/// The most of an answer read: the Worker's is about 600 bytes.
const MOST: usize = 16 * 1024;

/// How long a node that its relay closed with 1008 dials again after an
/// admission: the middlewares read the list each 60 s, so two minutes and a
/// margin.
pub const SETTLE: Duration = Duration::from_secs(150);

/// What one POST found.
#[derive(Debug, PartialEq)]
pub enum Admission {
    /// Admitted until `expires` (ms since the epoch), for `ttl`.
    Admitted { expires_ms: u64, ttl: Duration },
    /// The relay offers no admission (404, 405): nothing to do.
    NotOffered,
    /// It failed: the line to say, and the wait the relay asked for.
    Failed { why: String, retry: Option<Duration> },
}

/// The URL that admits a key for `mode`; `None` for a mode with no relay.
/// The default fleet's middlewares and its Worker admit at the Worker, whose
/// list the middlewares read; any other relay at its own host.
pub fn url_for(mode: &TsMode) -> Option<String> {
    let TsMode::Relay { host, port } = mode else { return None };
    let (worker, worker_port) = podssh_ts::config::default_relay_endpoint();
    let fleet = host.eq_ignore_ascii_case(worker)
        || podssh_ts::config::MIDDLEWARES.iter().any(|(name, _)| host.eq_ignore_ascii_case(name));
    let (host, port) = if fleet { (worker, worker_port) } else { (host.as_str(), *port) };
    let shown = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    Some(match port {
        443 => format!("https://{shown}/v1/admit"),
        port => format!("https://{shown}:{port}/v1/admit"),
    })
}

/// The body of the POST: the key as `nodekey:HEX` and the lifetime asked.
pub fn body(node_key: &str, ttl: Duration) -> String {
    serde_json::json!({ "nodeKey": node_key, "ttl": ttl.as_secs() }).to_string()
}

/// Read an answer: its status, its body, its `Retry-After`.
pub fn read(status: u16, body: &[u8], retry_after: Option<&str>) -> Admission {
    let retry = retry_after.and_then(|s| s.trim().parse().ok()).map(Duration::from_secs);
    let said = || {
        serde_json::from_slice::<serde_json::Value>(body).ok().and_then(|v| {
            v["error"].as_str().map(|s| podssh_ws::text::one_line(&s.chars().take(160).collect::<String>()))
        })
    };
    match status {
        200 => {
            let v: serde_json::Value = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(_) => return Admission::Failed { why: "the answer is not JSON".into(), retry: None },
            };
            match (v["admitted"].as_bool(), v["expires"].as_u64(), v["ttlSec"].as_u64()) {
                (Some(true), Some(expires_ms), ttl) => {
                    Admission::Admitted { expires_ms, ttl: Duration::from_secs(ttl.unwrap_or(ASKED.as_secs())) }
                }
                _ => Admission::Failed { why: "the answer does not say the key was admitted".into(), retry: None },
            }
        }
        404 | 405 => Admission::NotOffered,
        status => Admission::Failed {
            why: match said() {
                Some(text) => format!("HTTP {status}: {text}"),
                None => format!("HTTP {status}"),
            },
            retry,
        },
    }
}

/// When to post again: at half the lifetime, so that one failed renewal
/// still leaves time for the next; never sooner than 60 s.
pub fn renew_after(ttl: Duration) -> Duration {
    (ttl / 2).max(Duration::from_secs(60))
}

/// One POST of `node_key` to `url` for `ttl`, through the run's proxy.
pub async fn post(url: &str, node_key: &str, ttl: Duration, proxy: &ProxyChoice) -> Admission {
    let client = podssh_ws::client::getter(proxy);
    let request = pod_proxy::client::Request::new("POST", url)
        .json(body(node_key, ttl))
        .header("Accept", "application/json")
        .max_body(MOST)
        .timeout(POST_WAIT)
        .redirects(0);
    match client.send(request).await {
        Ok(answer) => read(answer.status, &answer.body, answer.header("retry-after")),
        Err(failure) => Admission::Failed { why: podssh_ws::text::one_line(&failure.chain()), retry: None },
    }
}

/// The line that an admission says on stderr.
pub fn line(admission: &Admission) -> Option<String> {
    match admission {
        Admission::Admitted { ttl, .. } => Some(format!(
            "podssh ts: the node's key is admitted to the relay for {} h; a middleware takes it within about 2 minutes.",
            ttl.as_secs() / 3600
        )),
        Admission::NotOffered => None,
        Admission::Failed { why, .. } => Some(format!(
            "podssh ts: the relay did not admit the node's key ({why}); a relay that lists keys refuses it until its operator lists it."
        )),
    }
}

/// Post again before each admission ends, while the run lasts; a failure is
/// said and tried again sooner, as the relay asked or in 5 minutes.
pub async fn renew(
    url: String,
    node_key: String,
    proxy: ProxyChoice,
    first: Duration,
    say: impl Fn(&str) + Send + 'static,
) {
    let mut wait = first;
    loop {
        tokio::time::sleep(wait).await;
        let answer = post(&url, &node_key, ASKED, &proxy).await;
        wait = match &answer {
            Admission::Admitted { ttl, .. } => renew_after(*ttl),
            Admission::NotOffered => return,
            Admission::Failed { retry, .. } => {
                if let Some(text) = line(&answer) {
                    say(&text);
                }
                retry.unwrap_or(Duration::from_secs(300)).clamp(Duration::from_secs(30), Duration::from_secs(3600))
            }
        };
    }
}

/// The admission of a run: its POST before the node starts, said on `err`,
/// then its renewals in the background. Whether the key is admitted, so that
/// a node its relay closes with 1008 dials again while the relay learns it;
/// and the task of the renewals, to stop at the run's end.
pub async fn admit(
    mode: &TsMode,
    state_file: &std::path::Path,
    proxy: &ProxyChoice,
    err: &mut dyn std::io::Write,
) -> (bool, Option<tokio::task::JoinHandle<()>>) {
    let Some(url) = url_for(mode) else { return (false, None) };
    // The state file holds the key; one that is missing is made, as the node makes it.
    let key = match podssh_ts::keys::node_key(state_file).await {
        Ok(key) => key,
        Err(_) => return (false, None),
    };
    let answer = post(&url, &key, ASKED, proxy).await;
    if let Some(text) = line(&answer) {
        let _ = writeln!(err, "{text}");
    }
    let Admission::Admitted { ttl, .. } = answer else { return (false, None) };
    let say = |text: &str| {
        let _ = writeln!(std::io::stderr(), "{text}");
    };
    (true, Some(tokio::spawn(renew(url, key, proxy.clone(), renew_after(ttl), say))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fleet_admits_at_its_worker_and_another_relay_at_itself() {
        let (worker, _) = podssh_ts::config::default_relay_endpoint();
        let relay = |host: &str, port| TsMode::Relay { host: host.into(), port };
        let at_worker = format!("https://{worker}/v1/admit");
        assert_eq!(url_for(&relay(worker, 443)).as_deref(), Some(at_worker.as_str()));
        for (name, port) in podssh_ts::config::MIDDLEWARES {
            assert_eq!(url_for(&relay(&name.to_uppercase(), port)).as_deref(), Some(at_worker.as_str()));
        }
        assert_eq!(url_for(&relay("derp.example", 443)).as_deref(), Some("https://derp.example/v1/admit"));
        assert_eq!(url_for(&relay("::1", 8443)).as_deref(), Some("https://[::1]:8443/v1/admit"));
        assert_eq!(url_for(&TsMode::Tcp), None);
    }

    #[test]
    fn each_answer_reads_as_one_admission() {
        let ok = br#"{"nodeKey":"nodekey:ab","admitted":true,"renewed":false,"expires":1765200000000,"ttlSec":21600}"#;
        let cases: &[(u16, &[u8], Option<&str>, Admission)] = &[
            (200, ok, None, Admission::Admitted { expires_ms: 1_765_200_000_000, ttl: Duration::from_secs(21600) }),
            (
                200,
                b"{\"admitted\":false}",
                None,
                Admission::Failed { why: "the answer does not say the key was admitted".into(), retry: None },
            ),
            (200, b"<html>", None, Admission::Failed { why: "the answer is not JSON".into(), retry: None }),
            (404, b"", None, Admission::NotOffered),
            (405, b"{}", None, Admission::NotOffered),
            (
                429,
                b"{\"admitted\":false,\"error\":\"rate limited\"}",
                Some("60"),
                Admission::Failed { why: "HTTP 429: rate limited".into(), retry: Some(Duration::from_secs(60)) },
            ),
            (503, b"oops", Some("soon"), Admission::Failed { why: "HTTP 503".into(), retry: None }),
        ];
        for (status, body, retry, want) in cases {
            assert_eq!(&read(*status, body, *retry), want, "{status}");
        }
    }

    /// The live road: a throwaway key, for the Worker's shortest lifetime,
    /// admitted by the default relay's Worker. Run by hand, with the network:
    /// `cargo test -p podssh-cli --features ts --lib ts::admit -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn the_default_relay_admits_a_key_live() {
        let raw: [u8; 32] = rand::random();
        let key = format!("nodekey:{}", raw.iter().map(|b| format!("{b:02x}")).collect::<String>());
        let url = url_for(&TsMode::default_relay()).unwrap();
        let answer = post(&url, &key, Duration::from_secs(120), &ProxyChoice::FromEnvironment).await;
        match answer {
            Admission::Admitted { ttl, .. } => assert_eq!(ttl, Duration::from_secs(120)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_body_and_the_renewal() {
        let key = format!("nodekey:{}", "a".repeat(64));
        let sent: serde_json::Value = serde_json::from_str(&body(&key, ASKED)).unwrap();
        assert_eq!(sent["nodeKey"], key.as_str());
        assert_eq!(sent["ttl"], 21600);
        assert_eq!(renew_after(Duration::from_secs(21600)), Duration::from_secs(10800));
        assert_eq!(renew_after(Duration::from_secs(100)), Duration::from_secs(60));
    }
}
