//! One stream of HTTP/2 at the role (T-321), as one request of HTTP/1.1 to
//! the role's own routes on a pipe in memory, which no socket carries. An
//! extended CONNECT with `:protocol websocket` becomes the upgrade of its
//! path, with the client's fields, its token's among them, and a key of
//! this end's, as RFC 8441 sends none (section 5); its 101 becomes a 200,
//! and the frames of RFC 6455 then cross the stream and the pipe as they
//! come, each way waiting for its reader. A refusal of the upgrade, and the
//! answer of a document or of the mint, goes back with its status, its
//! fields but those of one hop, and its body.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use h2::server::SendResponse;
use h2::{Reason, RecvStream};
use http::{HeaderMap, Method};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use crate::serve::Config;

/// The pipe's buffer each way.
const PIPE: usize = 64 * 1024;
/// The largest body of a request taken whole: the mint's is 4 KiB.
const BODY: usize = 64 * 1024;
/// The largest answer of a document, read whole.
const ANSWER: usize = 1 << 20;
/// The longest head of an answer, as a client reads one.
const HEAD: usize = 16 * 1024;
/// How long the role has to answer: its dial of a target comes first.
const ANSWER_WAIT: Duration = Duration::from_secs(30);
/// How long a client has to end its side of a stream after the role ended
/// its own (END_STREAM), before the stream is reset (T-1139).
const END_WAIT: Duration = Duration::from_secs(2);
/// The fields of one hop, which HTTP/2 does not carry (RFC 9113 section
/// 8.2.2).
const HOP: &[&str] = &["connection", "keep-alive", "proxy-connection", "transfer-encoding", "upgrade", "te"];

/// Whether a request that is no CONNECT is one that the role answers whole
/// and then closes: each but the HTTP road's and the probes', which hold
/// their connection as HTTP/1.1 gives it (T-1136: a client of HTTP/2 that
/// does not ask again over HTTP/1.1, as Node's `fetch`, gets each document,
/// the mint and the reverse road's calls here).
fn whole(path: &str) -> bool {
    !(crate::serve::http_road::serves(path) || crate::serve::probe::serves(path))
}

/// Serve the stream of `request`, of a client at `from` that asked for the
/// name `sni`.
pub(super) async fn serve(
    request: http::Request<RecvStream>,
    mut respond: SendResponse<Bytes>,
    cfg: Arc<Config>,
    sni: Option<String>,
    from: Option<IpAddr>,
    exporter: Option<[u8; 32]>,
) {
    let protocol = request.extensions().get::<h2::ext::Protocol>().map(|p| p.as_str().to_ascii_lowercase());
    let connect = request.method() == Method::CONNECT;
    match protocol.as_deref() {
        Some("websocket") if connect => websocket(request, respond, cfg, sni, from, exporter).await,
        Some(_) => refuse(&mut respond, 501, "this relay's extended CONNECT takes websocket alone"),
        None if connect => refuse(&mut respond, 405, "this relay is no proxy: a CONNECT names websocket in :protocol"),
        None if whole(request.uri().path()) => document(request, respond, cfg, sni, from, exporter).await,
        // The HTTP road's one-POST form, on this one stream (T-622).
        None if request.method() == Method::POST && crate::serve::http_road::one::serves(request.uri().path()) => {
            super::one::serve(request, respond, cfg, sni, from, exporter).await
        }
        // Asked for again over HTTP/1.1, which a client of HTTP/2 does at once.
        None => respond.send_reset(Reason::HTTP_1_1_REQUIRED),
    }
}

/// An answer of this end's own: `status`, and `words` as a body of text.
pub(super) fn refuse(respond: &mut SendResponse<Bytes>, status: u16, words: &str) {
    let head = http::Response::builder().status(status).header(http::header::CONTENT_TYPE, "text/plain; charset=utf-8");
    let Ok(head) = head.body(()) else { return respond.send_reset(Reason::INTERNAL_ERROR) };
    if let Ok(mut send) = respond.send_response(head, false) {
        let _ = send.send_data(Bytes::from(format!("{words}\n")), true);
    }
}

