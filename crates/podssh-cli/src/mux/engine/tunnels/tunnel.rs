//! One tunnel: where it listens and where it goes, where it stands, and its
//! row in the contract.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use podssh_ssh::local::Target;
use podssh_ssh::warm::listeners::At;
use podssh_ssh::warm::upstream::{Kind, Refused};
use podssh_ssh::{Log, RemoteTarget};
use serde_json::{json, Value};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::{Aim, Place};
use crate::mux::engine::status::time;
use crate::ssh::local_spec::Listen;

/// The word of the contract for where a tunnel stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Word {
    Up,
    /// It comes by itself, once the machine or the port is there.
    Waiting,
    /// The machine or this host said no. It is asked again all the same.
    Refused,
}

/// Why a tunnel is not up, or why its last connection failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Trouble {
    pub(super) text: String,
    pub(super) code: &'static str,
    pub(super) kind: Kind,
    /// `own_dead_session` or `foreign`.
    pub(super) held_by: Option<&'static str>,
    pub(super) held_name: Option<String>,
}

impl From<Refused> for Trouble {
    fn from(refused: Refused) -> Trouble {
        Trouble { text: refused.text, code: refused.code, kind: refused.kind, held_by: None, held_name: None }
    }
}

/// Where a tunnel stands.
#[derive(Clone)]
pub(super) struct Live {
    pub(super) spec: String,
    pub(super) aim: Aim,
    pub(super) word: Word,
    pub(super) since: SystemTime,
    pub(super) trouble: Option<Trouble>,
    /// The port that it got, where the far side chose it.
    pub(super) port: u32,
}

pub(super) struct Tunnel {
    /// `R`, `L` or `D`.
    pub(super) kind: char,
    pub(super) place: Place,
    pub(super) live: watch::Sender<Live>,
    pub(super) open: AtomicU64,
    pub(super) total: AtomicU64,
    pub(super) stop: watch::Sender<bool>,
    /// Ends once it is over: true where nothing of it has the port, for sure.
    pub(super) task: Mutex<Option<JoinHandle<bool>>>,
}

/// One stream in the counts of its tunnel, until it drops.
pub(super) struct Counted(Arc<Tunnel>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Tunnel {
    /// Whether it is the `-R` of a client of the mux.
    pub(super) fn is_lent(&self) -> bool {
        matches!(self.live.borrow().aim, Aim::Give(_))
    }

    /// Where it listens on the far side: with the port that it got, where the
    /// machine chose one.
    pub(super) fn at(&self) -> Option<At> {
        match &self.place {
            Place::Far(At::Port(address, 0)) => Some(At::Port(address.clone(), self.live.borrow().port)),
            Place::Far(at) => Some(at.clone()),
            Place::Near(_) => None,
        }
    }

    /// Who has its place, as the words after "is held by".
    pub(super) fn owner(&self) -> String {
        match self.is_lent() {
            true => "an ssh -R that runs through this mux".into(),
            false => format!("the standing tunnel {} of this mux", self.name()),
        }
    }

    /// Whether it waits for a connection, and says so.
    pub(super) fn is_lost(&self) -> bool {
        self.live.borrow().trouble.as_ref().is_some_and(|t| t.code == "connection_lost")
    }

    pub(super) fn counted(self: &Arc<Self>) -> Counted {
        self.open.fetch_add(1, Ordering::SeqCst);
        self.total.fetch_add(1, Ordering::SeqCst);
        Counted(self.clone())
    }

    pub(super) fn aim(&self) -> Aim {
        self.live.borrow().aim.clone()
    }

    pub(super) fn name(&self) -> String {
        format!("-{} {}", self.kind, self.live.borrow().spec)
    }

    /// It stands at `word` from now on. The log hears of a change, not of
    /// each try.
    pub(super) fn stands(&self, word: Word, trouble: Option<Trouble>, log: &Log) {
        let mut news = None;
        self.live.send_modify(|live| {
            let text = |t: &Option<Trouble>| t.as_ref().map(|t| t.text.clone());
            let other = live.word != word;
            if other || (word != Word::Up && text(&live.trouble) != text(&trouble)) {
                let why = text(&trouble).map(|text| format!(": {text}")).unwrap_or_default();
                let said = match word {
                    Word::Up => "is up".to_string(),
                    Word::Waiting => format!("waits{why}"),
                    Word::Refused => format!("is refused, and asked for again{why}"),
                };
                news = Some(format!("mux: the tunnel -{} {} {said}", self.kind, live.spec));
            }
            if other {
                live.since = SystemTime::now();
            }
            live.word = word;
            live.trouble = trouble;
        });
        if let Some(line) = news {
            log.info(&line);
        }
    }

    /// One of its connections could not be carried: the tunnel stays as it
    /// is, and says why.
    pub(super) fn failed(&self, text: String) {
        let trouble = Trouble::from(Refused::new("forward_target_down", Kind::Retry, text));
        self.live.send_modify(|live| live.trouble = Some(trouble));
    }

    /// One of its connections was carried: the last failure is over.
    pub(super) fn worked(&self) {
        self.live.send_if_modified(|live| live.word == Word::Up && live.trouble.take().is_some());
    }

    /// The row of the contract.
    pub(super) fn row(&self, machine: &str) -> Value {
        let live = self.live.borrow();
        let port = |port: u32| (port > 0).then_some(port);
        let far_target = |target: &Target| if let Target::Tcp { port, .. } = target { u32::from(*port) } else { 0 };
        let (remote, local) = match (&self.place, &live.aim) {
            (Place::Far(At::Port(..)), Aim::Here(RemoteTarget::Tcp { port, .. })) => (live.port, u32::from(*port)),
            (Place::Far(_), _) => (live.port, 0),
            (Place::Near(Listen::Port { port, .. }), Aim::There(target)) => (far_target(target), u32::from(*port)),
            (Place::Near(_), Aim::There(target)) => (far_target(target), 0),
            _ => (0, 0),
        };
        let trouble = live.trouble.as_ref();
        json!({
            "machine": machine,
            "kind": self.kind.to_string(),
            "spec": live.spec,
            "remote_port": port(remote),
            "local_port": port(local),
            "state": match live.word {
                Word::Up => "up",
                Word::Waiting => "waiting",
                Word::Refused => "refused",
            },
            "up": live.word == Word::Up,
            "since": time(Some(live.since)),
            "last_error": trouble.map(|t| &t.text),
            "reason_code": trouble.map(|t| t.code),
            "held_by": trouble.and_then(|t| t.held_by),
            "held_by_name": trouble.and_then(|t| t.held_name.as_ref()),
            "connections_open": self.open.load(Ordering::SeqCst),
            "connections_total": self.total.load(Ordering::SeqCst),
        })
    }
}
