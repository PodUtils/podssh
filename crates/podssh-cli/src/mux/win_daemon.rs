//! The daemon of a mux on Windows (T-1082): `podssh mux start` itself, sent
//! into the background as `-f` sends `podssh ssh` (T-380, T-383). In order:
//! the pipe's first instance, which is the probe of the listener and the
//! lock of the name; the connection, on the roads and the SSH client of
//! `podssh ssh`, logged in as it logs in; the `-L` and `-D` of `start`; the
//! line of ready; then each client: `check`, `stop`, `forward add` and `rm`,
//! and `exec`, each command on a channel of the one connection. It ends at
//! `stop`, when its connection ends (255), after `--control-persist` with
//! no client, or at Ctrl-C before it left the console.

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::{FuturesUnordered, StreamExt};
use podssh_ssh::local::{LocalForward, Target};
use podssh_ssh::{Connection, Log, EXIT_FAILURE};
use serde_json::{json, Map};
use tokio::net::windows::named_pipe::NamedPipeServer;
use tokio::sync::{mpsc, oneshot};

use super::frame::{self, Frames, Kind, Op};
use super::win_pipe::Listener;
use super::Spec;
use crate::exitmap::sysexits::{EX_UNAVAILABLE, EX_USAGE};
use crate::ssh::local_spec::{self, Listen};
use crate::ssh::resolve::Resolved;

/// A forward as `rm` names it: where it listens, and where it goes.
type Key = (Listen, Target);

/// What a client asks of the serving loop.
enum Ctl {
    Open(Key, LocalForward, oneshot::Sender<Result<(), String>>),
    Close(Key, oneshot::Sender<Result<(), String>>),
    Stop,
}

/// How the forwards of `forward add` are bound: as the run's own `-L`.
#[derive(Clone, Copy)]
struct Bind {
    gateway_ports: bool,
    unlink: bool,
}

/// What the daemon needs.
pub(super) struct Plan {
    pub resolved: Resolved,
    pub binding: Option<super::binding::Binding>,
    pub log: Arc<Log>,
    pub pipe: String,
    pub host: String,
    /// `--control-persist TIME`: the end after that long with no client.
    pub idle: Option<Duration>,
}

/// Serve the mux of `plan`; the exit code.
pub(super) async fn serve(plan: Plan, err: &mut dyn Write) -> i32 {
    let Plan { resolved, log, pipe, host, idle, binding } = plan;
    let mut listener = match Listener::first(&pipe) {
        Ok(listener) => listener,
        Err(e) => {
            let _ = writeln!(
                err,
                "podssh mux: {pipe}: a pipe of that name is there already (a mux of {host}, or another \
                 program's), or this user may not make it: {}",
                podssh_ws::text::said(&e)
            );
            return EX_UNAVAILABLE;
        }
    };
    // Each failure is said on the log, which is still the caller's stderr.
    let Some(handles) = crate::job::far::connect(&resolved, &log).await else { return EXIT_FAILURE };
    let Some(handle) = handles.last() else { return EXIT_FAILURE };
    let bind = Bind { gateway_ports: resolved.gateway_ports, unlink: resolved.stream_local_unlink };
    let started = if resolved.local.is_empty() {
        Vec::new()
    } else {
        match crate::ssh::local_bind::listeners(&resolved.local, bind.gateway_ports, bind.unlink, &log).await {
            Ok(forwards) => forwards,
            Err((code, line)) => {
                log.error(&line);
                podssh_ssh::run::disconnect_all(&handles).await;
                return code;
            }
        }
    };
    let keys: Vec<Key> = resolved.local.iter().map(|s| (s.listen.clone(), s.target.clone())).collect();
    log.verbose(&format!("mux: listening on {pipe}, for this user's programs only"));
    crate::detach::ready("mux");
    let started = keys.into_iter().zip(started).collect();
    let code = serve_on(handle, (&host, binding.as_ref()), &mut listener, started, bind, idle, &log).await;
    podssh_ssh::run::disconnect_all(&handles).await;
    code
}

