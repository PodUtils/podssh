//! What the tunnels keep with one connection: its far listeners, the helper
//! where its sshd forbids forwards, whether its far process was asked for, and
//! the questions of who has a port, which go together in one session.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use podssh_ssh::warm::helper::Helper;
use podssh_ssh::warm::listeners::{At, Far, Listener, Listeners, On};
use podssh_ssh::warm::upstream::{Kind, Refused, Sink};
use tokio::sync::oneshot;

use super::held::{self, Marks, Port};
use super::Hub;
use crate::mux::engine::link::Conn;
use crate::mux::engine::pool::{Ssh, WarmConn};

/// How long the questions of one moment are collected: the refusals of one
/// flight come together.
const COLLECT: Duration = Duration::from_millis(5);

type Asking = (u32, oneshot::Sender<Port>);

pub(in crate::mux::engine) struct Side {
    /// No other connection of this process has it.
    pub(super) number: u64,
    pub(super) listeners: Arc<Listeners>,
    ssh: Ssh,
    far: Arc<dyn Far>,
    /// It lives as long as the connection, once something needed it.
    helper: tokio::sync::Mutex<Option<Arc<Helper>>>,
    watched: AtomicBool,
    asking: Mutex<Vec<Asking>>,
    /// Who has it asks for all that wait.
    turn: tokio::sync::Mutex<()>,
    /// The sessions that ask for this process, and no client.
    own: AtomicUsize,
}

/// A session that asks for this process: it is no work that a process waits
/// for before it ends, however long its server takes to answer.
struct Own<'a>(&'a AtomicUsize);

impl Drop for Own<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Side {
    pub(in crate::mux::engine) fn new(ssh: Ssh, listeners: Arc<Listeners>) -> Side {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Side {
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            listeners,
            far: Arc::new(On(ssh.clone())),
            ssh,
            helper: tokio::sync::Mutex::default(),
            watched: AtomicBool::new(false),
            asking: Mutex::default(),
            turn: tokio::sync::Mutex::default(),
            own: AtomicUsize::new(0),
        }
    }

    /// Count one session of this process, for as long as it is held.
    fn own_session(&self) -> Own<'_> {
        self.own.fetch_add(1, Ordering::SeqCst);
        Own(&self.own)
    }

    /// The sessions that ask for this process now.
    pub(in crate::mux::engine) fn own(&self) -> usize {
        self.own.load(Ordering::SeqCst)
    }

    /// Whether the far side listens for somebody on this connection.
    pub(in crate::mux::engine) fn listens(&self) -> bool {
        self.listeners.count() > 0
    }

    pub(super) async fn listen(
        &self,
        at: &At,
        owner: String,
        sink: Sink,
        place: Box<dyn podssh_ssh::warm::upstream::Place>,
    ) -> Result<Listener, Refused> {
        self.listeners.listen_with(self.far.clone(), at.clone(), owner, sink, Some(place)).await
    }

    /// Listen through the helper.
    pub(super) async fn listen_by_helper(
        &self,
        marks: &Marks,
        at: &At,
        owner: String,
        sink: Sink,
        place: Box<dyn podssh_ssh::warm::upstream::Place>,
    ) -> Result<(Listener, Arc<Helper>), Refused> {
        let helper = self.helper(marks).await?;
        let listener = self.listeners.listen_with(helper.clone(), at.clone(), owner, sink, Some(place)).await?;
        Ok((listener, helper))
    }

    /// The helper of this connection, started where none runs.
    pub(in crate::mux::engine) async fn helper(&self, marks: &Marks) -> Result<Arc<Helper>, Refused> {
        let mut running = self.helper.lock().await;
        if let Some(helper) = running.as_ref().filter(|helper| !helper.is_closed()) {
            return Ok(helper.clone());
        }
        // Not one of the pool: it is no work that keeps a connection.
        let channel = self.ssh.channel_open_session().await.map_err(|e| {
            let why = podssh_ssh::run::describe(&e);
            Refused::new(
                "sessions_full",
                Kind::Retry,
                format!("no session for the helper that carries forwards: {why}"),
            )
        })?;
        let helper = Arc::new(Helper::start(channel, self.listeners.clone()).await?);
        if let Some(mark) = held::Mark::read(&helper.mark) {
            marks.is(self.number, mark);
        }
        *running = Some(helper.clone());
        Ok(helper)
    }

    fn take(&self) -> Vec<Asking> {
        std::mem::take(&mut *self.asking.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Learn once which far process `conn` is, and note its end.
pub(super) fn watch(hub: &Arc<Hub>, conn: &Arc<WarmConn>) {
    if conn.side.watched.swap(true, Ordering::SeqCst) {
        return;
    }
    let (hub, conn, number) = (hub.clone(), conn.clone(), conn.side.number);
    let (asker, asked) = (hub.clone(), conn.clone());
    let mark = async move {
        let Ok((channel, _place)) = asked.sessions.get().await else { return };
        let _own = asked.side.own_session();
        match tokio::time::timeout(held::LIMIT, held::mark(channel)).await {
            Ok(Ok(mark)) => asker.marks.is(number, mark),
            Ok(Err(why)) => {
                asker.log.verbose(&format!("mux: a port that this connection leaves behind stays held: {why}"))
            }
            Err(_) => {}
        }
    };
    tokio::spawn(async move {
        tokio::pin!(mark);
        tokio::select! {
            () = &mut mark => drop(conn.closed().await),
            _ = conn.closed() => {}
        }
        hub.marks.ended(number);
    });
}

/// Who has `port` on the machine, once each dead session of ours that may
/// have it is ended.
pub(super) async fn look(marks: &Marks, conn: &WarmConn, port: u32) -> Port {
    let (tell, mut told) = oneshot::channel();
    conn.side.asking.lock().unwrap_or_else(PoisonError::into_inner).push((port, tell));
    let turn = tokio::select! {
        biased;
        said = &mut told => return said.unwrap_or(Port::Unknown),
        turn = conn.side.turn.lock() => turn,
    };
    if let Ok(said) = told.try_recv() {
        return said;
    }
    tokio::time::sleep(COLLECT).await;
    let asking = conn.side.take();
    let ports: Vec<u32> = asking.iter().map(|(port, _)| *port).collect();
    let looked = tokio::time::timeout(held::LIMIT, async {
        let (channel, _place) = conn.sessions.get().await.ok()?;
        let _own = conn.side.own_session();
        Some(held::look(channel, &ports, marks).await)
    });
    let said = looked.await.ok().flatten().unwrap_or_default();
    let mut mine = Port::Unknown;
    for (one, tell) in asking {
        let what = said.get(&one).cloned().unwrap_or(Port::Unknown);
        if one == port {
            mine = what.clone();
        }
        let _ = tell.send(what);
    }
    drop(turn);
    mine
}
