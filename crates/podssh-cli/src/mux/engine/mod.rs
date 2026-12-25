//! The engine of a mux: `podssh mux start` itself, sent into the background
//! as `-f` sends `podssh ssh` (T-380, T-383), the same on each system. In
//! order: the local listener, whose bind is the probe and the lock of the
//! name; the connection, on the roads and the SSH client of `podssh ssh`,
//! logged in as it logs in; the `-L` and `-D` of `start`; the line of ready;
//! then each client: `check`, `stop`, `forward add` and `rm`, and `exec`,
//! each command on a session of the one connection. It ends at `stop`, when
//! its connection ends (255), after `--control-persist` with no client, or at
//! a signal.
//!
//! Its parts: `conn.rs` (the connection), `pool.rs` (its sessions, some open
//! before they are asked for), `exec.rs` (one command), `forwards.rs` (`-L`
//! and `-D`). All that they know is in [`Engine`], and in no variable of the
//! process.

mod conn;
mod exec;
mod forwards;
// The loop below does not use it yet.
#[allow(dead_code)]
pub(crate) mod link;
mod pool;

use std::io::Write;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use podssh_ssh::{Log, EXIT_FAILURE};
use serde_json::{json, Map};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use self::conn::Conn;
use self::forwards::{Bind, Ctl, Forwards};
use self::pool::Pool;
use super::binding::{self, Binding};
use super::frame::{self, Frames, Kind, Op};
use super::local::Listener;
use crate::ssh::resolve::Resolved;

/// How long the clients have to hear that the connection ended.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// What the engine needs.
pub(super) struct Plan {
    pub resolved: Resolved,
    pub log: Arc<Log>,
    /// Where it listens: a socket or a pipe.
    pub place: String,
    pub host: String,
    /// `--mux-key`: the login that the handle, which is `host`, stands for.
    pub binding: Option<Binding>,
    /// `--control-persist TIME`: the end after that long with no client.
    pub idle: Option<Duration>,
    /// How many sessions wait open for the next commands.
    pub ahead: usize,
}

/// What each client of one engine shares.
struct Engine {
    pool: Arc<Pool>,
    host: String,
    binding: Option<Binding>,
    ctl: mpsc::Sender<Ctl>,
    bind: Bind,
    log: Arc<Log>,
}

/// Serve the mux of `plan`; the exit code.
pub(super) async fn serve(plan: Plan, err: &mut dyn Write) -> i32 {
    let Plan { resolved, log, place, host, binding, idle, ahead } = plan;
    let mut listener = match Listener::first(&place, &host) {
        Ok(listener) => listener,
        Err((code, why)) => {
            let _ = writeln!(err, "podssh mux: {why}");
            return code;
        }
    };
    // Each failure is said on the log, which is still the caller's stderr.
    let Some(conn) = Conn::open(&resolved, &log).await else { return EXIT_FAILURE };
    let bind = Bind { gateway_ports: resolved.gateway_ports, unlink: resolved.stream_local_unlink };
    let forwards = match Forwards::start(&resolved.local, bind, &conn, &log).await {
        Ok(forwards) => forwards,
        Err((code, line)) => {
            log.error(&line);
            conn.end().await;
            return code;
        }
    };
    log.verbose(&format!("mux: listening on {place}, for this user's programs only"));
    let pool = Pool::start(conn.clone(), &host, ahead, &log);
    crate::detach::ready("mux");
    let (ctl, asked) = mpsc::channel::<Ctl>(8);
    let engine = Arc::new(Engine { pool, host, binding, ctl, bind, log });
    let code = turn(&engine, &mut listener, forwards, asked, idle).await;
    conn.end().await;
    code
}

