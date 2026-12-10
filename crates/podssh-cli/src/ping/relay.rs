//! The relay leg of `podssh ping` (T-053): for one relay host, the time of
//! each step as `podssh ssh` takes them one after the other (a token, TCP or
//! CONNECT through the proxy, TLS, the WebSocket upgrade, which the relay
//! answers once it reached the target), then WebSocket pings, each carrying
//! its own send time and matched to its pong. The target is `--target`, or
//! `podssh doctor`'s reference, GitHub's SSH port; never the destination,
//! which would see a connection that sends no SSH bytes, and OpenSSH's
//! PerSourcePenalties count that against the relay's shared address.

use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_relay::open::way;
use podssh_relay::relay::Relay;
use podssh_relay::token::{self, MintContext, Origin};
use podssh_ws::{ConnectError, ProxyChoice, RelaySession, Trust};

use super::stats::Summary;

/// The limit on each step, as the relay's own opening has.
const STEP: Duration = Duration::from_secs(20);
/// How long a ping waits for its pong.
const PING_WAIT: Duration = Duration::from_secs(5);
/// The target with no destination: GitHub's SSH port, which the relay
/// allows and `podssh doctor` reaches too.
pub const REFERENCE: (&str, u16) = ("github.com", 22);

/// What one relay host measured.
#[derive(Debug, Default, Clone)]
pub struct Leg {
    pub host: String,
    pub target: String,
    /// Where the token came from, and how long it took (a mint is an HTTPS
    /// request of its own).
    pub token: Option<(&'static str, Duration)>,
    /// `DNS and TCP`, or `CONNECT through PROXY`, and how long it took.
    pub connect: Option<(String, Duration)>,
    pub tls: Option<Duration>,
    pub upgrade: Option<Duration>,
    pub pings: Vec<Duration>,
    /// Pings with no pong within [`PING_WAIT`].
    pub lost: usize,
    /// The target's first byte, from the start of the connect: the whole
    /// way to the target and back, wherever the relay answers its upgrade.
    /// Read only by [`leg_to_first_byte`]; a target that does not speak
    /// first gives none.
    pub first_byte: Option<Duration>,
    pub failed: Option<String>,
}

impl Leg {
    pub fn line(&self) -> String {
        let ms = |d: &Duration| format!("{:.0} ms", d.as_secs_f64() * 1000.0);
        let mut steps = Vec::new();
        if let Some((origin, took)) = &self.token {
            steps.push(format!("token {origin} {}", ms(took)));
        }
        if let Some((how, took)) = &self.connect {
            steps.push(format!("{how} {}", ms(took)));
        }
        if let Some(took) = &self.tls {
            steps.push(format!("TLS {}", ms(took)));
        }
        if let Some(took) = &self.upgrade {
            steps.push(format!("upgrade to {} {}", self.target, ms(took)));
        }
        // Each part that is there, joined: no empty field where no step
        // came before a failure (T-818).
        let mut parts = Vec::new();
        if !steps.is_empty() {
            parts.push(steps.join(", "));
        }
        if let Some(summary) = Summary::of(&self.pings) {
            let lost = if self.lost > 0 { format!(" ({} lost)", self.lost) } else { String::new() };
            parts.push(format!("{} pings: {}{lost}", self.pings.len(), summary.shown()));
        }
        if let Some(why) = &self.failed {
            parts.push(why.clone());
        }
        format!("relay {}: {}", self.host, parts.join("; "))
    }

