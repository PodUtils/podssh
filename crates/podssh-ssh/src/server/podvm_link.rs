//! direct-tcpip to a box of podvm on this host (T-1085, GitHub #373): the
//! host `podvm/BOX` of a client's `-J HOST podvm://BOX:PORT`, or of
//! OpenSSH's `-W podvm/BOX:PORT`. podvm owns the contract (its answer to
//! podssh's COORD-163, PodUtils/podvm T-2198): each running box of its
//! machine tier has two Unix sockets on the host, mode 0600, whose paths
//! `podvm inspect -f '{{json .PodLink}}' BOX` names. `Socket` is a plain
//! stream to the guest's `Port`; `PortSocket` takes `PORT\n` and answers
//! `ok`, then the stream, or `error: WHY`.
//!
//! serve finds `podvm` on its PATH at each open (the client named podvm by
//! the scheme), reads the paths and never builds them, and asks each port
//! on `PortSocket`, the default port too: its answer comes before the
//! channel is accepted, so podvm's refusal reaches any client as the
//! channel's reason. An SSH client drops the `podvm: WHY` line of `Socket`
//! as a line before the banner, so `Socket` is the fallback alone, where
//! podvm names no `PortSocket`. Each step has a time limit, each answer a
//! bound, and each failure one line through serve's refusal (code 2).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use russh::server::{ChannelOpenHandle, Handle, Msg};
use russh::Channel;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::UnixStream;

use super::direct::{self, Slot, DIAL_LIMIT};

/// The program that knows the boxes of this host.
const PROGRAM: &str = "podvm";

/// How long `podvm inspect` may take: it reads the box's state alone.
pub(super) const INSPECT_LIMIT: Duration = Duration::from_secs(15);

/// How long podvm may take to answer a port: past its own longest wait,
/// 180 s for the guest's agent at a boot, so that podvm's words come first.
pub(super) const ANSWER_LIMIT: Duration = Duration::from_secs(190);

/// The longest answer line read: podvm's are one short sentence.
pub(super) const MOST_ANSWER: usize = 256;

/// The most bytes of `inspect`'s output read: three fields of JSON.
const MOST_INSPECT: usize = 64 * 1024;

/// The most bytes of `inspect`'s stderr kept, for its first line.
const MOST_TOLD: u64 = 4 * 1024;

/// The longest path of a Unix socket: `sun_path`'s 108 bytes, with its NUL.
const MOST_PATH: usize = 107;

/// The words of a box that podvm gives no link into.
const NO_LINK: &str =
    "podvm has no link into this box: it is no running box of the machine tier with podvm in its guest";

/// What `inspect` says of a box's link; each field `None` where podvm gave
/// null, as for a box that is stopped or has no podvm in its guest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Link {
    /// The guest's port that `socket` reaches.
    pub port: Option<u16>,
    /// The plain stream to `port`.
    pub socket: Option<PathBuf>,
    /// The socket that takes a port and answers before the stream.
    pub port_socket: Option<PathBuf>,
}

/// How serve reaches the asked port of a box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Way {
    /// `PortSocket`: the port asked, then podvm's answer.
    Asked(PathBuf),
    /// `Socket`: the stream at once, to the port that podvm names.
    Plain(PathBuf),
}

/// `inspect`'s answer, read. `null` whole is a box with no link; a field
/// that is missing reads as null, so that a later podvm may add fields.
pub(super) fn parse(answer: &[u8]) -> Result<Link, String> {
    let text = std::str::from_utf8(answer).map_err(|_| "its answer is not UTF-8".to_string())?;
    let value: serde_json::Value =
        serde_json::from_str(text.trim()).map_err(|e| format!("its answer is not JSON: {e}"))?;
    let fields = match value {
        serde_json::Value::Null => return Ok(Link::default()),
        serde_json::Value::Object(fields) => fields,
        other => return Err(format!("its answer is {}, not an object", kind(&other))),
    };
    let port = match fields.get("Port") {
        None | Some(serde_json::Value::Null) => None,
        Some(value) => match value.as_u64().and_then(|n| u16::try_from(n).ok()).filter(|n| *n != 0) {
            Some(port) => Some(port),
            None if value.is_number() => return Err(format!("its Port {value} is not a port from 1 to 65535")),
            None => return Err(format!("its Port is {}, not a port", kind(value))),
        },
    };
    let socket = path_of(&fields, "Socket")?;
    let port_socket = path_of(&fields, "PortSocket")?;
    Ok(Link { port, socket, port_socket })
}

/// A path of a socket from `inspect`: absolute, no NUL, and short enough
/// for a Unix socket's address.
fn path_of(fields: &serde_json::Map<String, serde_json::Value>, name: &str) -> Result<Option<PathBuf>, String> {
    let path = match fields.get(name) {
        None | Some(serde_json::Value::Null) => return Ok(None),
        Some(serde_json::Value::String(path)) => path,
        Some(other) => return Err(format!("its {name} is {}, not a path", kind(other))),
    };
    if !path.starts_with('/') {
        Err(format!("its {name} is no absolute path"))
    } else if path.contains('\0') {
        Err(format!("its {name} holds a NUL byte"))
    } else if path.len() > MOST_PATH {
        Err(format!("its {name} is {} bytes long, past the {MOST_PATH} of a Unix socket", path.len()))
    } else {
        Ok(Some(PathBuf::from(path)))
    }
}