/// The client's fields of `headers` as lines of HTTP/1.1, but for those of
/// one hop and of `skip`; a value that is not text is left out.
pub(super) fn fields(head: &mut String, headers: &HeaderMap, skip: &[&str]) {
    for (name, value) in headers {
        let name = name.as_str();
        if HOP.contains(&name) || skip.contains(&name) {
            continue;
        }
        if let Ok(value) = value.to_str() {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
    }
}

/// The upgrade of HTTP/1.1 that the extended CONNECT of `parts` asks for.
fn upgrade_head(parts: &http::request::Parts) -> Result<String, (u16, &'static str)> {
    let authority = parts.uri.authority().ok_or((400, "an extended CONNECT names its :authority"))?;
    let target = parts.uri.path_and_query().ok_or((400, "an extended CONNECT names its :path"))?;
    let key = podssh_ws::handshake::generate_key().map_err(|_| (500, "relay: no entropy for the upgrade's key"))?;
    let mut head = format!(
        "GET {target} HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: {key}\r\n"
    );
    fields(&mut head, &parts.headers, &["host", "sec-websocket-key", "content-length"]);
    head.push_str("\r\n");
    Ok(head)
}

/// `request` to the role's routes, served in a task of its own as a
/// connection of the listener is: the pipe's other end, once the request
/// went in.
pub(super) async fn route(
    request: Vec<u8>,
    cfg: Arc<Config>,
    sni: Option<String>,
    from: Option<IpAddr>,
    exporter: Option<[u8; 32]>,
) -> Option<DuplexStream> {
    let (inner, mut outer) = tokio::io::duplex(PIPE);
    tokio::spawn(crate::serve::serve_tls(inner, cfg, sni, from, exporter));
    outer.write_all(&request).await.ok()?;
    Some(outer)
}

/// The head of the role's answer on `pipe`: its status, the bytes read,
/// and where the head ends in them.
pub(super) async fn read_head(pipe: &mut DuplexStream) -> Option<(u16, Vec<u8>, usize)> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    let read = async {
        loop {
            if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                return Some(at + 4);
            }
            if buf.len() > HEAD {
                return None;
            }
            let n = pipe.read(&mut chunk).await.ok()?;
            if n == 0 {
                return None;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
    };
    let end = tokio::time::timeout(ANSWER_WAIT, read).await.ok()??;
    let (status, _, _) = podssh_ws::http::parse_head(&String::from_utf8_lossy(&buf[..end])).ok()?;
    Some((status, buf, end))
}

/// The extended CONNECT of `request`: the upgrade at the role, and then
/// the session's bytes both ways.
async fn websocket(
    request: http::Request<RecvStream>,
    mut respond: SendResponse<Bytes>,
    cfg: Arc<Config>,
    sni: Option<String>,
    from: Option<IpAddr>,
    exporter: Option<[u8; 32]>,
) {
    let (parts, body) = request.into_parts();
    let accept = accept_of(&parts.headers);
    let keyed = accept.is_some();
    let head = match upgrade_head(&parts) {
        Ok(head) => head,
        Err((status, why)) => return refused(&mut respond, keyed, status, why),
    };
    let Some(mut pipe) = route(head.into_bytes(), cfg, sni, from, exporter).await else {
        return refused(&mut respond, keyed, 502, "relay: the upgrade reached no route");
    };
    let Some((status, buf, end)) = read_head(&mut pipe).await else {
        return refused(&mut respond, keyed, 502, "relay: no answer to the upgrade");
    };
    if status != 101 {
        if keyed {
            return respond.send_reset(REFUSAL);
        }
        return answer(&mut pipe, buf, respond).await;
    }
    let Ok(opened) = opened(accept.as_deref()) else { return };
    let Ok(send) = respond.send_response(opened, false) else { return };
    let mut stream = podssh_ws::h2_road::duplex(send, body);
    // The role's first frames may have come with its 101.
    if end < buf.len() && stream.write_all(&buf[end..]).await.is_err() {
        return;
    }
    if !carried(stream, pipe).await {
        // undici before 8.12.0 keeps its side open after the role's
        // END_STREAM, and says no close until the stream ends; a reset with
        // no error ends it, once the role's last frames had their time.
        respond.send_reset(Reason::NO_ERROR);
    }
}

/// The reset that refuses an extended CONNECT of a client that sent a key.
const REFUSAL: Reason = Reason::CANCEL;

/// A refusal of an extended CONNECT: `status` and `words`, or a reset before
/// any header where the client sent `Sec-WebSocket-Key` (T-1143). undici
/// before 8.12.0 (Node 26.7) drops a status other than 200 there and settles
/// nothing after it, so its socket waits until its own timeout; a reset
/// fails its opening at once. A WebSocket of a browser or of Node says no
/// status to its caller anyway; a client of RFC 8441 sends no key, and keeps
/// the status and the words, podssh's own among them.
fn refused(respond: &mut SendResponse<Bytes>, keyed: bool, status: u16, words: &str) {
    if keyed {
        return respond.send_reset(REFUSAL);
    }
    refuse(respond, status, words)
}

/// The session's bytes both ways until the role's side ends; then the
/// stream's END_STREAM, and the client's end within [`END_WAIT`]: `true`
/// where the client ended its side, as RFC 8441's ending of a stream asks.
async fn carried(stream: podssh_ws::h2_road::Stream, pipe: DuplexStream) -> bool {
    let (mut from_client, mut to_client) = tokio::io::split(stream);
    let (mut from_role, mut to_role) = tokio::io::split(pipe);
    let mut up = tokio::spawn(async move {
        let _ = tokio::io::copy(&mut from_client, &mut to_role).await;
        let _ = to_role.shutdown().await;
    });
    let down = async {
        let _ =
            tokio::io::copy_buf(&mut tokio::io::BufReader::with_capacity(PIPE, &mut from_role), &mut to_client).await;
        let _ = to_client.shutdown().await;
    };
    tokio::pin!(down);
    tokio::select! {
        // The client ended first: the role's side ends after it, as before.
        _ = &mut up => {
            (&mut down).await;
            return true;
        }
        () = &mut down => {}
    }
    let ended = tokio::time::timeout(END_WAIT, &mut up).await.is_ok();
    up.abort();
    ended
}

/// The `Sec-WebSocket-Accept` of the client's `Sec-WebSocket-Key`, where an
/// extended CONNECT sends one (T-1139). RFC 8441 (section 5) does without
/// both, and the role's upgrade takes a key of its own; but undici before
/// 8.12.0, the WebSocket of Node 26.7 and its neighbours, checks the accept
/// over HTTP/2 too, and fails a 200 that lacks it with a bare `TypeError`. A
/// client of the RFC ignores the field.
fn accept_of(headers: &HeaderMap) -> Option<String> {
    let key = headers.get("sec-websocket-key")?.to_str().ok()?.trim();
    (!key.is_empty() && key.len() <= 64).then(|| podssh_ws::handshake::accept_key(key))
}

/// The 200 of an extended CONNECT that the role took, with `accept` where
/// the client sent a key.
fn opened(accept: Option<&str>) -> http::Result<http::Response<()>> {
    let mut answer = http::Response::builder().status(200);
    if let Some(accept) = accept {
        answer = answer.header("sec-websocket-accept", accept);
    }
    answer.body(())
}

/// A document's GET, or the mint's POST, whose body comes whole first.
async fn document(
    request: http::Request<RecvStream>,
    mut respond: SendResponse<Bytes>,
    cfg: Arc<Config>,
    sni: Option<String>,
    from: Option<IpAddr>,
    exporter: Option<[u8; 32]>,
) {
    let (parts, mut body) = request.into_parts();
    let Some(authority) = parts.uri.authority().map(|a| a.to_string()) else {
        return refuse(&mut respond, 400, "a request names its :authority");
    };
    let target = parts.uri.path_and_query().map(|p| p.as_str().to_string()).unwrap_or_else(|| "/".into());
    let Some(sent) = taken(&mut body).await else {
        return refuse(&mut respond, 413, "a body of 64 KiB at most, whole within 30 s");
    };
    let mut head = format!("{} {target} HTTP/1.1\r\nHost: {authority}\r\n", parts.method);
    fields(&mut head, &parts.headers, &["host", "content-length"]);
    if !sent.is_empty() || parts.method == Method::POST {
        head.push_str(&format!("Content-Length: {}\r\n", sent.len()));
    }
    head.push_str("\r\n");
    let mut request = head.into_bytes();
    request.extend_from_slice(&sent);
    let Some(mut pipe) = route(request, cfg, sni, from, exporter).await else {
        return refuse(&mut respond, 502, "relay: the request reached no route");
    };
    answer(&mut pipe, Vec::new(), respond).await
}

/// A request's body whole, [`BODY`] at most, within [`ANSWER_WAIT`].
async fn taken(body: &mut RecvStream) -> Option<Vec<u8>> {
    let mut sent = Vec::new();
    let read = async {
        while let Some(chunk) = body.data().await {
            let chunk = chunk.ok()?;
            let _ = body.flow_control().release_capacity(chunk.len());
            sent.extend_from_slice(&chunk);
            if sent.len() > BODY {
                return None;
            }
        }
        Some(())
    };
    tokio::time::timeout(ANSWER_WAIT, read).await.ok()??;
    Some(sent)
}

/// The role's answer on `pipe`, `buffered` its first bytes, given back on
/// the stream whole.
pub(super) async fn answer(pipe: &mut DuplexStream, buffered: Vec<u8>, mut respond: SendResponse<Bytes>) {
    let read = tokio::time::timeout(ANSWER_WAIT, podssh_ws::http::read_response(pipe, buffered, ANSWER)).await;
    let Ok(Ok(answer)) = read else { return refuse(&mut respond, 502, "relay: its answer did not come whole") };
    let mut head = http::Response::builder().status(answer.status);
    for (name, value) in &answer.headers {
        if HOP.contains(&name.as_str()) || name == "content-length" {
            continue;
        }
        head = head.header(name.as_str(), value.as_str());
    }
    let Ok(head) = head.body(()) else { return respond.send_reset(Reason::INTERNAL_ERROR) };
    let body = Bytes::from(answer.body);
    let Ok(mut send) = respond.send_response(head, body.is_empty()) else { return };
    if !body.is_empty() {
        let _ = send.send_data(body, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 8441 sends no key: the role's upgrade gets one of this end's, the
    /// client's fields but those of one hop, and the path with its query.
    #[test]
    fn the_upgrade_of_a_connect_holds_its_path_its_name_its_token_and_a_key() {
        let request = http::Request::builder()
            .method(Method::CONNECT)
            .uri("https://relay.example:443/connect/github.com/22?dial=lazy")
            .header("x-relay-token", "t0ken")
            .header("sec-websocket-version", "13")
            .header("te", "trailers")
            .body(())
            .unwrap();
        let (parts, ()) = request.into_parts();
        let head = upgrade_head(&parts).unwrap();
        let parsed = podssh_ws::http::request::parse_request(head.as_bytes()).unwrap();
        assert_eq!((parsed.method.as_str(), parsed.target.as_str()), ("GET", "/connect/github.com/22?dial=lazy"));
        assert_eq!(parsed.header("host"), Some("relay.example:443"));
        assert_eq!(parsed.header("x-relay-token"), Some("t0ken"));
        assert!(parsed.header("te").is_none(), "{head}");
        let key = podssh_ws::server::check_upgrade(&parsed).expect("an upgrade that RFC 6455 takes");
        assert_eq!(key.len(), 24);
        for path in ["/health", "/v1/mint", "/llms.txt", "/v1/pair", "/v1/status/p-a", "/nonexistent"] {
            assert!(whole(path), "{path}");
        }
        assert!(!whole("/v1/http/open/h/22") && !whole("/v1/probe/drip"));
    }

    /// T-1139: a key of the client's gets its accept in the 200 (RFC 6455's
    /// example), for undici before 8.12.0; no key, no field.
    #[test]
    fn a_connect_with_a_key_gets_its_accept() {
        let mut headers = HeaderMap::new();
        assert_eq!(accept_of(&headers), None);
        assert!(opened(None).unwrap().headers().get("sec-websocket-accept").is_none());
        headers.insert("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==".parse().unwrap());
        let accept = accept_of(&headers);
        assert_eq!(accept.as_deref(), Some("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
        let answer = opened(accept.as_deref()).unwrap();
        assert_eq!(answer.status(), 200);
        assert_eq!(answer.headers()["sec-websocket-accept"], "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }
}
