//! The words of a mux of the engine on its local stream, a named pipe or a
//! Unix socket. The bytes of a command go over the stream itself, in frames,
//! as Windows passes no descriptor between processes. A frame is its kind
//! (one byte), the length of its payload (four bytes, big-endian, 1 MiB at
//! the most) and the payload.
//!
//! The client sends one request (a line of JSON with the version first); the
//! daemon answers with one reply (`ok`, or `code` and `error`). For `exec`,
//! frames of input and one end of input follow the request, with no wait for
//! the reply; stdout and stderr come as frames of their own, and the
//! command's status ends it. Reading is safe to give up between two frames,
//! so a pump may wait on the stream and on the session at once and lose no
//! byte.
//!
//! A client whose request says `told` also gets [`Kind::Message`] and
//! [`Kind::Sent`], and more than the status at the end ([`Ended`]); one of an
//! older podssh does not know them. One that says `answers` too hears
//! [`Kind::Asks`] first, and its command goes out only after its
//! [`Kind::Go`]: until it wrote that, it knows that nothing ran, however the
//! stream ends. A first byte `S` in place of a request,
//! the start of `SSH-2.0-`, is a client that speaks SSH.

use std::io;

use serde_json::{json, Map, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::Spec;

/// The version of the requests and the replies.
pub const SCHEMA: u64 = 1;
/// The largest payload of one frame.
pub const MAX: usize = 1 << 20;
/// The kind and the length.
const HEAD: usize = 5;

/// What a frame carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The client's request: JSON.
    Request = 1,
    /// The daemon's reply: JSON.
    Reply = 2,
    /// Bytes of the client's stdin.
    Stdin = 3,
    /// The end of the client's stdin.
    StdinEof = 4,
    /// Bytes of the command's stdout.
    Stdout = 5,
    /// Bytes of the command's stderr.
    Stderr = 6,
    /// The command's exit status: four bytes, big-endian, then for a client
    /// that is told more the JSON of [`Ended`]. The last frame.
    Exit = 7,
    /// A line for the person who waits; no byte of the command's.
    Message = 8,
    /// The client's terminal has another size: columns, rows, and its width
    /// and height in pixels, four bytes each.
    Winch = 9,
    /// The name of a signal for the command, with no `SIG`.
    Signal = 10,
    /// The command goes out now: from here on it may run. To a client that
    /// answers: it goes out at its [`Kind::Go`].
    Sent = 11,
    /// The first word to a client that answers: no command goes out with no
    /// [`Kind::Go`]. An older daemon does not say it.
    Asks = 12,
    /// The client's answer to [`Kind::Sent`]: from here on it may run.
    Go = 13,
    /// The server gave no pty: the command runs with none.
    NoPty = 14,
}

impl Kind {
    fn of(byte: u8) -> Option<Kind> {
        Some(match byte {
            1 => Kind::Request,
            2 => Kind::Reply,
            3 => Kind::Stdin,
            4 => Kind::StdinEof,
            5 => Kind::Stdout,
            6 => Kind::Stderr,
            7 => Kind::Exit,
            8 => Kind::Message,
            9 => Kind::Winch,
            10 => Kind::Signal,
            11 => Kind::Sent,
            12 => Kind::Asks,
            13 => Kind::Go,
            14 => Kind::NoPty,
            _ => return None,
        })
    }
}

/// One frame as bytes; a payload larger than [`MAX`] is cut into frames of
/// the same kind by the caller.
pub fn encode(kind: Kind, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEAD + payload.len());
    out.push(kind as u8);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// Write one frame, or as many as the payload needs, and flush.
pub async fn write<W: AsyncWrite + Unpin + ?Sized>(w: &mut W, kind: Kind, payload: &[u8]) -> io::Result<()> {
    if payload.is_empty() {
        w.write_all(&encode(kind, payload)).await?;
    }
    for piece in payload.chunks(MAX) {
        w.write_all(&encode(kind, piece)).await?;
    }
    w.flush().await
}