/// The loop of the daemon, on its connection: until `stop`, the end of the
/// connection, `idle_for` with no client, or a signal. `host` is the host as
/// `start` named it, which `check` gives `list` (T-1114).
async fn serve_on(
    handle: &Connection,
    master: (&str, Option<&super::binding::Binding>),
    listener: &mut Listener,
    started: Vec<(Key, LocalForward)>,
    bind: Bind,
    idle_for: Option<Duration>,
    log: &Arc<Log>,
) -> i32 {
    let (ctl, mut asked) = mpsc::channel::<Ctl>(8);
    let mut clients = FuturesUnordered::new();
    let mut serving = FuturesUnordered::new();
    let mut cancels: Vec<(Key, oneshot::Sender<()>)> = Vec::new();
    for (key, forward) in started {
        let (cancel, cancelled) = oneshot::channel();
        cancels.push((key, cancel));
        serving.push(forwarded(handle, forward, cancelled, log));
    }
    let idle = tokio::time::sleep(idle_for.unwrap_or(Duration::MAX / 4));
    tokio::pin!(idle);
    let mut signals = crate::agent::serve::Stop::new();
    let mut say = |line: &str| log.info(&format!("mux: {line}"));
    loop {
        tokio::select! {
            accepted = listener.accept(&mut say) => match accepted {
                Ok(stream) => clients.push(client(stream, handle, master, ctl.clone(), bind, log)),
                Err(e) => {
                    log.info(&format!("mux: the pipe: {}", podssh_ws::text::said(&e)));
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            Some(()) = clients.next() => {
                if let (true, Some(d)) = (clients.is_empty(), idle_for) {
                    idle.as_mut().reset(tokio::time::Instant::now() + d);
                }
            }
            Some(op) = asked.recv() => match op {
                Ctl::Open(key, forward, reply) => {
                    let (cancel, cancelled) = oneshot::channel();
                    cancels.push((key, cancel));
                    serving.push(forwarded(handle, forward, cancelled, log));
                    let _ = reply.send(Ok(()));
                }
                Ctl::Close(key, reply) => match cancels.iter().position(|(k, _)| *k == key) {
                    Some(at) => {
                        let _ = cancels.swap_remove(at).1.send(());
                        let _ = reply.send(Ok(()));
                    }
                    None => {
                        let _ = reply.send(Err("no such forward".into()));
                    }
                },
                Ctl::Stop => return 0,
            },
            Some(()) = serving.next() => {}
            () = podssh_ssh::local::closed(handle) => {
                log.error("mux: the connection ended; the mux ends with it");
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

/// One forward, served until its cancel.
async fn forwarded(handle: &Connection, forward: LocalForward, cancelled: oneshot::Receiver<()>, log: &Arc<Log>) {
    tokio::select! {
        () = podssh_ssh::local::serve(handle, std::slice::from_ref(&forward), log) => {}
        _ = cancelled => {}
    }
}

/// One client: its request, answered; a command takes the rest of its pipe.
async fn client(
    stream: NamedPipeServer,
    handle: &Connection,
    master: (&str, Option<&super::binding::Binding>),
    ctl: mpsc::Sender<Ctl>,
    bind: Bind,
    log: &Arc<Log>,
) {
    let (mut rd, mut wr) = tokio::io::split(stream);
    let mut frames = Frames::default();
    let body = match tokio::time::timeout(super::ASK_WAIT, frames.next(&mut rd)).await {
        Ok(Ok(Some((Kind::Request, body)))) => body,
        _ => return,
    };
    let (host, binding) = master;
    let request = serde_json::from_slice::<serde_json::Value>(&body).ok();
    let guarded = request.as_ref().filter(|v| v["schema"] == 2);
    let admitted = match guarded {
        Some(req) => {
            let key = req["key"].as_str();
            let dest = req.get("destination");
            key == Some(host)
                && dest.is_some_and(|d| match (binding, d) {
                    (Some(b), serde_json::Value::String(name)) => b.admits(host, Some(name)),
                    (Some(b), serde_json::Value::Null) => b.admits(host, None),
                    (None, serde_json::Value::Null) => true,
                    _ => false,
                })
        }
        None => binding.is_none(),
    };
    if !admitted {
        let answer = frame::failed(EXIT_FAILURE, super::binding::MISMATCH);
        let _ = frame::write(&mut wr, Kind::Reply, &answer).await;
        return;
    }
    let op = match guarded {
        Some(req) => frame::parse_request(req["request"].to_string().as_bytes()),
        None => frame::parse_request(&body),
    };
    let answer = match op {
        Err(why) => frame::failed(EX_USAGE, &why),
        Ok(Op::Check) => {
            let mut fields = Map::new();
            if let Some(binding) = binding {
                fields.insert("binding".into(), json!(binding));
            }
            fields.insert("pid".into(), json!(std::process::id()));
            fields.insert("host".into(), json!(host));
            frame::ok(fields)
        }
        Ok(Op::Stop) => {
            let _ = frame::write(&mut wr, Kind::Reply, &frame::ok(Map::new())).await;
            let _ = ctl.send(Ctl::Stop).await;
            return;
        }
        Ok(Op::Forward { add, spec }) => forward(add, &spec, &ctl, bind, log).await,
        Ok(Op::Exec { command }) => {
            super::win_exec::run(handle, &command, &mut rd, &mut frames, &mut wr, log).await;
            return;
        }
    };
    let _ = frame::write(&mut wr, Kind::Reply, &answer).await;
}

/// `forward add` and `rm`: the listener bound here, as the run's own `-L`
/// is, then served by the loop; or closed. A refusal is 255, as a master's
/// refusal of `-O forward` is.
async fn forward(add: bool, spec: &Spec, ctl: &mpsc::Sender<Ctl>, bind: Bind, log: &Arc<Log>) -> Vec<u8> {
    let read = match spec {
        Spec::Local(s) => local_spec::local(s),
        Spec::Dynamic(s) => local_spec::dynamic(s),
    };
    let spec = match read {
        Ok(spec) => spec,
        Err(why) => return frame::failed(EX_USAGE, &why),
    };
    let key = (spec.listen.clone(), spec.target.clone());
    let (reply, answer) = oneshot::channel();
    let asked = if add {
        let specs = std::slice::from_ref(&spec);
        let forward = match crate::ssh::local_bind::listeners(specs, bind.gateway_ports, bind.unlink, log).await {
            Ok(mut forwards) => match forwards.pop() {
                Some(forward) => forward,
                None => return frame::failed(EXIT_FAILURE, "no listener was made"),
            },
            Err((_, line)) => return frame::failed(EXIT_FAILURE, &line),
        };
        Ctl::Open(key, forward, reply)
    } else {
        Ctl::Close(key, reply)
    };
    if ctl.send(asked).await.is_err() {
        return frame::failed(EXIT_FAILURE, "the mux is ending");
    }
    match answer.await {
        Ok(Ok(())) => frame::ok(Map::new()),
        Ok(Err(why)) => frame::failed(EXIT_FAILURE, &why),
        Err(_) => frame::failed(EXIT_FAILURE, "the mux is ending"),
    }
}
