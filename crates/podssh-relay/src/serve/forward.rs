//! `GET /connect/<host>/<port>`, served (T-169): the token, the policy, the
//! dial before the upgrade, then binary frames both ways with the contract's
//! limits and close codes (`docs/relay.md`, "Errors and close codes"). Each
//! write waits for the reader on the other side, so no queue grows without a
//! bound: a slow client slows the target's reads, as TCP would (T-336). The
//! dial goes through the host's proxy when one is set (T-457, `egress`).
//! The road with the resumable layer (T-173, `layer`) dials and pumps each
//! of its links with the same functions. The client's Close shuts the
//! target's writing side, and the target's bytes still go to the client
//! until it closes or is silent for 15 s, as the contract says (T-671); a
//! link of the layer ends at its client's Close, as its session outlives it.
//! Each session counts its payload each way for its token's key, which its
//! end charges, and a key whose budget for today is spent is refused before
//! the dial (T-636, `usage`).

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use podssh_ws::frame;
use podssh_ws::http::request::{self, Request};
use podssh_ws::server;
use podssh_ws::session::RelaySession;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::Instant;

use super::egress::{self, Missed, Plan};
use super::policy::shown;
use super::said::Of;
use super::usage::{self, Meter};
use super::{answer, Config};

/// The longest wait of `?precheck` for the target's first bytes, as the
/// default relay clamps it (measured 2026-10-01).
const PRECHECK_CAP: Duration = Duration::from_millis(400);
/// How often the limits are looked at.
const TICK: Duration = Duration::from_millis(500);

/// The wait for the client's Close after the role's own (T-826).
const CLOSE_WAIT: Duration = Duration::from_secs(2);

/// The largest client frame that the session reads, so that one past the
/// contract's `max_frame_bytes` gets the contract's Close, `1009 frame larger
/// than 262144 bytes`, where the reader of `pod-ws` closes with `1002` and no
/// reason (T-1136): four times the contract's frame. A frame past this one
/// still gets `pod-ws`'s close, until it says 1009 itself (COORD-169).
const OVERSIZE_READ: usize = 4 * frame::FORWARD_MAX_FRAME;

/// The contract's Close of a client frame past `max_frame_bytes`.
fn oversize() -> String {
    format!("frame larger than {} bytes", frame::FORWARD_MAX_FRAME)
}

// The target and options of a path, apart for the length of this file.
#[path = "forward_asked.rs"]
mod asked_of;
pub use asked_of::{asked, Asked};

