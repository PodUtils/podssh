//! The `-L` and `-D` of a mux: those of `start`, and those that `forward
//! add` and `rm` open and close while it runs. A listener is bound here, as
//! the run's own `-L` is, and served on the connection on a task of its own.

use std::sync::Arc;

use podssh_ssh::local::{LocalForward, Target};
use podssh_ssh::{Log, EXIT_FAILURE};
use serde_json::Map;
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;

use super::conn::Conn;
use crate::exitmap::sysexits::EX_USAGE;
use crate::mux::{frame, Spec};
use crate::ssh::local_bind::listeners;
use crate::ssh::local_spec::{self, Listen, LocalSpec};

/// A forward as `rm` names it: where it listens, and where it goes.
type Key = (Listen, Target);

type Reply = oneshot::Sender<Result<(), String>>;

/// What a client asks of the serving loop.
pub(super) enum Ctl {
    Open(Key, LocalForward, Reply),
    Close(Key, Reply),
    Stop,
}

/// How the forwards are bound: as the run's own `-L`.
#[derive(Clone, Copy)]
pub(super) struct Bind {
    pub gateway_ports: bool,
    pub unlink: bool,
}

/// The forwards that are open; they close when this drops.
pub(super) struct Forwards {
    conn: Conn,
    log: Arc<Log>,
    open: Vec<(Key, AbortHandle)>,
}

impl Drop for Forwards {
    fn drop(&mut self) {
        self.open.iter().for_each(|(_, task)| task.abort());
    }
}

impl Forwards {
    /// Bind and serve each of `specs`; the exit code and the line of the
    /// first that could not be.
    pub(super) async fn start(
        specs: &[LocalSpec],
        bind: Bind,
        conn: &Conn,
        log: &Arc<Log>,
    ) -> Result<Forwards, (i32, String)> {
        let mut forwards = Forwards { conn: conn.clone(), log: log.clone(), open: Vec::new() };
        if !specs.is_empty() {
            let bound = listeners(specs, bind.gateway_ports, bind.unlink, log).await?;
            for (spec, forward) in specs.iter().zip(bound) {
                forwards.serve((spec.listen.clone(), spec.target.clone()), forward);
            }
        }
        Ok(forwards)
    }

    fn serve(&mut self, key: Key, forward: LocalForward) {
        let (conn, log) = (self.conn.clone(), self.log.clone());
        let task = tokio::spawn(async move {
            podssh_ssh::local::serve(&conn, std::slice::from_ref(&forward), &log).await;
        });
        self.open.retain(|(_, task)| !task.is_finished());
        self.open.push((key, task.abort_handle()));
    }

    /// Open or close one, and answer.
    pub(super) fn act(&mut self, op: Ctl) {
        match op {
            Ctl::Open(key, forward, reply) => {
                self.serve(key, forward);
                let _ = reply.send(Ok(()));
            }
            Ctl::Close(key, reply) => {
                let found = self.open.iter().position(|(k, _)| *k == key);
                let done = found.map(|at| self.open.swap_remove(at).1.abort());
                let _ = reply.send(done.ok_or_else(|| "no such forward".to_string()));
            }
            Ctl::Stop => {}
        }
    }
}

/// `forward add` and `rm`, for a client: the reply. A refusal is 255, as a
/// master's refusal of `-O forward` is.
pub(super) async fn ask(add: bool, spec: &Spec, ctl: &mpsc::Sender<Ctl>, bind: Bind, log: &Arc<Log>) -> Vec<u8> {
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
        match listeners(std::slice::from_ref(&spec), bind.gateway_ports, bind.unlink, log).await {
            Ok(mut forwards) => match forwards.pop() {
                Some(forward) => Ctl::Open(key, forward, reply),
                None => return frame::failed(EXIT_FAILURE, "no listener was made"),
            },
            Err((_, line)) => return frame::failed(EXIT_FAILURE, &line),
        }
    } else {
        Ctl::Close(key, reply)
    };
    let ending = || frame::failed(EXIT_FAILURE, "the mux is ending");
    if ctl.send(asked).await.is_err() {
        return ending();
    }
    match answer.await {
        Ok(Ok(())) => frame::ok(Map::new()),
        Ok(Err(why)) => frame::failed(EXIT_FAILURE, &why),
        Err(_) => ending(),
    }
}
