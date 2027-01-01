//! The commands that were sent to a machine and whose end nobody saw yet, and
//! the door in front of them. Once it is shut no command goes out, however
//! long its client waited: that needs no answer of the machine. What went out
//! before can still start there, so each has an entry until its end is sure:
//! the server closed its session, gave its status, or refused it. One whose
//! connection was lost first keeps its entry.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::mux::home::pending::Records;

/// The entries of lost commands that are kept; of the older ones only the
/// number is.
const LOST_MOST: usize = 1000;
/// How long the clients of the commands that ended may take their last bytes.
const LAST_BYTES: Duration = Duration::from_secs(2);

/// Whether the connection of a command answers nothing now.
type Quiet = Box<dyn Fn() -> bool + Send + Sync>;

struct Entry {
    id: String,
    since: Instant,
    /// The server took the command.
    started: bool,
    /// Nothing of it runs, or ever will.
    over: bool,
    quiet: Quiet,
}

/// One command whose end was not seen, for a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::mux) struct Row {
    pub id: String,
    since: Instant,
    /// The server took it. Where it did not say so, the command can start as
    /// long as its bytes are on their way.
    pub started: bool,
    /// It runs, by a connection that answers; else nobody knows.
    pub running: bool,
}

impl Row {
    pub(in crate::mux) fn unknown(id: &str, age: Duration) -> Self {
        let now = Instant::now();
        Self { id: id.into(), since: now.checked_sub(age).unwrap_or(now), started: false, running: false }
    }

    pub(in crate::mux) fn value(&self) -> Value {
        let age = u64::try_from(self.since.elapsed().as_millis()).unwrap_or(u64::MAX);
        let state = if self.running { "running" } else { "unknown" };
        json!({"id": self.id, "age_ms": age, "state": state, "started": self.started})
    }

    /// The row that another process gave.
    pub(in crate::mux) fn of(value: &Value) -> Option<Row> {
        let now = Instant::now();
        let age = Duration::from_millis(value["age_ms"].as_u64()?);
        Some(Row {
            id: value["id"].as_str()?.to_string(),
            since: now.checked_sub(age).unwrap_or(now),
            started: value["started"] == true,
            running: value["state"] == "running",
        })
    }
}

/// What a drain leaves: the commands by their ids, and how many more there
/// are that nobody can name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::mux) struct Left {
    pub rows: Vec<Row>,
    pub unnamed: u64,
    /// The files of [`crate::mux::home::pending`] that hold no more than this.
    pub files: Vec<String>,
}

impl Left {
    /// Commands that nobody can name, and no other.
    pub(in crate::mux) fn unnamed(unnamed: u64) -> Left {
        Left { unnamed, ..Left::default() }
    }

    /// One that two processes know of, as its file went from one to the other,
    /// is named once.
    pub(in crate::mux) fn add(&mut self, more: Left) {
        for row in more.rows {
            if row.running || !self.rows.iter().any(|known| known.id == row.id) {
                self.rows.push(row);
            }
        }
        self.unnamed = self.unnamed.saturating_add(more.unnamed);
        self.files.extend(more.files);
    }

    pub(in crate::mux) fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.unnamed == 0
    }

    pub(in crate::mux) fn value(&self) -> Value {
        let rows: Vec<_> = self.rows.iter().map(Row::value).collect();
        json!({"remaining": rows, "unnamed": self.unnamed, "files": self.files})
    }

    pub(in crate::mux) fn of(value: &Value) -> Left {
        // A broken report cannot certify that the machine is clear.
        let mut left = Left::unnamed(value["unnamed"].as_u64().unwrap_or(1));
        let files = value["files"].as_array().into_iter().flatten();
        left.files = files.filter_map(|name| name.as_str().map(String::from)).collect();
        if let Some(rows) = value["remaining"].as_array() {
            for row in rows {
                match Row::of(row) {
                    Some(row) => left.rows.push(row),
                    None => left.unnamed = left.unnamed.saturating_add(1),
                }
            }
        } else {
            left.unnamed = left.unnamed.max(1);
        }
        left
    }
}

#[derive(Default)]
struct State {
    shut: bool,
    next: u64,
    live: BTreeMap<u64, Entry>,
    lost: VecDeque<Row>,
    /// The lost ones whose entries were too many.
    dropped: u64,
}

/// The commands of one machine in this process, over all its connections.
pub(in crate::mux) struct Sent {
    pub(super) retiring: watch::Sender<bool>,
    pub(super) retired: Option<super::gate::Retired>,
    /// Their ids on disk, in a home.
    pub(in crate::mux) records: Option<Arc<Records>>,
    state: Mutex<State>,
    changed: watch::Sender<()>,
}

impl Default for Sent {
    fn default() -> Sent {
        Self::for_owner(watch::channel(false).0, None)
    }
}