/// The first whole frame at the start of `buf`, taken out of it; `None`
/// while it is not whole. A kind that is not known, or a length past
/// [`MAX`], is an error: the peer speaks something else.
pub fn take(buf: &mut Vec<u8>) -> io::Result<Option<(Kind, Vec<u8>)>> {
    let Some(&first) = buf.first() else { return Ok(None) };
    let kind = Kind::of(first).ok_or_else(|| bad(format!("a frame of the unknown kind {first}")))?;
    if buf.len() < HEAD {
        return Ok(None);
    }
    let len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
    if len > MAX {
        return Err(bad(format!("a frame of {len} bytes, past the {MAX} of the protocol")));
    }
    if buf.len() < HEAD + len {
        return Ok(None);
    }
    let payload = buf[HEAD..HEAD + len].to_vec();
    buf.drain(..HEAD + len);
    Ok(Some((kind, payload)))
}

fn bad(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// The frames of one stream, read with a buffer of its own: a read that is
/// given up (a `select!` whose other side won) loses nothing.
#[derive(Debug, Default)]
pub struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    /// The next frame; `None` when the peer closed between two frames, and
    /// an error when it closed inside one.
    pub async fn next<R: AsyncRead + Unpin + ?Sized>(&mut self, r: &mut R) -> io::Result<Option<(Kind, Vec<u8>)>> {
        loop {
            if let Some(frame) = take(&mut self.buf)? {
                return Ok(Some(frame));
            }
            // Room for the rest of this frame, or a piece of a large one.
            self.buf.reserve(32 * 1024);
            if r.read_buf(&mut self.buf).await? == 0 {
                if self.buf.is_empty() {
                    return Ok(None);
                }
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the peer left inside a frame"));
            }
        }
    }
}

impl Frames {
    /// The first byte of the stream, still in the buffer; `None` when the
    /// peer closed before one came.
    pub async fn first<R: AsyncRead + Unpin + ?Sized>(&mut self, r: &mut R) -> io::Result<Option<u8>> {
        while self.buf.is_empty() {
            self.buf.reserve(32 * 1024);
            if r.read_buf(&mut self.buf).await? == 0 {
                return Ok(None);
            }
        }
        Ok(self.buf.first().copied())
    }

    /// The bytes read so far that are in no frame yet.
    pub fn into_rest(self) -> Vec<u8> {
        self.buf
    }
}

/// The pty that a client asks for: its terminal as it stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pty {
    pub term: String,
    /// Columns, rows, width and height in pixels.
    pub size: [u32; 4],
    /// The modes of RFC 4254, section 8: each opcode and its value.
    pub modes: Vec<(u8, u32)>,
}

/// What `exec` asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exec {
    pub command: String,
    /// The login shell, and no command.
    pub shell: bool,
    /// The client knows the kinds past [`Kind::Exit`].
    pub told: bool,
    /// The client answers [`Kind::Sent`] with [`Kind::Go`].
    pub answers: bool,
    pub pty: Option<Pty>,
    /// How many seconds it may wait to be sent; with none, as long as it
    /// takes.
    pub within: Option<u64>,
    /// The name that a drain gives it; with none the daemon makes one.
    pub id: Option<String>,
}

/// Whether `id` can name a command: no line and no document needs a quote
/// for it.
pub fn good_id(id: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-');
    (1..=64).contains(&id.len()) && id.bytes().all(plain)
}

/// What a client asks of the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Whether it runs: its pid.
    Check,
    /// The machine's row of the JSON contract.
    Status,
    /// The daemon ends, and its connection.
    Stop,
    /// Its connection is made, a machine that refused asked again; how many
    /// seconds that may take.
    Up { within: Option<u64> },
    /// A command on the host, through the daemon's connection.
    Exec(Exec),
    /// A forward opened (`add`) or closed. A `-L` or `-D` that cannot listen
    /// is refused and forgotten.
    Forward { add: bool, spec: Spec },
    /// A standing tunnel added or removed: one that cannot listen yet is kept
    /// and asked for again.
    Tunnel { add: bool, spec: Spec },
    /// The row of each tunnel.
    Tunnels,
}

/// The request's line.
pub fn request(op: &Op) -> Vec<u8> {
    request_value(op).to_string().into_bytes()
}

