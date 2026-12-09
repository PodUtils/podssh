//! `doctor --probe HOST[:PORT]` (T-1175, GitHub #400): what a prober sees of
//! a relay host. One request as a scanner would make it, with no token and
//! no path but `/`: the status, the headers, the first line of the body, the
//! ALPN that the handshake chose and what ECH did. It measures one request
//! and claims nothing about hiding: a box that ends TLS in front of the host
//! sees what the edge sees, and the line `probe note` says so.

use podssh_ws::dial::ProxyChoice;
use podssh_ws::{ech, Trust, Verdict};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::relay_checks::TIMEOUT;
use super::Report;

/// The port of a host that names none: where a relay serves.
const PORT: u16 = 443;
/// The most of the answer that is read: the head and a first line.
const READ_MOST: usize = 16 * 1024;
/// The longest value shown, and the most headers.
const SHOWN: usize = 80;
const HEADERS_MOST: usize = 24;

/// The line that says what the measurement is not.
const NOTE: &str = "one request with no token, as a prober makes it; a box that ends TLS in front of the host sees \
                    what the edge sees, and nothing here is invisibility";

/// What one request showed.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Seen {
    pub status: String,
    /// Name in lower case and value, in the order sent.
    pub headers: Vec<(String, String)>,
    pub first_line: String,
}

/// `HOST` or `HOST:PORT` as the host and the port; a word that a dial cannot
/// take is refused before any connection.
pub(super) fn target(text: &str) -> Result<(String, u16), String> {
    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => {
            (host, port.parse::<u16>().ok().filter(|p| *p != 0).ok_or_else(|| format!("{port:?} is not a port"))?)
        }
        _ => (text, PORT),
    };
    podssh_ws::names::check_direct_target(host)?;
    Ok((host.to_string(), port))
}

/// `text` cut to `most` characters, with `...` where it was cut.
fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}...", &text[..at]),
        None => text.to_string(),
    }
}

/// The head and the first line of the body of `raw`, as an HTTP/1.x answer.
pub(super) fn parse(raw: &[u8]) -> Result<Seen, String> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n");
    let (head, body) = match end {
        Some(at) => (&raw[..at], &raw[at + 4..]),
        None => (raw, &raw[raw.len()..]),
    };
    let head = String::from_utf8_lossy(head);
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap_or_default();
    if !status.starts_with("HTTP/") {
        return Err(format!("not an HTTP answer: {}", cut(status, 40)));
    }
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), cut(value.trim(), SHOWN)))
        .take(HEADERS_MOST)
        .collect();
    let chunked = headers.iter().any(|(n, v)| n == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked"));
    let body = String::from_utf8_lossy(body);
    let mut text = body.lines().map(str::trim).filter(|l| !l.is_empty());
    // A chunked body starts with the size of its first chunk, not its text.
    if chunked {
        text.next();
    }
    Ok(Seen { status: cut(status, SHOWN), headers, first_line: text.next().map(|l| cut(l, SHOWN)).unwrap_or_default() })
}

/// The lines of `seen`, in the order of the report.
pub(super) fn lines(seen: &Seen) -> Vec<(&'static str, String)> {
    let headers = match seen.headers.is_empty() {
        true => "none".to_string(),
        false => seen.headers.iter().map(|(n, v)| format!("{n}: {v}")).collect::<Vec<_>>().join("; "),
    };
    let first = match seen.first_line.is_empty() {
        true => "an empty body".to_string(),
        false => format!("{:?}", seen.first_line),
    };
    vec![("probe", seen.status.clone()), ("probe headers", headers), ("probe body", first)]
}

/// `--probe`: the probe alone, after this host's section, so that a user who
/// asks what a prober sees waits for no other check.
pub(super) fn only(mut report: Report<'_>, text: &str, trust: &Trust) -> i32 {
    report.section("probe");
    let (host, port) = match target(text) {
        Ok(found) => found,
        Err(why) => {
            report.fail("probe", format!("--probe {why}"));
            return report.finish();
        }
    };
    if podssh_relay::open::offline() {
        report.unknown("probe", crate::doctor::not_attempted());
        return report.finish();
    }
    match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => {
            runtime.block_on(check(&mut report, &host, port, trust));
            runtime.shutdown_background();
        }
        Err(e) => report.fail("probe", format!("could not start the async runtime: {}", podssh_ws::text::said(&e))),
    }
    report.ok("probe note", NOTE);
    report.finish()
}

