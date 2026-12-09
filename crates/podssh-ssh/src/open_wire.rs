//! The request of `podssh open` (T-1169): a private OSC, `ESC ] 7502 ; open ; KIND ; BASE64 ST`, that
//! the host's command writes to its terminal and the session's near end reads out of the output. It
//! is a request, never a command: KIND is `url` (http or https) or `file` (a path on the host), and
//! the near end decides what it does ([`target`], `open_serve`). The sequence needs no channel of its
//! own, so it works through a standard sshd, and the sequence is cut from the output, so that no
//! terminal shows it.

use base64::Engine;

/// The bytes that start a request; the 4 digits are podssh's own (OSC 7501 is another program's).
const INTRO: &[u8] = b"\x1b]7502;";
const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;
/// The longest body that is read; a longer one is not a request and passes to the terminal.
pub const MAX_BODY: usize = 8192;
/// The longest URL or path that a request holds.
pub const MAX_TEXT: usize = 4096;
/// Where a held start of a request is let go at the end of a message: a lone `ESC` or `ESC ]` is
/// no start that can be told from a screen's own sequence, and holding it would delay a key's echo.
const HOLD_FROM: usize = 3;

/// What the host asks of the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// An http or https URL.
    Url(String),
    /// A path on the host, as the host named it.
    File(String),
}

/// The bytes of a request, for the terminal of the host.
pub fn encode(ask: &Ask) -> Vec<u8> {
    let (kind, text) = match ask {
        Ask::Url(text) => ("url", text),
        Ask::File(text) => ("file", text),
    };
    let mut out = INTRO.to_vec();
    out.extend_from_slice(format!("open;{kind};{}", base64::engine::general_purpose::STANDARD.encode(text)).as_bytes());
    out.extend_from_slice(b"\x1b\\");
    out
}

/// The request in `body` (what is between the start and the end), or `None` for anything else:
/// another word, a kind that is none of ours, text that is not UTF-8, empty, long, or holds a
/// control character.
fn decode(body: &[u8]) -> Option<Ask> {
    let body = std::str::from_utf8(body).ok()?;
    let mut parts = body.splitn(3, ';');
    let (word, kind, data) = (parts.next()?, parts.next()?, parts.next()?);
    if word != "open" {
        return None;
    }
    let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(data).ok()?).ok()?;
    if text.is_empty() || text.len() > MAX_TEXT || text.chars().any(char::is_control) {
        return None;
    }
    match kind {
        "url" => Some(Ask::Url(text)),
        "file" => Some(Ask::File(text)),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Pass,
    /// This many bytes of [`INTRO`] were read.
    Intro(usize),
    Body,
    /// `ESC` inside the body: ST when `\` follows.
    BodyEscape,
}

/// Reads the session's output, takes each request out of it, and hands the rest on unchanged.
#[derive(Debug, Default)]
pub struct Scanner {
    state: State,
    /// The bytes of a start that was read and is not yet known to be one.
    held: Vec<u8>,
    body: Vec<u8>,
    /// The bytes of [`INTRO`] given to the terminal at the end of the last message.
    shown: usize,
}

impl Scanner {
    /// `data` without the requests in it, and the requests, in order. A request that a message
    /// cuts waits for the next one; one that is too long, or whose end is no ST or BEL, is given
    /// to the terminal as it came.
    pub fn feed(&mut self, data: &[u8]) -> (Vec<u8>, Vec<Ask>) {
        let (mut out, mut asks) = (Vec::with_capacity(data.len()), Vec::new());
        for &b in data {
            self.byte(b, &mut out, &mut asks);
        }
        // A lone `ESC` or `ESC ]` goes to the terminal now, but the scanner goes on in its state:
        // a request cut there is still taken, and the sequence the terminal began is closed.
        if let State::Intro(n) = self.state
            && n < HOLD_FROM
        {
            out.append(&mut self.held);
            self.shown = n;
        }
        (out, asks)
    }

