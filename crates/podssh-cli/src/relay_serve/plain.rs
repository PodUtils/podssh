//! `--http-listen ADDR:PORT` of `podssh relay serve` (T-1133): a listener of
//! cleartext HTTP, port 80 most often, that its owner asks for (rule 2,
//! exception 1). It answers two things alone: `/generate_204`, the probe of
//! a captive portal that Tailscale's report asks of a DERP server's port 80
//! (`CanPort80`) and iroh's of a relay, with the answer to its challenge;
//! and to each other request a redirect to the same name and path over
//! HTTPS. No route of the role, no token and no body is read here.

use std::sync::Arc;
use std::time::Duration;

use podssh_ws::http::request::{self, read_request};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

use crate::exitmap::sysexits::EX_UNAVAILABLE;
use crate::relay_settings::Refusal;

/// The connections served at once; one more waits.
const AT_ONCE: usize = 256;
/// How long a client has to send its request's head.
const HEAD_WAIT: Duration = Duration::from_secs(10);

/// The listener of `text`, `ADDR:PORT` as `--listen` reads it, bound now,
/// before the role gives up its capabilities: a port that is taken is 69.
pub(super) fn bind(text: &str) -> Result<std::net::TcpListener, Refusal> {
    let at = super::args::listen_of(text)
        .map_err(|r| Refusal { message: r.message.replacen("--listen", "--http-listen", 1), ..r })?;
    std::net::TcpListener::bind(&at).map_err(|e| Refusal {
        message: format!("--http-listen {at}: cannot listen: {}", podssh_ws::text::said(&e)),
        code: EX_UNAVAILABLE,
    })
}

/// Serve `listener` in the runtime, until the process ends.
pub(super) fn spawn(listener: std::net::TcpListener) -> Result<String, String> {
    let at = listener.local_addr().map_err(|e| podssh_ws::text::said(&e))?;
    // DERP's document names the captive portal's check on this port (T-1145).
    let _ = podssh_relay::serve::spec_doc::roads::PORT_80.set(at.port());
    listener.set_nonblocking(true).map_err(|e| podssh_ws::text::said(&e))?;
    let listener = tokio::net::TcpListener::from_std(listener).map_err(|e| podssh_ws::text::said(&e))?;
    let slots = Arc::new(Semaphore::new(AT_ONCE));
    tokio::spawn(async move {
        loop {
            let Ok(slot) = slots.clone().acquire_owned().await else { return };
            let Ok((mut tcp, _)) = listener.accept().await else {
                // Most often the descriptors spent: a pause, not a spin.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            tokio::spawn(async move {
                let _slot = slot;
                let mut read = Vec::new();
                // The probe keeps its connection for the next request, as derper's port 80
                // does (T-1147); any other answer ends it.
                while let Ok(Ok((mut head, rest))) = tokio::time::timeout(HEAD_WAIT, read_request(&mut tcp, read)).await
                {
                    // `GET http://host/generate_204`, as hyper's client sends it (T-1146).
                    podssh_relay::serve::absolute::to_origin_form(&mut head);
                    let keep = kept(&head);
                    if tcp.write_all(&reply(&head, keep)).await.is_err() || !keep {
                        break;
                    }
                    read = rest;
                }
                let _ = tcp.shutdown().await;
            });
        }
    });
    Ok(format!("/generate_204 and a redirect to HTTPS on {at}"))
}

/// Whether the connection of `head` stays for its next request (T-1147): the
/// probe of HTTP/1.1, GET or HEAD with no body, that asks no close.
fn kept(head: &request::Request) -> bool {
    let path = head.target.split('?').next().unwrap_or_default();
    let closes =
        head.header("connection").is_some_and(|c| c.split(',').any(|w| w.trim().eq_ignore_ascii_case("close")));
    let body = head.header("content-length").is_some_and(|l| l.trim() != "0") || head.has("transfer-encoding");
    path == podssh_relay::serve::meet::NO_CONTENT_PATH
        && head.minor == 1
        && matches!(head.method.as_str(), "GET" | "HEAD")
        && !closes
        && !body
}

/// [`answer`], with no `Connection: close` where the connection stays.
fn reply(head: &request::Request, keep: bool) -> Vec<u8> {
    let said = answer(head);
    match (keep, String::from_utf8(said)) {
        (true, Ok(text)) => text.replace("Connection: close\r\n", "").into_bytes(),
        (_, Ok(text)) => text.into_bytes(),
        (_, Err(e)) => e.into_bytes(),
    }
}

