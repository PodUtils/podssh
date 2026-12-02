//! The first line of a connection to an approval gateway (T-1087), read
//! before russh reads a byte. The service's WebSocket lane opens its TCP
//! connection with a line that the gateway's via key signs:
//!
//! ```text
//! PODSSH-VIA v1 <target> <client-ip> <unix-time> <nonce> <mac>\r\n
//! ```
//!
//! `mac` is the lower-case hex of HMAC-SHA256(via key, the line up to and
//! without ` <mac>`), compared in constant time; the time must be within
//! [`SKEW`] of the gateway's clock, the line at most [`MOST_LINE`] bytes, the
//! target a machine's name. A first line that starts `SSH-` is the direct
//! lane: its bytes go to russh unchanged. Anything else, a line that does
//! not hold, and a preamble where no via key is set, close the connection.
//! Either way the client's own version line is read too, for the service.
//!
//! A nonce is taken once by each process: a gateway of `--listen` refuses a
//! line that it took within twice [`SKEW`]. Under `--stdio` each connection
//! is a process of its own, and a copy within the window goes unseen; such a
//! line names a machine and an address, and lets nobody in by itself: the
//! login still needs the client's key or the operator.

use std::collections::HashMap;
use std::io;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};

use super::{machine_name, printable, Approval};

/// The longest first line, its CR LF in it; an SSH version line is shorter
/// (RFC 4253, section 4.2: 255 bytes).
pub const MOST_LINE: usize = 256;

/// How far a preamble's time may be from the gateway's clock, in seconds.
pub const SKEW: u64 = 120;

/// How long the gateway waits for the first lines.
pub const FIRST_LINE: Duration = Duration::from_secs(10);

const MARK: &str = "PODSSH-VIA ";

/// The most nonces held in the window; past it a preamble is refused, as a
/// line could then not be told from a copy.
const MOST_NONCES: usize = 4096;

/// The nonces of the preambles taken within twice [`SKEW`].
#[derive(Debug, Default)]
pub struct Nonces(Mutex<HashMap<String, u64>>);

impl Nonces {
    /// Take `nonce` at `now`: false when it was taken within the window, or
    /// when the window holds [`MOST_NONCES`] already.
    pub fn take(&self, nonce: &str, now: u64) -> bool {
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        seen.retain(|_, at| now.saturating_sub(*at) <= 2 * SKEW);
        if seen.len() >= MOST_NONCES || seen.contains_key(nonce) {
            return false;
        }
        seen.insert(nonce.to_string(), now);
        true
    }
}

/// How the client came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    /// Straight to the gateway's port.
    Direct,
    /// Through the service's WebSocket lane, with a preamble.
    Ws,
}

impl Lane {
    pub fn word(self) -> &'static str {
        match self {
            Lane::Direct => "direct",
            Lane::Ws => "ws",
        }
    }
}

/// What the first lines said of a connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrival {
    pub lane: Lane,
    /// The machine of the preamble; the direct lane's comes from the login name.
    pub target: Option<String>,
    /// The client's address: the preamble's, else the TCP peer's.
    pub client: Option<IpAddr>,
    /// The client's version line, `SSH-2.0-...`, printable.
    pub version: Option<String>,
}

impl Arrival {
    /// The machine that a login names: the preamble's, else the login name
    /// where it is a machine's name; None lets the service find it.
    pub fn target<'a>(&'a self, user: &'a str) -> Option<&'a str> {
        match self.lane {
            Lane::Ws => self.target.as_deref(),
            Lane::Direct => machine_name(user).then_some(user),
        }
    }
}

/// The verified parts of a preamble.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Via {
    pub target: String,
    pub client: IpAddr,
    pub nonce: String,
}

/// Check one preamble `line`, its CR LF taken off, against `key` at `now`
/// (seconds since 1970). `Err` says what failed, never the key.
pub fn verify(line: &str, key: &[u8], now: u64) -> Result<Via, String> {
    if line.len() + 2 > MOST_LINE {
        return Err(format!("a preamble longer than {MOST_LINE} bytes"));
    }
    let parts: Vec<&str> = line.split(' ').collect();
    let [_, version, target, client, time, nonce, mac] = parts[..] else {
        return Err("a preamble that is not PODSSH-VIA v1 TARGET CLIENT-IP TIME NONCE MAC".into());
    };
    if version != "v1" {
        return Err(format!("a preamble of version {:?}, not v1", printable(version, 16)));
    }
    let hex = |s: &str| s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if mac.len() != 64 || !hex(mac) {
        return Err("a preamble whose mac is not 64 lower-case hex digits".into());
    }
    let tag: Vec<u8> = (0..32).filter_map(|i| u8::from_str_radix(&mac[2 * i..2 * i + 2], 16).ok()).collect();
    let signed = &line[..line.len() - mac.len() - 1];
    let mut hmac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| "the via key does not key an HMAC")?;
    hmac.update(signed.as_bytes());
    if hmac.verify_slice(&tag).is_err() {
        return Err("a preamble whose mac does not hold".into());
    }
    let at: u64 = time
        .parse()
        .ok()
        .filter(|_| time.bytes().all(|b| b.is_ascii_digit()))
        .ok_or("a preamble whose time is not seconds since 1970")?;
    if now.abs_diff(at) > SKEW {
        return Err(format!("a preamble {} s from this host's clock, more than {SKEW}", now.abs_diff(at)));
    }
    if nonce.len() != 16 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("a preamble whose nonce is not 16 hex digits".into());
    }
    if !machine_name(target) {
        return Err(format!("a preamble whose target {:?} is not a machine's name", printable(target, 64)));
    }
    let client: IpAddr = client.parse().map_err(|_| "a preamble whose client is not an IP address")?;
    Ok(Via { target: target.to_string(), client: client.to_canonical(), nonce: nonce.to_ascii_lowercase() })
}