    /// The terminal was given `ESC` or `ESC ]` of what is a request: it gets `ESC ] BEL`, an
    /// empty OSC that a terminal ignores, so that it reads on as text what follows.
    fn close_shown(&mut self, out: &mut Vec<u8>) {
        if self.shown > 0 {
            out.extend_from_slice(&INTRO[self.shown..2]);
            out.push(BEL);
            self.shown = 0;
        }
    }

    fn byte(&mut self, b: u8, out: &mut Vec<u8>, asks: &mut Vec<Ask>) {
        match self.state {
            State::Pass if b == ESC => {
                self.held.push(b);
                self.state = State::Intro(1);
            }
            State::Pass => out.push(b),
            State::Intro(n) if b == INTRO[n] => {
                self.held.push(b);
                self.state = if n + 1 == INTRO.len() {
                    self.held.clear();
                    self.close_shown(out);
                    State::Body
                } else {
                    State::Intro(n + 1)
                };
            }
            State::Intro(_) => {
                out.append(&mut self.held);
                self.shown = 0;
                self.state = State::Pass;
                self.byte(b, out, asks);
            }
            State::Body if b == BEL => self.finish(asks),
            State::Body if b == ESC => self.state = State::BodyEscape,
            State::Body => {
                self.body.push(b);
                if self.body.len() > MAX_BODY {
                    self.give_back(out, None);
                }
            }
            State::BodyEscape if b == b'\\' => self.finish(asks),
            State::BodyEscape => self.give_back(out, Some(b)),
        }
    }

    /// The end of a body: a request, or a sequence that was ours in no way and is dropped.
    fn finish(&mut self, asks: &mut Vec<Ask>) {
        asks.extend(decode(&self.body));
        self.body.clear();
        self.state = State::Pass;
    }

    /// What was read is no request: it goes on as it came, and `then` is read as new.
    fn give_back(&mut self, out: &mut Vec<u8>, then: Option<u8>) {
        out.extend_from_slice(INTRO);
        out.append(&mut self.body);
        if then.is_some() {
            out.push(ESC);
        }
        self.state = State::Pass;
        if let Some(b) = then {
            self.byte(b, out, &mut Vec::new());
        }
    }
}

/// What a URL needs on the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The host's own loopback, at this port: forward it first.
    Local(u16),
    /// Any other host: open the URL as it is.
    Plain,
}

/// Judge the URL of a request: http or https only, no user information, and for the host's own
/// loopback (`localhost`, `127.0.0.1`, `[::1]`) a port, which is what a forward needs.
pub fn target(url: &str) -> Result<Target, String> {
    let lower = url.to_ascii_lowercase();
    let rest = if lower.starts_with("http://") {
        &url[7..]
    } else if lower.starts_with("https://") {
        &url[8..]
    } else {
        let scheme = url.split(':').next().unwrap_or("").chars().take(16).collect::<String>();
        return Err(format!("the scheme {scheme:?} is not opened here; only http and https URLs and files are"));
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.is_empty() {
        return Err("the URL names no host".into());
    }
    if authority.contains('@') {
        return Ok(Target::Plain);
    }
    let (host, port) = match authority.strip_prefix('[') {
        Some(inner) => match inner.split_once(']') {
            Some((host, after)) => (format!("[{host}]"), after.strip_prefix(':')),
            None => return Err("the URL's host has no closing ]".into()),
        },
        None => match authority.rsplit_once(':') {
            Some((host, port)) => (host.to_string(), Some(port)),
            None => (authority.to_string(), None),
        },
    };
    if !matches!(host.to_ascii_lowercase().as_str(), "localhost" | "127.0.0.1" | "[::1]") {
        return Ok(Target::Plain);
    }
    match port.map(str::parse::<u16>) {
        Some(Ok(port)) if port > 0 => Ok(Target::Local(port)),
        _ => Err("a localhost URL needs the port that the host listens on".into()),
    }
}

#[cfg(test)]
#[path = "open_wire_tests.rs"]
mod tests;