/// Serve one `/connect/` request on `stream`, `pending` the bytes that came
/// after its head, of a client at `from`, whom its lines name (T-1016).
pub async fn connect<S>(mut stream: S, head: Request, pending: Vec<u8>, cfg: Arc<Config>, from: Option<IpAddr>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // A token of one session is spent here, whatever the upgrade's end, so
    // that a hop that read it in cleartext has no second use (T-326).
    // The header, else the query (T-1133), as the contract and the Worker take it.
    let token_ok = super::token_of(&head).is_some_and(|t| cfg.tokens.take(&t, super::tokens::now_ms()));
    // Each refusal is a line of its client, with its target once it is read
    // (T-1050); the path's target is the client's words, as the line shows.
    let client = Of::client(from);
    if !token_ok {
        return answer(&mut stream, cfg.refused(&client, 403, "forward: missing or wrong token", None)).await;
    }
    // The token's key, and its budget, before anything is dialed (T-636).
    let meter = match usage::meter_of(&cfg, &head) {
        Ok(meter) => meter,
        Err(why) => return answer(&mut stream, cfg.refused(&client, 403, &format!("forward: {why}"), None)).await,
    };
    let Some(asked) = asked(&head.target) else {
        let why = format!("{}: the path is /connect/HOST/PORT", head.target);
        return answer(&mut stream, request::refusal(400, &why, &[])).await;
    };
    let target = shown(&asked.host, asked.port);
    let of = client.to(&target);
    // A bad target by its form, before any name resolves (T-1140).
    if let Some(why) = cfg.policy.bad_target(&asked.host, asked.port) {
        return answer(&mut stream, cfg.refused(&of, 400, &format!("forward: {why}"), None)).await;
    }
    // A GET with no upgrade asks no resolver, as the default relay: an IPv6
    // address with no route out is its 502, any other its 426 (T-1140).
    if !server::asks_upgrade(&head) {
        if asked.host.parse::<std::net::IpAddr>().is_ok() || asked.family == Some(6) {
            if let Err(refused) = cfg.policy.plan(&asked.host, asked.port, asked.family, &cfg.egress).await {
                let said = cfg.refused(&of, refused.status(), &refused.answer(), refused.logged());
                return answer(&mut stream, said).await;
            }
        }
        if let Err(refused) = server::check_upgrade(&head) {
            return answer(&mut stream, refused.answer()).await;
        }
    }
    let plan = match cfg.policy.plan(&asked.host, asked.port, asked.family, &cfg.egress).await {
        Ok(plan) => plan,
        Err(refused) => {
            let said = cfg.refused(&of, refused.status(), &refused.answer(), refused.logged());
            return answer(&mut stream, said).await;
        }
    };
    // The upgrade after the target and its policy, as the default relay
    // checks them (T-1136): a GET with no upgrade learns of a bad target
    // (400), a token or a policy (403) or no route (502) before its 426.
    let key = match server::check_upgrade(&head) {
        Ok(key) => key,
        Err(refused) => return answer(&mut stream, refused.answer()).await,
    };
    let mut early = Vec::new();
    let dialed = if asked.lazy {
        None
    } else {
        match dial(&asked.host, &plan, &cfg).await {
            Ok(mut tcp) => {
                if !asked.precheck.is_zero() {
                    let mut buf = vec![0u8; 16 * 1024];
                    if let Ok(Ok(n)) = tokio::time::timeout(asked.precheck, tcp.read(&mut buf)).await {
                        early.extend_from_slice(&buf[..n]);
                    }
                }
                Some(tcp)
            }
            // A proxy's refusal too: the role's 502, with the proxy's status.
            Err(why) => {
                let why = format!("relay: {}", egress::cannot_reach(&target, &why));
                // Its cause is a line on stdout too, as the manual says (T-816).
                cfg.event_of(&of, &format!("refused 502 {}", why.trim_start_matches("relay: ")));
                return answer(&mut stream, request::refusal(502, &why, &[])).await;
            }
        }
    };
    if stream.write_all(&server::switching(&key)).await.is_err() {
        return;
    }
    cfg.event_of(&of, "upgrade");
    // The client's Close is answered once the target's bytes are over.
    let session = Arc::new(server::session(stream, pending, None).holding_close_answer());
    session.set_receive_cap(OVERSIZE_READ);
    let lazy = dialed.is_none();
    let tcp = match dialed {
        Some(tcp) => tcp,
        // `?dial=lazy`: the target is dialed once the client's first bytes come.
        None => match first_then_dial(&session, &asked.host, &plan, &cfg).await {
            Ok((tcp, first)) => {
                let mut tcp = tcp;
                if tcp.write_all(&first).await.is_err() {
                    let _ = session.send_close(1011, "write failed: the target took no bytes").await;
                    return;
                }
                meter.up(first.len());
                tcp
            }
            Err(Some(why)) => {
                let _ = session.send_close(1011, &format!("connect failed: {why}")).await;
                return;
            }
            Err(None) => return,
        },
    };
    let after = AfterClose::Drains { idle: cfg.limits.half_closed, gone: cfg.limits.gone, spoke: lazy };
    pump(session, tcp.into_split(), early, cfg, after, meter, of).await;
}

/// The target `host` by `plan`, within the dial's limit in all; `Err` holds
/// the client's words. The owner hears a proxy's fault, with where the
/// proxy is, on the role's line.
pub(super) async fn dial(host: &str, plan: &Plan, cfg: &Config) -> Result<TcpStream, String> {
    match egress::dial(host, plan, &cfg.egress, &cfg.policy.ipv6, cfg.limits.connect).await {
        Ok((tcp, _)) => {
            // A slow target's unsent bytes, as a slow client's (T-336).
            super::sockets::bound_unsent(&tcp);
            Ok(tcp)
        }
        Err(Missed { said, line }) => {
            if let Some(line) = line {
                cfg.event(&format!("proxy: {line}"));
            }
            Err(said)
        }
    }
}

/// `?dial=lazy`: wait for the client's first payload, then dial. `Err(None)`
/// when the client went first.
async fn first_then_dial<S>(
    session: &RelaySession<S>,
    host: &str,
    plan: &Plan,
    cfg: &Config,
) -> Result<(TcpStream, Vec<u8>), Option<String>>
where
    S: AsyncRead + AsyncWrite,
{
    loop {
        let f = session.read_frame().await.map_err(|_| None)?;
        match f.opcode {
            frame::OPCODE_BINARY | frame::OPCODE_CONTINUATION if f.payload.len() > frame::FORWARD_MAX_FRAME => {
                let _ = session.send_close(1009, &oversize()).await;
                return Err(None);
            }
            frame::OPCODE_BINARY | frame::OPCODE_CONTINUATION if !f.payload.is_empty() => {
                return dial(host, plan, cfg).await.map(|tcp| (tcp, f.payload)).map_err(Some);
            }
            frame::OPCODE_CLOSE => {
                let _ = session.send_close(1000, "client closed before the target was dialed").await;
                return Err(None);
            }
            _ => {}
        }
    }
}