/// The kind of a value of JSON, for a line: its text can be long.
fn kind(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "a boolean",
        serde_json::Value::Number(_) => "a number",
        serde_json::Value::String(_) => "a string",
        serde_json::Value::Array(_) => "an array",
        serde_json::Value::Object(_) => "an object",
    }
}

/// The way to `port` of a box: `PortSocket` for each port where podvm
/// names it; else `Socket` for its own port alone.
pub(super) fn way(link: &Link, port: u16) -> Result<Way, String> {
    if let Some(path) = &link.port_socket {
        return Ok(Way::Asked(path.clone()));
    }
    match (&link.socket, link.port) {
        (Some(path), Some(own)) if own == port => Ok(Way::Plain(path.clone())),
        (Some(_), Some(own)) => {
            Err(format!("podvm links port {own} of this box alone, and names no socket for another"))
        }
        (Some(_), None) => Err("podvm names no port for its link into this box".into()),
        (None, _) => Err(NO_LINK.into()),
    }
}

/// podvm's answer to a port, its LF gone: `Ok` for `ok`; else its words.
/// A CR before the LF is podvm's too. `podvm: WHY` is taken as `error:`.
pub(super) fn answer(line: &[u8]) -> Result<(), String> {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let text = std::str::from_utf8(line).map_err(|_| "podvm's answer is not UTF-8".to_string())?;
    if text == "ok" {
        return Ok(());
    }
    match text.strip_prefix("error: ").or_else(|| text.strip_prefix("podvm: ")) {
        Some(why) => Err(format!("podvm: {}", plain(why))),
        None => Err(format!("podvm answered {text:?}, neither ok nor error")),
    }
}

/// `text` with each control character shown as `?`: podvm's words go into
/// a client's line and the audit log.
fn plain(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

/// One line from `from`, its LF gone, read a byte at a time so that no
/// byte of the stream after it is taken; at most [`MOST_ANSWER`] bytes.
pub(super) async fn read_line<R: AsyncRead + Unpin>(from: &mut R) -> Result<Vec<u8>, String> {
    let mut line = Vec::new();
    loop {
        let mut byte = [0u8; 1];
        let n = from.read(&mut byte).await.map_err(|e| format!("podvm's answer: {}", podssh_ws::text::said(&e)))?;
        match (n, byte[0]) {
            (0, _) if line.is_empty() => return Err("podvm closed the link with no answer".into()),
            (0, _) => {
                let part = plain(&String::from_utf8_lossy(&line));
                return Err(format!("podvm closed the link within its answer {part:?}"));
            }
            (_, b'\n') => return Ok(line),
            _ if line.len() == MOST_ANSWER => return Err(format!("podvm's answer is longer than {MOST_ANSWER} bytes")),
            (_, byte) => line.push(byte),
        }
    }
}

/// A stream to `port` of the box, by `way`: the connect within
/// `connect_limit`, and on `PortSocket` the port asked and podvm's `ok`
/// within `answer_limit`, before any byte of the stream.
pub(super) async fn connect(
    way: &Way,
    port: u16,
    connect_limit: Duration,
    answer_limit: Duration,
) -> Result<UnixStream, String> {
    let path = match way {
        Way::Asked(path) | Way::Plain(path) => path,
    };
    let mut stream = match tokio::time::timeout(connect_limit, UnixStream::connect(path)).await {
        Err(_) => {
            let secs = connect_limit.as_secs();
            return Err(format!("podvm's link {} took no connection within {secs} s", path.display()));
        }
        Ok(Err(e)) => return Err(connect_words(path, &e)),
        Ok(Ok(stream)) => stream,
    };
    if let Way::Asked(_) = way {
        let asked = async {
            let ask = format!("{port}\n");
            stream
                .write_all(ask.as_bytes())
                .await
                .map_err(|e| format!("podvm's link: {}", podssh_ws::text::said(&e)))?;
            answer(&read_line(&mut stream).await?)
        };
        match tokio::time::timeout(answer_limit, asked).await {
            Err(_) => return Err(format!("podvm did not answer for port {port} within {} s", answer_limit.as_secs())),
            Ok(said) => said?,
        }
    }
    Ok(stream)
}

/// The words of a connect to podvm's socket that failed, with what each
/// common error means here.
fn connect_words(path: &Path, e: &std::io::Error) -> String {
    let why = podssh_ws::text::said(e);
    let path = path.display();
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => {
            format!("could not connect to podvm's link {path}: {why}: it is the box's user's alone (mode 0600)")
        }
        std::io::ErrorKind::NotFound => format!("podvm's link {path} is gone: {why}: the box stopped"),
        std::io::ErrorKind::ConnectionRefused => {
            format!("could not connect to podvm's link {path}: {why}: no podvm serves it")
        }
        _ => format!("could not connect to podvm's link {path}: {why}"),
    }
}

