//! The requests between the processes of a home: one frame of JSON each
//! way, on the local stream that `exec` uses too. Each request has the
//! version of the frames (`schema`) and an `op`; an op that is not known is
//! answered with `unknown_op`, so an older process says that it is older.

use std::io;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

use super::answer::SCHEMA;
use super::place::{Home, Who};
use crate::mux::frame::{self, Frames, Kind};

/// The version of the messages of a take-over (`retire`, `taken`) and of
/// the guard's (`renew`, `take_over`). It rises when their order changes.
pub const TAKEOVER: u64 = 1;

pub trait Duplex: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Duplex for T {}

/// A local stream, with the frames that were read from it.
pub struct Talk {
    pub stream: Box<dyn Duplex>,
    pub frames: Frames,
}

impl Talk {
    pub fn new(stream: Box<dyn Duplex>) -> Talk {
        Talk { stream, frames: Frames::default() }
    }

    /// Connect to the stream at `address`, whose other end runs as this user.
    pub async fn connect(address: &Path) -> io::Result<Talk> {
        super::listen::connect(address).await.map(Talk::new)
    }

    pub async fn send(&mut self, kind: Kind, value: &Value) -> io::Result<()> {
        frame::write(&mut self.stream, kind, value.to_string().as_bytes()).await
    }

    /// The next message of `kind`; none when the other end left.
    pub async fn next(&mut self, kind: Kind) -> io::Result<Option<Value>> {
        match self.frames.next(&mut self.stream).await? {
            None => Ok(None),
            Some((got, body)) if got == kind => serde_json::from_slice(&body)
                .map(Some)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("a message that is no JSON: {e}"))),
            Some((got, _)) => Err(io::Error::new(io::ErrorKind::InvalidData, format!("a frame of the kind {got:?}"))),
        }
    }

    /// One request and its answer.
    pub async fn ask(&mut self, value: &Value) -> io::Result<Value> {
        self.send(Kind::Request, value).await?;
        let gone = || io::Error::new(io::ErrorKind::UnexpectedEof, "it left before its answer");
        self.next(Kind::Reply).await?.ok_or_else(gone)
    }

    pub async fn reply(&mut self, value: &Value) {
        if self.send(Kind::Reply, value).await.is_ok() {
            let _ = self.stream.flush().await;
        }
    }
}

/// The request `op`, with `more` fields.
pub fn request(op: &str, more: Value) -> Value {
    let mut fields = super::answer::fields(json!({"schema": SCHEMA, "op": op, "takeover": TAKEOVER}));
    fields.extend(super::answer::fields(more));
    Value::Object(fields)
}

/// The word of a process that gave its name to another one: that one is asked.
const LEFT: &str = "left";
/// How often it is asked for, and how often an answer that broke is.
const AGAIN: Duration = Duration::from_millis(20);
const BROKEN: u32 = 3;

pub fn left() -> Value {
    no(LEFT, "another process has the name now")
}

/// Whether the answer is of a process that has no name any more.
pub fn is_left(answer: &Value) -> bool {
    answer["reason_code"] == LEFT
}

/// One question to `who`, at most `limit` in all. In a take-over it can come
/// to the process that leaves: then the one that has the name now is asked.
pub async fn ask(home: &Home, who: Who<'_>, value: &Value, limit: Duration) -> io::Result<Value> {
    let address = home.address(who);
    // What can be asked twice.
    let twice = matches!(value["op"].as_str(), Some("status" | "tunnels" | "reload" | "want"));
    let asked = async {
        let mut broken = 0;
        loop {
            match Talk::connect(&address).await?.ask(value).await {
                Ok(answer) if is_left(&answer) => {}
                Err(e) if twice && broken < BROKEN && ended(&e) => broken += 1,
                done => return done,
            }
            tokio::time::sleep(AGAIN).await;
        }
    };
    tokio::time::timeout(limit, asked).await.unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
}

/// Whether the other end went away before its answer.
fn ended(e: &io::Error) -> bool {
    use io::ErrorKind::{BrokenPipe, ConnectionReset, UnexpectedEof};
    matches!(e.kind(), BrokenPipe | ConnectionReset | UnexpectedEof)
}

/// Whether an answer says yes.
pub fn yes(answer: &Value) -> bool {
    answer.get("ok").and_then(Value::as_bool) == Some(true)
}

/// Whether the other end does not know the op, or the version of its message.
pub fn unknown(answer: &Value) -> bool {
    matches!(answer.get("reason_code").and_then(Value::as_str), Some("unknown_op" | "unknown_version"))
        // The first engine answered each op that it did not know this way.
        || answer.get("error").and_then(Value::as_str).is_some_and(|e| e.starts_with("no op "))
}

pub fn no(code: &str, text: &str) -> Value {
    json!({"ok": false, "code": 64, "reason_code": code, "error": text})
}

pub fn number(answer: &Value, field: &str) -> u64 {
    answer.get(field).and_then(Value::as_u64).unwrap_or(0)
}