pub fn request_value(op: &Op) -> Value {
    match op {
        Op::Check => json!({"schema": SCHEMA, "op": "check"}),
        Op::Status => json!({"schema": SCHEMA, "op": "status"}),
        Op::Stop => json!({"schema": SCHEMA, "op": "stop"}),
        Op::Up { within } => json!({"schema": SCHEMA, "op": "up", "within": within}),
        Op::Exec(exec) => {
            let mut value = json!({"schema": SCHEMA, "op": "exec", "command": exec.command});
            // An older daemon refuses the empty command, and runs nothing.
            if exec.shell {
                value["shell"] = true.into();
            }
            if exec.told {
                value["told"] = true.into();
            }
            if exec.answers {
                value["answers"] = true.into();
            }
            if let Some(pty) = &exec.pty {
                value["pty"] = json!({"term": pty.term, "size": pty.size, "modes": pty.modes});
            }
            if let Some(within) = exec.within {
                value["within"] = within.into();
            }
            if let Some(id) = &exec.id {
                value["id"] = id.as_str().into();
            }
            value
        }
        Op::Tunnels => json!({"schema": SCHEMA, "op": "tunnels"}),
        Op::Forward { add, spec } | Op::Tunnel { add, spec } => {
            let (flag, given) = match spec {
                Spec::Local(s) => ("L", s),
                Spec::Dynamic(s) => ("D", s),
                Spec::Remote(s) => ("R", s),
            };
            let op = match (op, *add) {
                (Op::Tunnel { .. }, true) => "tunnel-add",
                (Op::Tunnel { .. }, false) => "tunnel-remove",
                (_, true) => "forward-add",
                (_, false) => "forward-rm",
            };
            json!({"schema": SCHEMA, "op": op, "flag": flag, "spec": given})
        }
    }
}

/// The longest wait that a request can ask for, in seconds: a year.
pub const WITHIN_MOST: u64 = 366 * 24 * 3600;

fn within(value: &Value) -> Option<u64> {
    value.get("within").and_then(Value::as_u64).map(|seconds| seconds.min(WITHIN_MOST))
}

/// A request as the daemon reads it, or why it cannot.
pub fn parse_request(bytes: &[u8]) -> Result<Op, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|e| format!("a request that is no JSON: {e}"))?;
    if value.get("schema").and_then(Value::as_u64) != Some(SCHEMA) {
        return Err(format!("a request of another version than {SCHEMA}"));
    }
    let text = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_string);
    let op = text("op").ok_or("a request with no op")?;
    match op.as_str() {
        "check" => Ok(Op::Check),
        "status" => Ok(Op::Status),
        "stop" => Ok(Op::Stop),
        "up" => Ok(Op::Up { within: within(&value) }),
        "exec" => match (text("command"), value.get("shell").and_then(Value::as_bool).unwrap_or(false)) {
            (Some(command), shell) if command.is_empty() == shell => {
                let says = |name: &str| value.get(name).and_then(Value::as_bool).unwrap_or(false);
                let told = says("told");
                let answers = told && says("answers");
                let pty = value.get("pty").map(parse_pty).transpose()?;
                let id = text("id").filter(|id| good_id(id));
                Ok(Op::Exec(Exec { command, shell, told, answers, pty, within: within(&value), id }))
            }
            _ => Err("exec with no command".into()),
        },
        "tunnels" => Ok(Op::Tunnels),
        "forward-add" | "forward-rm" | "tunnel-add" | "tunnel-remove" => {
            let spec = text("spec").ok_or("a forward with no spec")?;
            let spec = match text("flag").as_deref() {
                Some("L") => Spec::Local(spec),
                Some("D") => Spec::Dynamic(spec),
                Some("R") => Spec::Remote(spec),
                _ => return Err("a forward that is neither -R, -L nor -D".into()),
            };
            Ok(match op.as_str() {
                "tunnel-add" | "tunnel-remove" => Op::Tunnel { add: op == "tunnel-add", spec },
                _ => Op::Forward { add: op == "forward-add", spec },
            })
        }
        other => Err(format!("no op {other:?}")),
    }
}

fn parse_pty(value: &Value) -> Result<Pty, String> {
    let read = || {
        let term = value.get("term")?.as_str()?.to_string();
        let size = serde_json::from_value(value.get("size")?.clone()).ok()?;
        let modes = serde_json::from_value(value.get("modes")?.clone()).ok()?;
        Some(Pty { term, size, modes })
    };
    read().ok_or_else(|| "a pty that is not one of this protocol".to_string())
}

/// A reply that says yes, with `fields`.
pub fn ok(mut fields: Map<String, Value>) -> Vec<u8> {
    fields.insert("ok".into(), Value::Bool(true));
    Value::Object(fields).to_string().into_bytes()
}