/// `program inspect -f '{{json .PodLink}}' NAME`, within `limit`, read.
/// `name` is a box's name that `guest::box_rule` allowed: a letter or a
/// digit first, so it never reads as a flag. No shell runs.
pub(super) async fn inspect(program: &Path, name: &str, limit: Duration) -> Result<Link, String> {
    let shown = format!("podvm inspect {name}");
    match tokio::time::timeout(limit, ran(program, name)).await {
        // The future is dropped, and with it the child, killed (kill_on_drop).
        Err(_) => Err(format!("{shown} did not end within {} s", limit.as_secs())),
        Ok(Err(why)) => Err(format!("{shown}: {why}")),
        Ok(Ok(answer)) => parse(&answer).map_err(|why| format!("{shown}: {why}")),
    }
}

/// The run of `inspect`: its output where it exited 0, else its first line
/// of stderr and its status.
async fn ran(program: &Path, name: &str) -> Result<Vec<u8>, String> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(["inspect", "-f", "{{json .PodLink}}", name])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = spawn_when_not_busy(&mut cmd)
        .await
        .map_err(|e| format!("could not run {}: {}", program.display(), podssh_ws::text::said(&e)))?;
    let (mut out, mut err) = (child.stdout.take(), child.stderr.take());
    let (mut answer, mut told) = (Vec::new(), Vec::new());
    let read_out = async {
        if let Some(out) = out.as_mut() {
            let _ = out.take(MOST_INSPECT as u64 + 1).read_to_end(&mut answer).await;
        }
        // Past the bound the child is stopped, so that its stderr ends too.
        if answer.len() > MOST_INSPECT {
            let _ = child.start_kill();
        }
    };
    let read_err = async {
        if let Some(err) = err.as_mut() {
            let _ = err.take(MOST_TOLD).read_to_end(&mut told).await;
        }
    };
    tokio::join!(read_out, read_err);
    if answer.len() > MOST_INSPECT {
        return Err(format!("its answer is past {} KiB", MOST_INSPECT / 1024));
    }
    // The pipes go first, so a child that writes more cannot hold the wait.
    drop((out, err));
    let status = child.wait().await.map_err(|e| format!("its end: {}", podssh_ws::text::said(&e)))?;
    if status.success() {
        return Ok(answer);
    }
    let told = String::from_utf8_lossy(&told);
    match told.lines().map(str::trim).find(|line| !line.is_empty()) {
        Some(line) => Err(format!("{status}: {}", plain(line))),
        None => Err(format!("{status}, and it said nothing")),
    }
}

/// How often, and how far apart, a start that met its file open for
/// writing is tried again.
const BUSY_TRIES: u32 = 5;
const BUSY_WAIT: Duration = Duration::from_millis(40);

/// `cmd` started, tried again while the kernel says that its file is open
/// for writing (ETXTBSY): an update that replaces podvm, or a fork of
/// another thread that holds a file written a moment ago.
async fn spawn_when_not_busy(cmd: &mut tokio::process::Command) -> std::io::Result<tokio::process::Child> {
    let mut tries = 1;
    loop {
        match cmd.spawn() {
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && tries < BUSY_TRIES => {
                tries += 1;
                tokio::time::sleep(BUSY_WAIT).await;
            }
            started => return started,
        }
    }
}

/// The stream to `port` of the box `name`: `podvm` found on `path`, its
/// link read, then the socket connected and the port asked.
pub(super) async fn reach(path: Option<&std::ffi::OsStr>, name: &str, port: u16) -> Result<UnixStream, String> {
    let program = super::scope::on_path(path, PROGRAM)
        .ok_or("podvm is not on serve's PATH: serve finds a box's link by podvm inspect")?;
    let link = inspect(&program, name, INSPECT_LIMIT).await?;
    let way = way(&link, port)?;
    connect(&way, port, DIAL_LIMIT, ANSWER_LIMIT).await
}

impl direct::Far for UnixStream {
    type Read = OwnedReadHalf;
    type Write = OwnedWriteHalf;
    fn halves(self) -> (OwnedReadHalf, OwnedWriteHalf) {
        self.into_split()
    }
}

/// Reach `port` of the box `name` on a task of its own, then accept the
/// channel and carry it, or refuse it with code 2 and the words of the
/// step that failed. `slot` is held until the forward ends; `mark` says it
/// in the audit log, as [`direct::open`] does for TCP.
#[allow(clippy::too_many_arguments)]
pub(super) fn open(
    channel: Channel<Msg>,
    host: String,
    name: String,
    port: u16,
    reply: ChannelOpenHandle,
    slot: Slot,
    handle: Handle,
    mut mark: Option<super::audit::Forward>,
) {
    tokio::spawn(async move {
        let _slot = slot;
        let path = std::env::var_os("PATH");
        match reach(path.as_deref(), &name, port).await {
            Ok(stream) => direct::accepted(channel, stream, reply, handle, &mut mark).await,
            Err(why) => direct::refused(reply, &format!("{host}:{port}: {why}"), &mut mark).await,
        }
    });
}

#[cfg(test)]
#[path = "podvm_link_tests.rs"]
mod tests;