/// Read the first lines of `stream` within [`FIRST_LINE`]: the preamble
/// where there is one, checked with `key` and its nonce taken in `nonces`,
/// and the client's version line.
/// The stream that russh then reads gives each byte after the preamble.
/// `peer` is the TCP peer, the direct lane's client.
pub async fn arrive<S>(
    mut stream: S,
    key: Option<(&[u8], &Nonces)>,
    peer: Option<IpAddr>,
    now: u64,
) -> Result<(Prefixed<S>, Arrival), String>
where
    S: AsyncRead + Unpin,
{
    let mut head = Vec::new();
    let read = async {
        let first = line(&mut stream, &mut head, 0).await?;
        let text = String::from_utf8_lossy(&head[..first]).trim_end_matches(['\r', '\n']).to_string();
        if text.starts_with("SSH-") {
            let arrival = Arrival { lane: Lane::Direct, target: None, client: peer, version: Some(version(&text)) };
            return Ok((0, arrival));
        }
        if !text.starts_with(MARK) {
            return Err("a first line that is neither SSH- nor PODSSH-VIA: closed".to_string());
        }
        let (key, nonces) = key.ok_or("a preamble, and no --gateway-via-key to check it: closed")?;
        let via = verify(&text, key, now).map_err(|why| format!("{why}: closed"))?;
        if !nonces.take(&via.nonce, now) {
            return Err("a preamble whose nonce was taken already: closed".to_string());
        }
        let second = line(&mut stream, &mut head, first).await?;
        let shown = String::from_utf8_lossy(&head[first..second]).trim_end_matches(['\r', '\n']).to_string();
        if !shown.starts_with("SSH-") {
            return Err("no SSH version line after the preamble: closed".to_string());
        }
        let arrival = Arrival {
            lane: Lane::Ws,
            target: Some(via.target),
            client: Some(via.client),
            version: Some(version(&shown)),
        };
        Ok((first, arrival))
    };
    let (skip, arrival) = match tokio::time::timeout(FIRST_LINE, read).await {
        Ok(read) => read?,
        Err(_) => return Err(format!("no first line within {} s: closed", FIRST_LINE.as_secs())),
    };
    head.drain(..skip);
    Ok((Prefixed { head, at: 0, inner: stream }, arrival))
}

/// [`arrive`] where serve is an approval gateway, with its via key and this
/// host's clock; the stream as it is, and no arrival, where it is not.
pub async fn arrive_for<S: AsyncRead + Unpin>(
    stream: S,
    approval: Option<&Arc<Approval>>,
    peer: Option<IpAddr>,
) -> Result<(Prefixed<S>, Option<(Arc<Approval>, Arrival)>), String> {
    let Some(approval) = approval else { return Ok((Prefixed::bare(stream), None)) };
    let key = approval.via_key.as_ref().map(|key| (key.as_slice(), &approval.nonces));
    let (stream, arrival) = arrive(stream, key, peer, super::service::now()).await?;
    Ok((stream, Some((approval.clone(), arrival))))
}

/// A version line as the service is told it.
fn version(text: &str) -> String {
    printable(text, MOST_LINE)
}

/// Read until `head` holds a line feed past `from`, at most [`MOST_LINE`]
/// bytes after it; the end of that line. A first line that cannot become
/// `SSH-` or the preamble's mark ends the read at once.
async fn line<S: AsyncRead + Unpin>(stream: &mut S, head: &mut Vec<u8>, from: usize) -> Result<usize, String> {
    let mut chunk = [0u8; 1024];
    loop {
        if let Some(at) = head[from..].iter().position(|b| *b == b'\n') {
            if at + 1 > MOST_LINE {
                return Err(format!("a line longer than {MOST_LINE} bytes: closed"));
            }
            return Ok(from + at + 1);
        }
        let seen = &head[from..];
        let fits = |mark: &[u8]| seen.iter().zip(mark).all(|(a, b)| a == b);
        if from == 0 && !fits(b"SSH-") && !fits(MARK.as_bytes()) {
            return Err("a first line that is neither SSH- nor PODSSH-VIA: closed".to_string());
        }
        if seen.len() >= MOST_LINE {
            return Err(format!("a line longer than {MOST_LINE} bytes: closed"));
        }
        let n = stream.read(&mut chunk).await.map_err(|e| format!("the first line: {}", podssh_ws::text::said(&e)))?;
        if n == 0 {
            return Err("the client closed the connection before its first line".to_string());
        }
        head.extend_from_slice(&chunk[..n]);
    }
}

/// A stream whose first bytes were read already: they come first, then the
/// stream's own.
pub struct Prefixed<S> {
    head: Vec<u8>,
    at: usize,
    inner: S,
}

impl<S> Prefixed<S> {
    /// `inner` with nothing read ahead.
    pub fn bare(inner: S) -> Prefixed<S> {
        Prefixed { head: Vec::new(), at: 0, inner }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Prefixed<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        if this.at < this.head.len() {
            let n = (this.head.len() - this.at).min(buf.remaining());
            buf.put_slice(&this.head[this.at..this.at + n]);
            this.at += n;
            if this.at == this.head.len() {
                this.head = Vec::new();
                this.at = 0;
            }
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut this.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Prefixed<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
#[path = "preamble_tests.rs"]
mod tests;