    pub fn json(&self) -> serde_json::Value {
        let ms = |d: &Duration| (d.as_secs_f64() * 1_000_000.0).round() / 1000.0;
        serde_json::json!({
            "host": self.host,
            "target": self.target,
            "token": self.token.as_ref().map(|(origin, _)| origin),
            "token_ms": self.token.as_ref().map(|(_, d)| ms(d)),
            "connect": self.connect.as_ref().map(|(how, _)| how),
            "connect_ms": self.connect.as_ref().map(|(_, d)| ms(d)),
            "tls_ms": self.tls.as_ref().map(ms),
            "upgrade_ms": self.upgrade.as_ref().map(ms),
            "pings": Summary::of(&self.pings).map(|s| s.json()),
            "pings_lost": self.lost,
            "error": self.failed,
        })
    }
}

/// The trust for the relay: `--ca-file`, else `SSL_CERT_FILE`, else the
/// system's and the built-in roots.
pub fn trust(ca_file: Option<&str>) -> Trust {
    let file = crate::settings::ca_file(ca_file);
    match file {
        Some(file) => Trust::File(file.into()),
        None => Trust::Default,
    }
}

/// Measure `relay` with `count` pings, on a session to `target` that the
/// relay dials in `family` when one is given.
pub async fn leg(relay: &Relay, trust: &Trust, target: (&str, u16), family: Option<u8>, count: usize) -> Leg {
    let query = family.map(|f| format!("?family={f}")).unwrap_or_default();
    leg_with(relay, trust, target, &query, count).await
}

/// [`leg`] with the connect path's query given: `?dial=lazy` for a probe
/// whose target the relay never dials, as it sends no byte (T-608).
pub async fn leg_with(relay: &Relay, trust: &Trust, target: (&str, u16), query: &str, count: usize) -> Leg {
    leg_inner(relay, trust, target, query, count, None).await
}

/// How long [`leg_to_first_byte`] waits for the target's first byte after
/// its pings: an SSH server speaks first, at once.
pub const FIRST_BYTE_WAIT: Duration = Duration::from_secs(3);

/// [`leg`] to a target that speaks first (an SSH server's banner): the
/// leg also says when its first byte came (T-1176). The time to the
/// upgrade does not hold the relay's dial of the target where a relay
/// answers the upgrade before the dial ends; the first byte does.
pub async fn leg_to_first_byte(relay: &Relay, trust: &Trust, target: (&str, u16), count: usize) -> Leg {
    leg_inner(relay, trust, target, "", count, Some(FIRST_BYTE_WAIT)).await
}

async fn leg_inner(
    relay: &Relay,
    trust: &Trust,
    target: (&str, u16),
    query: &str,
    count: usize,
    first: Option<Duration>,
) -> Leg {
    let mut leg = Leg {
        host: podssh_ws::dial::authority(&relay.host, relay.port),
        target: podssh_ws::dial::authority(target.0, target.1),
        ..Leg::default()
    };
    let path = match podssh_relay::relay::forward_path(target.0, target.1) {
        Ok(path) => format!("{path}{query}"),
        Err(why) => {
            leg.failed = Some(why);
            return leg;
        }
    };
    let proxy = ProxyChoice::FromEnvironment;
    let ctx = MintContext { relay, trust, ctx: &podssh_relay::context::of(&proxy), timeout: STEP };
    let mut fresh = false;
    let session = loop {
        let started = Instant::now();
        let token = match token::obtain(&ctx, fresh).await {
            Ok(token) => token,
            Err(e) => {
                let said = format!("the relay token: {}", podssh_ws::text::said(&e));
                // A refusal of strict ECH, said as strict's (T-1275).
                leg.failed = Some(podssh_relay::open::strict_said(&said));
                return leg;
            }
        };
        leg.token = Some((origin(token.origin), started.elapsed()));
        let began = Instant::now();
        match open(&mut leg, relay, trust, &path, token.secret()).await {
            Ok(session) => break (session, began),
            // A cached token that the relay no longer takes: once, a new one;
            // never for a page of the way, which no relay read (T-1274).
            Err(ConnectError::Refused { status: 403, body })
                if token.origin == Origin::Cache && !fresh && way::source(403, &body) == way::Source::Relay =>
            {
                podssh_relay::cache::remove(&token::token_key(relay));
                fresh = true;
            }
            Err(e) => {
                leg.failed = Some(failed(&e));
                return leg;
            }
        }
    };
    let (session, began) = session;
    pings(&mut leg, Arc::new(session), count, first.map(|wait| (began, wait))).await;
    leg
}

/// What a leg that did not open says: a refused upgrade by its source, as
/// every other command says it (`open::way`, T-1274), so a proxy's page is
/// the way's, with no HTML, and never the relay's; any other failure in
/// its own words, a refusal of strict as strict's (T-1275).
fn failed(e: &ConnectError) -> String {
    match e {
        ConnectError::Refused { status, body } => way::upgrade(*status, body),
        e => podssh_relay::open::strict_said(&podssh_ws::text::said(e)),
    }
}

fn origin(origin: Origin) -> &'static str {
    match origin {
        Origin::Environment => "from PODSSH_RELAY_TOKEN",
        Origin::Cache => "cached",
        Origin::Minted => "minted",
        // `--lease-file` or `PODSSH_LEASE_FILE` (T-1202).
        Origin::Lease => "from a lease",
    }
}