/// How a session ended, and the Close that says so.
enum End {
    /// The client's Close: the target's writing side is shut.
    Client,
    /// Nothing more can be said to the client.
    Gone,
    Close(u16, String),
}

/// What the client's Close does to the target's way to the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AfterClose {
    /// It ends the session, answered by the reader: a link of the layer,
    /// whose session goes on without it.
    Ends,
    /// The target's bytes go on until it closes, or is silent for `idle`
    /// after its last byte or the Close; for `gone` once the client let its
    /// connection go, or where it said nothing before (`spoke`: it did before
    /// the pump). The session's Close is the answer (`docs/relay.md`, "The
    /// forward path", T-671). Its session holds the answer
    /// ([`RelaySession::holding_close_answer`]).
    Drains { idle: Duration, gone: Duration, spoke: bool },
}

/// The words of a Close after the client's, when the target was silent for
/// `idle`: the contract's, `client half-closed, target idle for 24h`, or
/// `client gone, target idle for 15s`.
pub(super) fn half_closed(client: &str, idle: Duration) -> String {
    let secs = idle.as_secs();
    let idle = if secs > 0 && secs.is_multiple_of(3600) { format!("{}h", secs / 3600) } else { format!("{secs}s") };
    format!("client {client}, target idle for {idle}")
}

/// Bytes both ways between the client and the target's two halves until one
/// side ends or a limit is met. The target is a TCP connection, or a link's
/// end of the resumable layer (T-173); `after`, what the client's Close does;
/// `meter`, the payload of each way for its key, charged at the end (T-636);
/// `of`, the client and the target that its lines name (T-1016).
pub(super) async fn pump<S, R, W>(
    session: Arc<RelaySession<S>>,
    (mut from_target, mut to_target): (R, W),
    early: Vec<u8>,
    cfg: Arc<Config>,
    after: AfterClose,
    meter: Meter,
    of: Of,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    let said = cfg.clone();
    let started = Instant::now();
    let moved = Arc::new(AtomicU64::new(0));
    // A session from here: a refusal, or a target out of reach, is none.
    meter.start();
    let meter = Arc::new(meter);
    // The time of the last payload, in ms after the start: keepalives and
    // pings do not count, as on the default relay.
    let heard = Arc::new(AtomicU64::new(0));
    let spoke = AtomicBool::new(matches!(after, AfterClose::Drains { spoke: true, .. }));
    let limits = cfg.limits.clone();
    let cap = limits.bytes;
    let stamp = |heard: &AtomicU64| heard.store(started.elapsed().as_millis() as u64, Ordering::SeqCst);

    let up = {
        let (session, moved, heard, meter) = (session.clone(), moved.clone(), heard.clone(), meter.clone());
        let (of, spoke) = (&of, &spoke);
        async move {
            loop {
                let f = match session.read_frame().await {
                    Ok(f) => f,
                    Err(_) => return End::Gone,
                };
                match f.opcode {
                    frame::OPCODE_BINARY | frame::OPCODE_CONTINUATION => {
                        if f.payload.is_empty() {
                            continue;
                        }
                        spoke.store(true, Ordering::SeqCst);
                        if f.payload.len() > frame::FORWARD_MAX_FRAME {
                            return End::Close(1009, oversize());
                        }
                        let take = charge(&moved, f.payload.len(), cap);
                        if let Err(e) = to_target.write_all(&f.payload[..take]).await {
                            return End::Close(1011, format!("write failed: {}", podssh_ws::text::said(&e)));
                        }
                        meter.up(take);
                        stamp(&heard);
                        if take < f.payload.len() {
                            return End::Close(1009, "session byte cap".into());
                        }
                    }
                    frame::OPCODE_CLOSE => {
                        cfg.event_of(of, &format!("close {}", close_code(&f.payload)));
                        let _ = to_target.shutdown().await;
                        // The silence after it is counted from here.
                        stamp(&heard);
                        return End::Client;
                    }
                    _ => return End::Close(1003, "text frames are not accepted".into()),
                }
            }
        }
    };
    let down = {
        let (session, moved, heard, meter) = (session.clone(), moved.clone(), heard.clone(), meter.clone());
        async move {
            if !early.is_empty() {
                let take = charge(&moved, early.len(), cap);
                if session.send_binary(&early[..take]).await.is_err() {
                    return End::Gone;
                }
                meter.down(take);
                stamp(&heard);
                if take < early.len() {
                    return End::Close(1009, "session byte cap".into());
                }
            }
            let mut buf = vec![0u8; 16 * 1024]; // one TLS record (T-670): 64 KiB waits 524 ms at 1 Mbit/s
            loop {
                let n = match from_target.read(&mut buf).await {
                    Ok(0) => return End::Close(1000, "target closed".into()),
                    Ok(n) => n,
                    Err(e) => return End::Close(1011, format!("target read failed: {}", podssh_ws::text::said(&e))),
                };
                let take = charge(&moved, n, cap);
                if session.send_binary(&buf[..take]).await.is_err() {
                    return End::Gone;
                }
                meter.down(take);
                stamp(&heard);
                if take < n {
                    return End::Close(1009, "session byte cap".into());
                }
            }
        }
    };
    let limit = {
        let (session, moved, heard) = (session.clone(), moved.clone(), heard.clone());
        async move {
            let mut kept = Instant::now();
            loop {
                tokio::time::sleep(TICK).await;
                let idle = started.elapsed().saturating_sub(Duration::from_millis(heard.load(Ordering::SeqCst)));
                if idle >= limits.idle {
                    return End::Close(1001, "idle timeout".into());
                }
                if started.elapsed() >= limits.session {
                    return End::Close(1001, "session time cap".into());
                }
                if moved.load(Ordering::SeqCst) >= limits.bytes {
                    return End::Close(1009, "session byte cap".into());
                }
                if kept.elapsed() >= limits.keepalive {
                    // An empty binary frame, which the client skips.
                    let _ = session.send_binary(&[]).await;
                    kept = Instant::now();
                }
            }
        }
    };
    // The way down and the limits outlive the client's Close.
    tokio::pin!(down, limit);
    let end = tokio::select! {
        end = up => end,
        end = &mut down => end,
        end = &mut limit => end,
    };
    let end = match (end, after) {
        // The target's writing side is shut; its answer still comes.
        (End::Client, AfterClose::Drains { idle, gone, .. }) => {
            let silent = async |client: &str, idle| {
                until_quiet(started, &heard, idle).await;
                End::Close(1000, half_closed(client, idle))
            };
            let quiet = async {
                if spoke.load(Ordering::SeqCst) {
                    tokio::select! {
                        end = silent("half-closed", idle) => return end,
                        () = let_go(&session) => {}
                    }
                }
                silent("gone", gone).await
            };
            tokio::select! {
                end = &mut down => end,
                end = &mut limit => end,
                end = quiet => end,
            }
        }
        (end, _) => end,
    };
    // How each session ended is a line, on each road (T-816): a client of
    // HTTP/2 ends its stream with no Close frame of its own.
    let words = match &end {
        End::Client => "end client".to_string(),
        End::Gone => "end gone: the client went with no Close".to_string(),
        End::Close(code, why) => format!("end close {code} {why}"),
    };
    said.event_of(&of, &words);
    if let End::Close(code, why) = end
        && session.send_close(code, &why).await.is_ok()
    {
        closing(&session).await;
    }
    // The session's one charge, at its end; a drop of this task charges it
    // too, as the meter's last holder goes.
    meter.settle();
}