/// A reply that says no: the exit code that the client gives, and why.
pub fn failed(code: i32, why: &str) -> Vec<u8> {
    json!({"ok": false, "code": code, "error": why}).to_string().into_bytes()
}

/// Why podssh, not the command, failed: the words of the JSON contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Why {
    pub text: String,
    /// `reason_code`, a word for programs.
    pub code: String,
    /// `retry`, `refused`, `unknown` or `usage`.
    pub kind: String,
}

/// The word of a session that the server closed with no status. It has no
/// line on stderr, as ssh says none.
pub const NO_STATUS: &str = "no_status";

impl Why {
    pub fn new(text: impl Into<String>, code: &str, kind: &str) -> Why {
        Why { text: text.into(), code: code.into(), kind: kind.into() }
    }

    fn of(value: &Value) -> Option<Why> {
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        Some(Why::new(text("error")?, text("reason_code").unwrap_or("internal"), text("kind").unwrap_or("retry")))
    }
}

/// A reply that says no with the words of the contract: nothing was sent.
pub fn refused(code: i32, why: &Why) -> Vec<u8> {
    let Why { text, code: reason, kind } = why;
    json!({"ok": false, "code": code, "error": text, "reason_code": reason, "kind": kind}).to_string().into_bytes()
}

/// The words of a reply that says no, where it has them.
pub fn refusal(bytes: &[u8]) -> Option<Why> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    value.get("reason_code")?;
    Why::of(&value)
}

/// How a command ended, for a client that is told more than its status.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ended {
    pub code: i32,
    /// The signal that ended the command, with no `SIG`.
    pub signal: Option<String>,
    /// The connection was lost: the command may still run.
    pub lost: bool,
    /// Why podssh failed.
    pub why: Option<Why>,
}

impl Ended {
    pub fn encode(&self, told: bool) -> Vec<u8> {
        let mut out = self.code.to_be_bytes().to_vec();
        if told {
            let mut value = json!({"signal": self.signal, "lost": self.lost});
            if let Some(why) = &self.why {
                value["error"] = why.text.as_str().into();
                value["reason_code"] = why.code.as_str().into();
                value["kind"] = why.kind.as_str().into();
            }
            out.extend(value.to_string().into_bytes());
        }
        out
    }

    pub fn parse(payload: &[u8]) -> Option<Ended> {
        let (code, more) = payload.split_first_chunk::<4>()?;
        let code = i32::from_be_bytes(*code);
        if more.is_empty() {
            return Some(Ended { code, ..Ended::default() });
        }
        let value: Value = serde_json::from_slice(more).ok()?;
        Some(Ended {
            code,
            signal: value.get("signal").and_then(Value::as_str).map(str::to_string),
            lost: value.get("lost").and_then(Value::as_bool).unwrap_or(false),
            why: Why::of(&value),
        })
    }
}

/// The payload of [`Kind::Winch`].
pub fn winch(size: [u32; 4]) -> Vec<u8> {
    size.iter().flat_map(|n| n.to_be_bytes()).collect()
}

pub fn parse_winch(payload: &[u8]) -> Option<[u32; 4]> {
    match payload.as_chunks::<4>() {
        (&[cols, rows, width, height], []) => Some([cols, rows, width, height].map(u32::from_be_bytes)),
        _ => None,
    }
}

/// A reply as the client reads it: its fields, or the code and why.
pub fn parse_reply(bytes: &[u8]) -> Result<Map<String, Value>, (i32, String)> {
    let broken = |why: String| (podssh_ssh::EXIT_FAILURE, why);
    let value: Value = serde_json::from_slice(bytes).map_err(|e| broken(format!("the mux's reply is no JSON: {e}")))?;
    let Value::Object(fields) = value else { return Err(broken("the mux's reply is no object".into())) };
    match fields.get("ok").and_then(Value::as_bool) {
        Some(true) => Ok(fields),
        Some(false) => {
            let code = fields.get("code").and_then(Value::as_i64).and_then(|c| i32::try_from(c).ok());
            let why = fields.get("error").and_then(Value::as_str).unwrap_or("no reason given");
            Err((code.unwrap_or(podssh_ssh::EXIT_FAILURE), why.to_string()))
        }
        None => Err(broken("the mux's reply says neither yes nor no".into())),
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