/// TCP or CONNECT, TLS and the upgrade, each timed into `leg`. TCP and TLS
/// are the road of every other command (T-1272): sealed where the process's
/// ECH asks for it, and under `PODSSH_ECH=strict` no plain hello where one
/// was to be sealed, whether the token was minted or cached.
async fn open(
    leg: &mut Leg,
    relay: &Relay,
    trust: &Trust,
    path: &str,
    token: &str,
) -> Result<RelaySession, ConnectError> {
    let how = match podssh_ws::dial::proxy_from_env(&relay.host) {
        Ok(Some(proxy)) => {
            format!("{} through {}", proxy.kind.request(), podssh_ws::dial::authority(&proxy.host, proxy.port))
        }
        _ => "DNS and TCP".to_string(),
    };
    let proxy = ProxyChoice::FromEnvironment;
    let opened = podssh_ws::client::open_tls_timed(&relay.host, relay.port, &relay.host, trust, &proxy, STEP)
        .await
        .map_err(|e| match e {
            // The way out's failure, said with the way as before, and as the
            // way's: no upgrade was tried, so none "failed" (T-1290).
            ConnectError::Dial(e) => ConnectError::Ended(format!("{how}: {}", podssh_ws::text::said(&e))),
            other => other,
        })?;
    leg.connect = opened.connect.map(|took| (how, took));
    leg.tls = Some(opened.tls_took);
    let started = Instant::now();
    let host_header = podssh_ws::dial::authority(&relay.host, relay.port);
    let upgrade = podssh_ws::client::upgrade(opened.tls, &host_header, path, token);
    let (tls, pending) = tokio::time::timeout(STEP, upgrade)
        .await
        .map_err(|_| ConnectError::Timeout { step: "the WebSocket upgrade", after: STEP })??;
    leg.upgrade = Some(started.elapsed());
    Ok(RelaySession::over_tls(
        tls,
        opened.peer,
        pending,
        Some(podssh_ws::DEFAULT_IDLE_TIMEOUT),
        podssh_ws::client::WRITE_TIMEOUT,
    ))
}

/// `count` pings, each with its sequence and its send time (nanoseconds
/// since the first) in its payload, matched to its pong.
/// With `first`, the time from its start to the target's first byte is
/// kept, waited for at most its duration after the pings.
async fn pings(leg: &mut Leg, session: Arc<RelaySession>, count: usize, first: Option<(Instant, Duration)>) {
    let reading = session.clone();
    let (heard, first_rx) = tokio::sync::oneshot::channel::<Instant>();
    // Frames must be read for pongs to be heard; the target's bytes go,
    // the time of the first kept.
    let reader = tokio::spawn(async move {
        let mut heard = Some(heard);
        while let Ok(frame) = reading.read_frame().await {
            // 8 is a Close: no byte of the target.
            if frame.opcode != 8 && !frame.payload.is_empty() {
                if let Some(tx) = heard.take() {
                    let _ = tx.send(Instant::now());
                }
            }
        }
    });
    let mut first_rx = Some(first_rx);
    let start = Instant::now();
    for seq in 0..count as u32 {
        let sent = start.elapsed();
        let mut payload = b"podssh-ping".to_vec();
        payload.extend_from_slice(&seq.to_be_bytes());
        payload.extend_from_slice(&(sent.as_nanos() as u64).to_be_bytes());
        if let Err(e) = session.send_ping(&payload).await {
            leg.failed = Some(format!("a ping could not be sent: {}", podssh_ws::text::said(&e)));
            break;
        }
        let deadline = tokio::time::Instant::now() + PING_WAIT;
        loop {
            if let Some((_, at)) = session.take_pongs().into_iter().find(|(p, _)| *p == payload) {
                leg.pings.push(at.saturating_duration_since(start + sent));
                break;
            }
            if tokio::time::timeout_at(deadline, session.pong_arrived()).await.is_err() {
                leg.lost += 1;
                break;
            }
        }
    }
    if leg.pings.is_empty() && leg.failed.is_none() {
        leg.failed = Some(format!("no pong within {} s for any of the {count} pings", PING_WAIT.as_secs()));
    }
    if let (Some((began, wait)), Some(rx)) = (first, first_rx.take()) {
        if let Ok(Ok(at)) = tokio::time::timeout(wait, rx).await {
            leg.first_byte = Some(at.saturating_duration_since(began));
        }
    }
    let _ = session.send_close(1000, "").await;
    reader.abort();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A leg that failed before any step has no empty field (T-818).
    #[test]
    fn a_leg_that_failed_first_says_its_cause_alone() {
        let failed = Leg {
            host: "listed.test:1".into(),
            target: "github.com:22".into(),
            token: None,
            connect: None,
            tls: None,
            upgrade: None,
            pings: Vec::new(),
            lost: 0,
            failed: Some("the relay token: refused".into()),
            first_byte: None,
        };
        assert_eq!(failed.line(), "relay listed.test:1: the relay token: refused");
        let stepped = Leg { tls: Some(Duration::from_millis(12)), ..failed };
        assert_eq!(stepped.line(), "relay listed.test:1: TLS 12 ms; the relay token: refused");
    }
}