/// The loop of the engine: until `stop`, the end of the connection,
/// `idle_for` with no client, or a signal.
async fn turn(
    engine: &Arc<Engine>,
    listener: &mut Listener,
    mut forwards: Forwards,
    mut asked: mpsc::Receiver<Ctl>,
    idle_for: Option<Duration>,
) -> i32 {
    let log = &engine.log;
    let mut clients = JoinSet::new();
    let idle = tokio::time::sleep(idle_for.unwrap_or(Duration::MAX / 4));
    tokio::pin!(idle);
    let mut signals = crate::agent::serve::Stop::new();
    let mut say = |line: &str| log.info(&format!("mux: {line}"));
    let closed = engine.pool.conn().closed();
    tokio::pin!(closed);
    loop {
        tokio::select! {
            accepted = listener.accept(&mut say) => match accepted {
                Ok(stream) => {
                    clients.spawn(client(stream, engine.clone()));
                }
                Err(e) => {
                    log.info(&format!("mux: the local listener: {}", podssh_ws::text::said(&e)));
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            Some(_) = clients.join_next() => {
                if let (true, Some(d)) = (clients.is_empty(), idle_for) {
                    idle.as_mut().reset(tokio::time::Instant::now() + d);
                }
            }
            Some(op) = asked.recv() => match op {
                Ctl::Stop => return 0,
                op => forwards.act(op),
            },
            () = &mut closed => {
                log.error("mux: the connection ended; the mux ends with it");
                engine.pool.end("the connection ended");
                let _ = tokio::time::timeout(LAST_WORDS, async { while clients.join_next().await.is_some() {} }).await;
                return EXIT_FAILURE;
            }
            () = &mut idle, if idle_for.is_some() && clients.is_empty() => {
                log.verbose("mux: no client for the time of --control-persist; the mux ends");
                return 0;
            }
            code = signals.next() => return code,
        }
    }
}

/// One client: its request, answered; a command takes the rest of its
/// stream.
async fn client<S>(mut stream: S, engine: Arc<Engine>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut frames = Frames::default();
    match tokio::time::timeout(super::ASK_WAIT, frames.first(&mut stream)).await {
        Ok(Ok(Some(b'S'))) => return speaks_ssh(Replayed::new(frames.into_rest(), stream), engine).await,
        Ok(Ok(Some(_))) => {}
        _ => return,
    }
    let (mut rd, mut wr) = tokio::io::split(stream);
    let body = match tokio::time::timeout(super::ASK_WAIT, frames.next(&mut rd)).await {
        Ok(Ok(Some((Kind::Request, body)))) => body,
        _ => return,
    };
    let answer = match binding::opened(&body, &engine.host, engine.binding.as_ref()) {
        Err((code, why)) => frame::refused(code, &why),
        Ok(Op::Check) => {
            let mut fields = Map::new();
            fields.insert("pid".into(), json!(std::process::id()));
            fields.insert("host".into(), json!(engine.host));
            if let Some(binding) = &engine.binding {
                fields.insert("binding".into(), json!(binding));
            }
            frame::ok(fields)
        }
        Ok(Op::Stop) => {
            let _ = frame::write(&mut wr, Kind::Reply, &frame::ok(Map::new())).await;
            let _ = engine.ctl.send(Ctl::Stop).await;
            return;
        }
        Ok(Op::Forward { add, spec }) => forwards::ask(add, &spec, &engine.ctl, engine.bind, &engine.log).await,
        Ok(Op::Exec(ask)) => {
            return exec::run(&engine.pool, &engine.host, ask, rd, frames, &mut wr).await;
        }
    };
    let _ = frame::write(&mut wr, Kind::Reply, &answer).await;
}

/// A client whose first byte is `S`: it speaks SSH, as stock `ssh`, `scp` and
/// `git` do. The SSH server of this stream takes it from here, with the pool
/// as its [`podssh_ssh::warm::upstream::Upstream`]: `engine.pool.clone()`.
async fn speaks_ssh<S>(stream: Replayed<S>, engine: Arc<Engine>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    engine.log.info("mux: closed a client that speaks SSH: this mux does not serve it yet");
    drop(stream);
}

/// A stream whose first bytes were read already, and are read again.
struct Replayed<S> {
    head: Vec<u8>,
    at: usize,
    inner: S,
}

impl<S> Replayed<S> {
    fn new(head: Vec<u8>, inner: S) -> Self {
        Replayed { head, at: 0, inner }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Replayed<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let left = &self.head[self.at..];
        if left.is_empty() {
            return Pin::new(&mut self.inner).poll_read(cx, buf);
        }
        let n = left.len().min(buf.remaining());
        buf.put_slice(&left[..n]);
        self.at += n;
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Replayed<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, data)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncReadExt;

    use super::*;

    /// The bytes that told who speaks come first again, then the stream's.
    #[tokio::test]
    async fn a_replayed_stream_gives_each_byte_once() {
        for head in ["", "S", "SSH-2.0-x\r\n"] {
            let mut stream = Replayed::new(head.as_bytes().to_vec(), std::io::Cursor::new(b"rest".to_vec()));
            let mut got = String::new();
            stream.read_to_string(&mut got).await.unwrap();
            assert_eq!(got, format!("{head}rest"));
        }
    }
}
