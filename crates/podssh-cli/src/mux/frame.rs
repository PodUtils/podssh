//! The words of a mux on a named pipe (T-1082), where Windows passes no
//! descriptor between processes: OpenSSH's control protocol hands a client's
//! stdin, stdout and stderr to the master, so on Windows the bytes go over
//! the pipe itself, in frames. A frame is its kind (one byte), the length of
//! its payload (four bytes, big-endian, 1 MiB at the most) and the payload.
//!
//! The client sends one request (a line of JSON with the version first); the
//! daemon answers with one reply (`ok`, or `code` and `error`). For `exec`,
//! stdin then goes as frames of input and one end of input; stdout and
//! stderr come as frames of their own, and the command's status ends it.
//! Reading is safe to give up between two frames, so a pump may wait on the
//! pipe and on the session at once and lose no byte.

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
    /// The command's exit status: four bytes, big-endian. The last frame.
    Exit = 7,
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

/// What a client asks of the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Whether it runs: its pid.
    Check,
    /// The daemon ends, and its connection.
    Stop,
    /// A command on the host, through the daemon's connection.
    Exec { command: String },
    /// A forward of `-L` or `-D` opened (`add`) or closed.
    Forward { add: bool, spec: Spec },
}

/// The request's line.
pub fn request(op: &Op) -> Vec<u8> {
    request_value(op).to_string().into_bytes()
}

pub fn request_value(op: &Op) -> Value {
    match op {
        Op::Check => json!({"schema": SCHEMA, "op": "check"}),
        Op::Stop => json!({"schema": SCHEMA, "op": "stop"}),
        Op::Exec { command } => json!({"schema": SCHEMA, "op": "exec", "command": command}),
        Op::Forward { add, spec } => {
            let (flag, given) = match spec {
                Spec::Local(s) => ("L", s),
                Spec::Dynamic(s) => ("D", s),
            };
            let op = if *add { "forward-add" } else { "forward-rm" };
            json!({"schema": SCHEMA, "op": op, "flag": flag, "spec": given})
        }
    }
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
        "stop" => Ok(Op::Stop),
        "exec" => match text("command") {
            Some(command) if !command.is_empty() => Ok(Op::Exec { command }),
            _ => Err("exec with no command".into()),
        },
        "forward-add" | "forward-rm" => {
            let spec = text("spec").ok_or("a forward with no spec")?;
            let spec = match text("flag").as_deref() {
                Some("L") => Spec::Local(spec),
                Some("D") => Spec::Dynamic(spec),
                _ => return Err("a forward that is neither -L nor -D".into()),
            };
            Ok(Op::Forward { add: op == "forward-add", spec })
        }
        other => Err(format!("no op {other:?}")),
    }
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

/// The status of an `Exit` frame.
pub fn status(payload: &[u8]) -> Option<i32> {
    <[u8; 4]>::try_from(payload).ok().map(i32::from_be_bytes)
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
