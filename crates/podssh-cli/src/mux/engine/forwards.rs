//! The `-L` and `-D` of a mux: those of `start`, and those that `forward
//! add` and `rm` open and close while it runs. A listener is bound here, as
//! the run's own `-L` is, and served on a task of its own. It lives longer
//! than a connection: each client goes over the one that serves when it
//! comes, and waits where none does.

use std::sync::{Arc, Mutex, PoisonError};

use podssh_ssh::local::{LocalForward, Target};
use podssh_ssh::{Log, EXIT_FAILURE};
use serde_json::Map;
use tokio::task::AbortHandle;

use super::pool::Pool;
use crate::exitmap::sysexits::EX_USAGE;
use crate::mux::{frame, Spec};
use crate::ssh::local_bind::listeners;
use crate::ssh::local_spec::{self, Listen, LocalSpec};

/// A forward as `rm` names it: where it listens, and where it goes.
type Key = (Listen, Target);

/// How the forwards are bound: as the run's own `-L`.
#[derive(Clone, Copy)]
pub(super) struct Bind {
    pub gateway_ports: bool,
    pub unlink: bool,
}

/// Forwards whose listeners are bound, and that nothing serves yet.
pub(super) type Bound = Vec<(Key, LocalForward)>;

/// Bind each of `specs`; the exit code and the line of the first that could
/// not be.
pub(super) async fn listen_on(specs: &[LocalSpec], bind: Bind, log: &Arc<Log>) -> Result<Bound, (i32, String)> {
    if specs.is_empty() {
        return Ok(Vec::new());
    }
    let bound = listeners(specs, bind.gateway_ports, bind.unlink, log).await?;
    Ok(specs.iter().map(|spec| (spec.listen.clone(), spec.target.clone())).zip(bound).collect())
}

/// The forwards that are open; they close when this drops.
pub(super) struct Forwards {
    pool: Arc<Pool>,
    log: Arc<Log>,
    bind: Bind,
    open: Mutex<Vec<(Key, AbortHandle)>>,
}

impl Drop for Forwards {
    fn drop(&mut self) {
        self.close();
    }
}

impl Forwards {
    pub(super) fn new(pool: &Arc<Pool>, bind: Bind, log: &Arc<Log>) -> Forwards {
        Forwards { pool: pool.clone(), log: log.clone(), bind, open: Mutex::default() }
    }

    pub(super) fn serve(&self, bound: Bound) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.retain(|(_, task)| !task.is_finished());
        for (key, forward) in bound {
            let (pool, log) = (self.pool.clone(), self.log.clone());
            let task = tokio::spawn(async move {
                podssh_ssh::local::serve_on(&*pool, std::slice::from_ref(&forward), &log).await;
            });
            open.push((key, task.abort_handle()));
        }
    }

    pub(super) fn close(&self) {
        let open = std::mem::take(&mut *self.open.lock().unwrap_or_else(PoisonError::into_inner));
        open.iter().for_each(|(_, task)| task.abort());
    }

    /// `forward add` and `rm`, for a client: the reply. A refusal is 255, as
    /// a master's refusal of `-O forward` is.
    pub(super) async fn ask(&self, add: bool, spec: &Spec) -> Vec<u8> {
        let read = match spec {
            Spec::Local(s) => local_spec::local(s),
            Spec::Dynamic(s) => local_spec::dynamic(s),
        };
        let spec = match read {
            Ok(spec) => spec,
            Err(why) => return frame::failed(EX_USAGE, &why),
        };
        if add {
            return match listen_on(std::slice::from_ref(&spec), self.bind, &self.log).await {
                Ok(bound) => {
                    self.serve(bound);
                    frame::ok(Map::new())
                }
                Err((_, line)) => frame::failed(EXIT_FAILURE, &line),
            };
        }
        let key = (spec.listen, spec.target);
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        match open.iter().position(|(k, _)| *k == key) {
            Some(at) => {
                open.swap_remove(at).1.abort();
                frame::ok(Map::new())
            }
            None => frame::failed(EXIT_FAILURE, "no such forward"),
        }
    }
}