impl Sent {
    pub(in crate::mux) fn for_owner(retiring: watch::Sender<bool>, retired: Option<super::gate::Retired>) -> Self {
        Self { retiring, retired, records: None, state: Mutex::default(), changed: watch::channel(()).0 }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// An entry for the command that goes out next; none once it is shut, and
    /// then nothing may go.
    pub(super) fn admit(self: &Arc<Self>, id: Option<String>, quiet: Quiet) -> Option<Receipt> {
        let id = id.unwrap_or_else(|| format!("{:016x}", rand::random::<u64>()));
        let mut state = self.lock();
        if state.shut {
            return None;
        }
        state.next += 1;
        let key = state.next;
        state.live.insert(key, Entry { id, since: Instant::now(), started: false, over: false, quiet });
        Some(Receipt { sent: self.clone(), key })
    }

    /// No command goes out from now on.
    pub(in crate::mux) fn shut(&self) {
        self.lock().shut = true;
        self.changed.send_replace(());
    }

    pub(in crate::mux) fn is_shut(&self) -> bool {
        self.lock().shut
    }

    async fn until(&self, done: impl Fn(&State) -> bool) {
        let mut changed = self.changed.subscribe();
        while !done(&self.lock()) {
            let _ = changed.changed().await;
        }
    }

    pub(super) async fn until_shut(&self) {
        self.until(|state| state.shut).await;
    }

    /// Until each command that was sent is surely over, or nobody will learn
    /// more of it, `until` at the latest; then its client has its last bytes.
    pub(in crate::mux) async fn settled(&self, until: Instant) {
        let over = self.until(|state| state.live.values().all(|entry| entry.over));
        if tokio::time::timeout_at(until, over).await.is_ok() {
            let _ = tokio::time::timeout(LAST_BYTES, self.until(|state| state.live.is_empty())).await;
        }
    }

    /// Until the disk knows what is over.
    pub(in crate::mux) async fn written(&self) {
        if let Some(records) = &self.records {
            records.settle().await;
        }
    }

    /// A deleted home waits for commands, even ones with no local reader,
    /// but an idle SSH client must not keep the process alive.
    pub(super) async fn finished(&self) {
        self.until(|state| state.live.is_empty()).await;
    }

    pub(in crate::mux) fn left(&self) -> Left {
        let state = self.lock();
        let row = |entry: &Entry| Row {
            id: entry.id.clone(),
            since: entry.since,
            started: entry.started,
            running: entry.started && !(entry.quiet)(),
        };
        let live = state.live.values().filter(|entry| !entry.over).map(row);
        let mut left = Left { rows: state.lost.iter().cloned().chain(live).collect(), ..Left::unnamed(state.dropped) };
        drop(state);
        left.add(self.records.as_ref().map(|records| records.found()).unwrap_or_default());
        left
    }
}

/// The entry of one command, held as long as its session.
pub(super) struct Receipt {
    sent: Arc<Sent>,
    key: u64,
}

impl Receipt {
    fn mark(&self, mark: impl FnOnce(&mut Entry)) {
        self.sent.lock().live.get_mut(&self.key).map(mark);
        self.sent.changed.send_replace(());
    }

    pub(super) fn started(&self) {
        self.mark(|entry| entry.started = true);
    }

    pub(super) fn over(&self) {
        self.mark(|entry| entry.over = true);
    }
}

impl Drop for Receipt {
    fn drop(&mut self) {
        let mut state = self.sent.lock();
        if let Some(entry) = state.live.remove(&self.key).filter(|entry| !entry.over) {
            if state.lost.len() == LOST_MOST {
                state.lost.pop_front();
                state.dropped += 1;
            }
            let Entry { id, since, started, .. } = entry;
            state.lost.push_back(Row { id, since, started, running: false });
        }
        drop(state);
        self.sent.changed.send_replace(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(sent: &Sent) -> Vec<(String, bool, bool)> {
        sent.left().rows.into_iter().map(|row| (row.id, row.started, row.running)).collect()
    }

    /// What is told of a command by what was seen of it.
    #[tokio::test(start_paused = true)]
    async fn an_entry_goes_only_with_a_sure_end() {
        let sent = Arc::new(Sent::default());
        let admit = |id: &str, quiet: bool| sent.admit(Some(id.into()), Box::new(move || quiet)).unwrap();
        let (runs, silent, new, over, lost) = (
            admit("runs", false),
            admit("silent", true),
            admit("new", false),
            admit("over", false),
            admit("lost", false),
        );
        [&runs, &silent, &lost].iter().for_each(|receipt| receipt.started());
        over.over();
        drop(lost);
        let row = |id: &str, started, running| (id.to_string(), started, running);
        let all =
            [row("lost", true, false), row("runs", true, true), row("silent", true, false), row("new", false, false)];
        assert_eq!(ids(&sent), all);
        drop((runs, silent, new, over));
        assert_eq!(ids(&sent).len(), 4, "the end of the session here is no end of the command there");
        assert_eq!(Left::of(&sent.left().value()).rows.len(), 4);
        for bad in [json!({}), json!({"remaining":[{}], "unnamed":0})] {
            assert!(!Left::of(&bad).is_empty(), "a broken answer cannot certify a drain");
        }
    }

    /// A shut door lets nothing out, and the wait ends with what is out.
    #[tokio::test(start_paused = true)]
    async fn once_shut_nothing_goes_and_the_wait_ends_with_the_last_command() {
        let sent = Arc::new(Sent::default());
        let first = sent.admit(None, Box::new(|| false)).unwrap();
        sent.shut();
        assert!(sent.admit(None, Box::new(|| false)).is_none());
        let began = Instant::now();
        sent.settled(began + Duration::from_secs(5)).await;
        assert_eq!((began.elapsed(), sent.left().rows.len()), (Duration::from_secs(5), 1));
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(1)).await;
            first.over();
        });
        let began = Instant::now();
        sent.settled(began + Duration::from_secs(5)).await;
        assert_eq!((began.elapsed(), sent.left()), (Duration::from_secs(1), Left::default()));
    }

    /// The memory of a mux that runs for months has an end, and says so.
    #[test]
    fn the_oldest_lost_entries_become_a_number() {
        let sent = Arc::new(Sent::default());
        for n in 0..LOST_MOST + 3 {
            drop(sent.admit(Some(n.to_string()), Box::new(|| false)));
        }
        let left = sent.left();
        assert_eq!((left.rows.len(), left.unnamed, left.rows[0].id.as_str()), (LOST_MOST, 3, "3"));
        assert!(!left.is_empty());
    }
}
