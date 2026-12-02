//! The loop of an SFTP session (T-1083): reads and writes are answered side
//! by side, [`MAX_QUEUE`] at most and [`QUEUE_BYTES`] of data at most, each
//! reply with its request's id as its call ends; each other request alone,
//! once those before it ended. A full queue reads no more of the input: the
//! channel's pipe fills, the window stops, and the client waits, so the
//! memory of a session does not grow with what a client sends.
//!
//! **Order.** Requests start in their order. A read or a write waits for
//! each one before it on the same handle whose bytes it overlaps, where one
//! of the two writes: so a read sees each write that came before it, and two
//! writes to one place land in their order. Writes to distinct places of one
//! handle may end in any order, as SFTP allows (each reply carries its id).
//! A handle opened to append writes at its end whatever the offset, so its
//! writes keep their order. Each other request (open, close, stat, a digest,
//! a rename...) waits until nothing is in flight, and nothing starts until
//! it ended: a close follows the writes before it, a digest covers them
//! (T-150), and a rename sees the file whole.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures_util::future::BoxFuture;
use futures_util::stream::{FuturesUnordered, StreamExt};
use russh_sftp::protocol::{Data, Packet, Read, StatusCode, Write};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

use super::answer::{status, Refusal, Session};
use super::frames::Frames;
use super::worker::{Failed, Worker};
use super::{encode, fs, is_request, version, MAX_QUEUE, MAX_READ, MAX_STUCK, QUEUE_BYTES, SSH_FXP_INIT};

/// A request as the loop takes it.
enum Asked {
    /// A reply now, with no call: a packet that is no request, or that does
    /// not parse.
    Reply(Packet),
    /// A read or a write, beside the others.
    Io(Io),
    /// Each other request, alone.
    Alone(Packet),
}

enum Io {
    Read(Read),
    Write(Write),
}

/// The end of a call in flight.
struct Done {
    slot: u64,
    id: u32,
    handle: String,
    what: String,
    /// The reply, or why the call gave none.
    ended: Result<Packet, Failed>,
}

/// The bytes of one handle that a call in flight reads or writes.
struct Range {
    slot: u64,
    handle: String,
    start: u64,
    end: u64,
    write: bool,
    bytes: u64,
}

/// The calls in flight.
struct Queue {
    running: FuturesUnordered<BoxFuture<'static, Done>>,
    ranges: Vec<Range>,
    bytes: u64,
    next: u64,
}

impl Queue {
    fn new() -> Queue {
        Queue { running: FuturesUnordered::new(), ranges: Vec::new(), bytes: 0, next: 0 }
    }

    fn len(&self) -> usize {
        self.ranges.len()
    }

    fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Whether a call on `handle` over `start..end` must wait for one in
    /// flight: both on the same bytes, and one of them writes.
    fn clashes(&self, handle: &str, start: u64, end: u64, write: bool) -> bool {
        self.ranges.iter().any(|r| r.handle == handle && (r.write || write) && r.start < end && start < r.end)
    }

    /// `done` ended: its room is free, and its reply is made. A call that
    /// gave no answer closes its handle.
    fn finish(&mut self, session: &mut Session, done: Done) -> Packet {
        if let Some(at) = self.ranges.iter().position(|r| r.slot == done.slot) {
            let range = self.ranges.swap_remove(at);
            self.bytes = self.bytes.saturating_sub(range.bytes);
        }
        match done.ended {
            Ok(reply) => reply,
            Err(failed) => {
                let closed = matches!(failed, Failed::Stuck(_)) && session.close_stuck(&done.handle);
                Refusal::failed(&done.what, &failed, closed).packet(done.id)
            }
        }
    }

    /// Start `io` when it may start now: Ok with a reply that needs no call
    /// (its handle is not open), or with nothing once it is in flight; Err
    /// with `io` back when it waits for a call in flight.
    fn start(&mut self, session: &Session, io: Io) -> Result<Option<Packet>, Io> {
        let (id, handle, offset, cost, write) = match &io {
            // A longer read is cut to the limit, as sftp-server cuts it; the
            // client reads on from where the data ended.
            Io::Read(r) => (r.id, &r.handle, r.offset, u64::from(r.len.min(MAX_READ)), false),
            Io::Write(w) => (w.id, &w.handle, w.offset, w.data.len() as u64, true),
        };
        let (file, append) = match session.open_file(handle) {
            Ok(open) => open,
            Err(refusal) => return Ok(Some(refusal.packet(id))),
        };
        let (start, end) = if write && append { (0, u64::MAX) } else { (offset, offset.saturating_add(cost)) };
        // An empty queue takes any call, so that none waits for ever.
        let full = self.len() >= MAX_QUEUE || self.bytes.saturating_add(cost) > QUEUE_BYTES;
        if !self.is_empty() && (full || self.clashes(handle, start, end, write)) {
            return Err(io);
        }
        self.next += 1;
        let slot = self.next;
        let handle = handle.clone();
        self.ranges.push(Range { slot, handle: handle.clone(), start, end, write, bytes: cost });
        self.bytes = self.bytes.saturating_add(cost);
        let worker = session.worker();
        self.running.push(Box::pin(call(worker, slot, handle, file, io)));
        Ok(None)
    }
}