/// The answer of `head`: the probe's 204, or a redirect to HTTPS (308, so
/// that a client keeps its method); a request with no name of a host is 400.
pub(super) fn answer(head: &request::Request) -> Vec<u8> {
    let path = head.target.split('?').next().unwrap_or_default();
    if path == podssh_relay::serve::meet::NO_CONTENT_PATH {
        return podssh_relay::serve::meet::no_content(head);
    }
    let Some(name) = head.header("host").and_then(name_of) else {
        return request::refusal(400, "no Host to send to HTTPS", &[]);
    };
    let target = if head.target.starts_with('/') { head.target.as_str() } else { "/" };
    format!("HTTP/1.1 308 Permanent Redirect\r\nLocation: https://{name}{target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        .into_bytes()
}

/// The name of a `Host`, with no port: letters, digits, `.` and `-`, or an
/// address in brackets; none for any other text.
fn name_of(host: &str) -> Option<&str> {
    let host = host.trim();
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.parse::<u16>().is_ok() && (name.ends_with(']') || !name.contains(':')) => name,
        _ => host,
    };
    let bracketed = name.starts_with('[') && name.ends_with(']');
    let fits =
        |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-') || (bracketed && matches!(b, b':' | b'[' | b']'));
    (!name.is_empty() && name.len() <= 255 && name.bytes().all(fits)).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(target: &str, host: Option<&str>, challenge: Option<&str>) -> request::Request {
        let mut headers = Vec::new();
        if let Some(host) = host {
            headers.push(("host".to_string(), host.to_string()));
        }
        if let Some(challenge) = challenge {
            headers.push(("x-tailscale-challenge".to_string(), challenge.to_string()));
        }
        request::Request { method: "GET".into(), target: target.into(), minor: 1, headers }
    }

    /// The probe is 204 with its challenge's answer; each other path goes
    /// to HTTPS at the same name and path; a request of no name is 400.
    #[test]
    fn the_probe_is_answered_and_each_other_request_goes_to_https() {
        let probe = String::from_utf8(answer(&head("/generate_204", Some("a.example"), Some("ts_abc")))).unwrap();
        assert!(
            probe.starts_with("HTTP/1.1 204 ") && probe.contains("X-Tailscale-Response: response ts_abc"),
            "{probe}"
        );
        let table = [
            ("/x?y=1", Some("mw.example:80"), "Location: https://mw.example/x?y=1\r\n"),
            ("/", Some("[2001:db8::1]:80"), "Location: https://[2001:db8::1]/\r\n"),
            ("*", Some("mw.example"), "Location: https://mw.example/\r\n"),
        ];
        for (target, host, location) in table {
            let said = String::from_utf8(answer(&head(target, host, None))).unwrap();
            assert!(said.starts_with("HTTP/1.1 308 ") && said.contains(location), "{target}: {said}");
        }
        for host in [None, Some("a b"), Some("evil.example\r\nX: y"), Some("")] {
            let said = String::from_utf8(answer(&head("/", host, None))).unwrap();
            assert!(said.starts_with("HTTP/1.1 400 "), "{host:?}: {said}");
        }
    }

    /// T-1147: the probe of HTTP/1.1 keeps its connection, with no close in
    /// its answer; a redirect, a close asked, HTTP/1.0 or a body end it.
    #[test]
    fn the_probe_keeps_its_connection_and_each_other_answer_ends_it() {
        let probe = head("/generate_204", Some("a.example"), None);
        assert!(kept(&probe));
        assert!(!String::from_utf8(reply(&probe, true)).unwrap().contains("Connection: close"));
        let mut closing = probe.clone();
        closing.headers.push(("connection".into(), "keep-alive, Close".into()));
        let mut old = probe.clone();
        old.minor = 0;
        let mut posted = probe.clone();
        posted.headers.push(("content-length".into(), "3".into()));
        for other in [head("/x", Some("a.example"), None), closing, old, posted] {
            assert!(!kept(&other), "{other:?}");
            assert!(String::from_utf8(reply(&other, false)).unwrap().contains("Connection: close"), "{other:?}");
        }
    }
}