/// The request and its lines.
async fn check(report: &mut Report<'_>, host: &str, port: u16, trust: &Trust) {
    let proxy = ProxyChoice::FromEnvironment;
    let alpn: [&[u8]; 1] = [b"http/1.1"];
    let opened = podssh_ws::client::open_tls_offering(host, port, host, trust, &proxy, TIMEOUT, &alpn).await;
    let mut tls = match opened {
        Ok((tls, _)) => tls,
        Err(e) => {
            report.fail("probe", format!("the TLS connection to {host}:{port}: {}", podssh_ws::text::said(&e)));
            return;
        }
    };
    let chosen = {
        let (_, connection) = tls.get_ref();
        connection.alpn_protocol().map(|p| String::from_utf8_lossy(p).into_owned())
    };
    let request = format!(
        "GET / HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Mozilla/5.0 (compatible)\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    match read(&mut tls, request.as_bytes()).await {
        Ok(raw) => match parse(&raw) {
            Ok(seen) => lines(&seen).into_iter().for_each(|(name, detail)| report.ok(name, detail)),
            Err(why) => report.fail("probe", why),
        },
        Err(why) => report.fail("probe", format!("{host}:{port}: {why}")),
    }
    let alpn = chosen.unwrap_or_else(|| "none".to_string());
    report.ok("probe tls", format!("ALPN {alpn} (offered http/1.1 alone)"));
    let verdict = super::ech::verdict(host, ech::mode(), ech::outcome(host));
    report.line(
        "probe ech",
        match verdict {
            Verdict::Ok { detail } => Verdict::Ok { detail: format!("ECH: {detail}") },
            other => other,
        },
    );
}

/// Send `request` and read the answer: until the end of the stream, or
/// `READ_MOST` bytes, or the time.
async fn read<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    stream: &mut S,
    request: &[u8],
) -> Result<Vec<u8>, String> {
    let said = |e: std::io::Error| podssh_ws::text::said(&e);
    let work = async {
        stream.write_all(request).await.map_err(said)?;
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];
        while raw.len() < READ_MOST {
            match stream.read(&mut buf).await.map_err(said)? {
                0 => break,
                n => raw.extend_from_slice(&buf[..n]),
            }
        }
        Ok(raw)
    };
    tokio::time::timeout(TIMEOUT, work).await.map_err(|_| "no answer in time".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule: a target is HOST or HOST:PORT, the port 443 by default.
    #[test]
    fn a_target_is_a_host_and_a_port() {
        let table = [
            ("relay.example", Ok(("relay.example", 443))),
            ("relay.example:8443", Ok(("relay.example", 8443))),
            ("relay.example:0", Err("not a port")),
            ("relay.example:http", Err("not a port")),
        ];
        for (text, want) in table {
            match (target(text), want) {
                (Ok((host, port)), Ok((h, p))) => assert_eq!((host.as_str(), port), (h, p), "{text}"),
                (Err(why), Err(says)) => assert!(why.contains(says), "{text}: {why}"),
                (got, want) => panic!("{text}: {got:?} against {want:?}"),
            }
        }
    }

    /// An answer, and the status line, the headers and the first line of its body, or why it is none.
    type Case<'a> = (&'a [u8], Result<(&'a str, &'a [&'a str], &'a str), &'a str>);

    /// One rule: the report of a stand-in with a cover and of one without, and
    /// of an answer that is no HTTP.
    #[test]
    fn the_report_names_the_status_the_headers_and_the_first_line() {
        let cover =
            b"HTTP/1.1 200 OK\r\nServer: nginx\r\nContent-Type: text/html\r\n\r\n<!doctype html>\n<title>Home</title>";
        let bare =
            b"HTTP/1.1 200 OK\r\nContent-Type: text/markdown\r\nTransfer-Encoding: chunked\r\n\r\n1f\r\n# a relay\r\n";
        let table: [Case; 3] = [
            (cover, Ok(("HTTP/1.1 200 OK", &["server: nginx", "content-type: text/html"], "<!doctype html>"))),
            (
                bare,
                Ok(("HTTP/1.1 200 OK", &["content-type: text/markdown", "transfer-encoding: chunked"], "# a relay")),
            ),
            (b"SSH-2.0-x\r\n", Err("not an HTTP answer")),
        ];
        for (raw, want) in table {
            match (parse(raw), want) {
                (Ok(seen), Ok((status, headers, first))) => {
                    assert_eq!(seen.status, status);
                    let shown: Vec<String> = seen.headers.iter().map(|(n, v)| format!("{n}: {v}")).collect();
                    assert_eq!(shown, headers);
                    assert_eq!(seen.first_line, first);
                    assert_eq!(lines(&seen).len(), 3);
                }
                (Err(why), Err(says)) => assert!(why.contains(says), "{why}"),
                (got, want) => panic!("{got:?} against {want:?}"),
            }
        }
    }

    #[test]
    fn a_long_value_is_cut_and_a_missing_head_end_gives_no_body() {
        let long = format!("HTTP/1.1 404 Not Found\r\nX-Long: {}", "a".repeat(200));
        let seen = parse(long.as_bytes()).unwrap();
        assert!(seen.headers[0].1.ends_with("..."), "{:?}", seen.headers);
        assert!(seen.first_line.is_empty());
    }
}