/// One read or write on the session's threads.
async fn call(worker: Worker, slot: u64, handle: String, file: Arc<File>, io: Io) -> Done {
    let limit = worker.limit();
    let (id, what, ended) = match io {
        Io::Read(r) => {
            let (id, offset, len) = (r.id, r.offset, r.len.min(MAX_READ));
            let what = format!("read at {offset}");
            let ended = match worker.call_within(limit, move || fs::read_at(&file, offset, len)).await {
                Ok(Ok(data)) if data.is_empty() => Ok(Refusal::eof().packet(id)),
                Ok(Ok(data)) => Ok(Packet::Data(Data { id, data })),
                Ok(Err(e)) => Ok(Refusal::io(&what, &e).packet(id)),
                Err(failed) => Err(failed),
            };
            (id, what, ended)
        }
        Io::Write(w) => {
            let (id, offset, data) = (w.id, w.offset, w.data);
            let what = format!("write at {offset}");
            let ended = match worker.call_within(limit, move || fs::write_at(&file, offset, &data)).await {
                Ok(Ok(())) => Ok(status(id, StatusCode::Ok, "Success")),
                Ok(Err(e)) => Ok(Refusal::io(&what, &e).packet(id)),
                Err(failed) => Err(failed),
            };
            (id, what, ended)
        }
    };
    Done { slot, id, handle, what, ended }
}

/// What the loop does with a packet of the session: Err ends the session.
fn asked(mut body: Bytes) -> Result<Asked, String> {
    let kind = body[0];
    // The id follows the type in each request but INIT.
    let id = body.get(1..5).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    if kind == SSH_FXP_INIT {
        return Err("a second SSH_FXP_INIT".into());
    }
    if !is_request(kind) {
        let words = format!("the packet type {kind} is no request served here");
        return Ok(Asked::Reply(status(id, StatusCode::OpUnsupported, words)));
    }
    Ok(match Packet::try_from(&mut body) {
        Ok(Packet::Read(r)) => Asked::Io(Io::Read(r)),
        Ok(Packet::Write(w)) => Asked::Io(Io::Write(w)),
        Ok(packet) => Asked::Alone(packet),
        Err(e) => {
            let words = format!("a packet of type {kind} that does not parse: {}", podssh_ws::text::said(&e));
            Asked::Reply(status(id, StatusCode::BadMessage, words))
        }
    })
}

/// Send one reply, whole.
async fn send<W: AsyncWrite + Unpin>(output: &mut W, packet: Packet) -> Result<(), String> {
    let bytes = encode(packet)?;
    let failed = |e: std::io::Error| format!("the reply could not be sent: {}", podssh_ws::text::said(&e));
    output.write_all(&bytes).await.map_err(failed)?;
    output.flush().await.map_err(failed)
}

/// The end of a session that left [`MAX_STUCK`] calls.
fn check_stuck(session: &Session) -> Result<(), String> {
    if session.stuck() >= MAX_STUCK {
        return Err(format!("{MAX_STUCK} file-system calls gave no answer: the session ends"));
    }
    Ok(())
}

/// Serve SFTP on `input` and `output` until the input ends. `home` is where
/// a relative path starts; `limit` bounds each file-system call. `Err` is
/// why the session ended early: a packet that breaks the protocol, a
/// channel that failed, or [`MAX_STUCK`] calls left.
pub async fn serve<R, W>(mut input: R, mut output: W, home: PathBuf, limit: Duration) -> Result<(), String>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut frames = Frames::new();
    // As sftp-server: the first packet is INIT, and there is one.
    let Some(first) = frames.next(&mut input).await? else { return Ok(()) };
    if first[0] != SSH_FXP_INIT {
        return Err(format!("the first packet is of type {}, and SSH_FXP_INIT comes first", first[0]));
    }
    send(&mut output, version()).await?;
    let mut session = Session::new(home, Worker::new(limit));
    let mut queue = Queue::new();
    // A request that waits for its turn: the input is not read meanwhile.
    let mut held: Option<Asked> = None;
    let mut ended = false;
    loop {
        match held.take() {
            Some(Asked::Reply(reply)) => send(&mut output, reply).await?,
            Some(Asked::Alone(packet)) if queue.is_empty() => {
                let reply = session.answer(packet).await;
                send(&mut output, reply).await?;
                check_stuck(&session)?;
            }
            Some(Asked::Io(io)) => match queue.start(&session, io) {
                Ok(Some(reply)) => send(&mut output, reply).await?,
                Ok(None) => {}
                Err(io) => held = Some(Asked::Io(io)),
            },
            waiting => held = waiting,
        }
        if ended && held.is_none() && queue.is_empty() {
            return Ok(());
        }
        tokio::select! {
            Some(done) = queue.running.next(), if !queue.running.is_empty() => {
                let reply = queue.finish(&mut session, done);
                send(&mut output, reply).await?;
                check_stuck(&session)?;
            }
            packet = frames.next(&mut input), if held.is_none() && !ended && queue.len() < MAX_QUEUE => {
                match packet? {
                    Some(body) => held = Some(asked(body)?),
                    None => ended = true,
                }
            }
            // Not reached: a request held waits only for a call in flight.
            else => return Err("the queue of requests stopped with nothing in flight".into()),
        }
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