/// The closing handshake after the role's Close: what the client still
/// sends is read until it lets the connection go, within [`CLOSE_WAIT`]. A
/// socket closed with bytes unread resets the connection, and a reset can
/// take the Close with it, so that the client saw a lost link where the
/// role said why (T-826: `1009 session byte cap` read as a broken pipe). A
/// client can still write after its own Close, until it reads the role's,
/// so its Close does not end the read either.
async fn closing<S: AsyncRead + AsyncWrite + Send + 'static>(session: &RelaySession<S>) {
    let _ = tokio::time::timeout(CLOSE_WAIT, let_go(session)).await;
}

/// Until the client let its connection go.
async fn let_go<S: AsyncRead + AsyncWrite>(session: &RelaySession<S>) {
    while session.read_frame().await.is_ok() {}
}

/// The bytes of `n` that the session's cap still takes, charged at once:
/// each pump stops at the cap itself, as the limits' tick of 500 ms would
/// let a fast target carry any amount past it (T-732).
fn charge(moved: &AtomicU64, n: usize, cap: u64) -> usize {
    let mut now = moved.load(Ordering::SeqCst);
    loop {
        let take = (n as u64).min(cap.saturating_sub(now));
        match moved.compare_exchange(now, now + take, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return take as usize,
            Err(seen) => now = seen,
        }
    }
}

/// Until nobody was `heard` for `idle`: the target's last byte, or the
/// client's Close, each in ms after `started`.
async fn until_quiet(started: Instant, heard: &AtomicU64, idle: Duration) {
    loop {
        // After the Close, only the target's bytes move `heard`.
        let due = started + Duration::from_millis(heard.load(Ordering::SeqCst)) + idle;
        if Instant::now() >= due {
            return;
        }
        tokio::time::sleep_until(due).await;
    }
}

/// The code of a Close's payload, 1005 for none.
fn close_code(payload: &[u8]) -> u16 {
    if payload.len() >= 2 {
        u16::from_be_bytes([payload[0], payload[1]])
    } else {
        1005
    }
}

#[cfg(test)]
#[path = "forward_tests.rs"]
mod tests;
