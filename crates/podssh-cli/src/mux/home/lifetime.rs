//! The end of a home by itself: once nothing used it for a time (`start
//! --until-idle`), or with the process that it is for (`--while-pid`). The
//! guard looks, and each process of the machines has the last word: in one
//! step it says that nothing is in use there and takes nothing any more, so
//! no command is lost between the two. What runs goes on to its end.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pod_core::lock::FileLock;
use serde_json::{json, Value};
use tokio::time::Instant;

use super::place::{self, Home, Who};
use super::registry::Registry;
use super::{process, wire};
use crate::mux::engine::gate;

/// How often the process that the home is for is looked at.
const OWNER: Duration = Duration::from_secs(2);
/// The longest wait for a look at what stands, which can end by the clock.
const STANDS: Duration = Duration::from_secs(10);
const SOON: Duration = Duration::from_secs(1);
/// How long a process has for its answer, and how often one that gives none
/// is asked before it is ended.
const ASK: Duration = Duration::from_secs(2);
const TRIES: u32 = 5;
/// The words of the stop mark of such an end. What still runs goes on under
/// it, and ends under the mark of `mux stop --all`.
const MARK: &str = "the home ended by itself; podssh mux start removes this\n";

pub(super) fn mark(home: &Home) -> std::io::Result<()> {
    place::replace(&home.stopped(), MARK.as_bytes())
}

/// Whether the home ended by itself, and nobody started it since.
pub(super) fn has_ended(home: &Home) -> bool {
    place::read(&home.stopped()).is_ok_and(|text| text.as_deref() == Some(MARK))
}

/// Whether somebody stopped the home, who waits for the end of all of it.
pub(super) fn is_stopped(home: &Home) -> bool {
    home.stopped().exists() && !has_ended(home)
}

/// Hold this from the decision to end through publication of the mark, or
/// from the start's registry update through the guard's acknowledgement.
/// The guard must never wait here. A start needs it to answer the reload.
pub(super) async fn turn(home: &Home, bound: Duration) -> super::answer::Done<Option<FileLock>> {
    place::take(&home.file("lifetime.lock"), bound).await
}

/// What uses the machines of one process, beside the work that they count
/// themselves: each client, from its request to its end.
pub(super) struct Activity(Mutex<Uses>);

struct Uses {
    now: usize,
    last: Instant,
    closed: bool,
}

/// One user, until it drops.
pub(super) struct InUse<'a>(&'a Activity);

impl Default for Activity {
    fn default() -> Self {
        Self(Mutex::new(Uses { now: 0, last: Instant::now(), closed: false }))
    }
}

impl Activity {
    fn lock(&self) -> MutexGuard<'_, Uses> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One more user; none once the process takes nothing any more.
    pub(super) fn begin(&self) -> Option<InUse<'_>> {
        let mut uses = self.lock();
        if uses.closed {
            return None;
        }
        uses.now += 1;
        Some(InUse(self))
    }

    /// Since when nothing uses it; `busy` tells of what no client waits for.
    pub(super) fn idle(&self, busy: impl FnOnce() -> bool) -> Duration {
        let mut uses = self.lock();
        if uses.now > 0 || busy() {
            uses.last = Instant::now();
        }
        uses.last.elapsed()
    }

    /// Take nothing any more, where nothing used it for `limit`; with none,
    /// in any case.
    pub(super) fn close(&self, limit: Option<Duration>, busy: impl FnOnce() -> bool) -> bool {
        let mut uses = self.lock();
        if let Some(limit) = limit.filter(|_| !uses.closed) {
            if uses.now > 0 || busy() {
                uses.last = Instant::now();
                return false;
            }
            if uses.last.elapsed() < limit {
                return false;
            }
        }
        uses.closed = true;
        true
    }
}

impl Drop for InUse<'_> {
    fn drop(&mut self) {
        let mut uses = self.0.lock();
        uses.now -= 1;
        uses.last = Instant::now();
    }
}

/// What the guard knows of the life of its home.
pub(super) struct Life {
    /// The start of the guard, or the last start or change of the home.
    used: Instant,
    /// When to look again.
    pub(super) next: Instant,
    /// The tries to end the home whose process is gone.
    tries: u32,
}

impl Life {
    pub(super) fn new() -> Life {
        let now = Instant::now();
        Life { used: now, next: now, tries: 0 }
    }

    /// Whether the home ends by itself at all.
    pub(super) fn has_end(registry: &Registry) -> bool {
        registry.until_idle_s > 0 || registry.while_pid.is_some()
    }

    /// Whether the process that the home is for is gone.
    pub(super) fn is_over(registry: &Registry) -> bool {
        registry.while_pid.as_ref().is_some_and(|(pid, birth)| process::is_gone(*pid, birth))
    }

    /// Somebody started or changed the home.
    pub(super) fn used(&mut self) {
        (self.used, self.next) = (Instant::now(), Instant::now());
    }

    /// Whether the home ends now, and why: then the processes that `running`
    /// names take nothing any more.
    pub(super) async fn ends(
        &mut self,
        home: &Home,
        registry: &Registry,
        running: impl Fn() -> Vec<Option<String>>,
    ) -> Option<(String, FileLock)> {
        let Ok(Some(turn)) = turn(home, Duration::ZERO).await else {
            self.next = Instant::now() + SOON;
            return None;
        };
        let mut wait = STANDS;
        if let Some((pid, _)) = &registry.while_pid {
            if Life::is_over(registry) {
                self.tries += 1;
                if finish(home, &running(), None).await || self.tries > TRIES {
                    return Some((format!("the process {pid} is gone"), turn));
                }
                self.next = Instant::now() + SOON;
                return None;
            }
            wait = OWNER;
        }
        if registry.until_idle_s > 0 {
            let limit = Duration::from_secs(registry.until_idle_s);
            match self.idle(home, registry, &running, limit).await {
                None => return Some((format!("nothing used it for {} s", limit.as_secs()), turn)),
                Some(left) => wait = if registry.while_pid.is_some() { wait.min(left) } else { left },
            }
        }
        self.next = Instant::now() + wait;
        None
    }

    /// How long the home has at least; none: it has ended.
    async fn idle(
        &self,
        home: &Home,
        registry: &Registry,
        running: impl Fn() -> Vec<Option<String>>,
        limit: Duration,
    ) -> Option<Duration> {
        let left = limit.saturating_sub(self.used.elapsed());
        if !left.is_zero() {
            return Some(left);
        }
        let now = std::time::SystemTime::now();
        let stands = registry.tunnels.iter().any(|tunnel| {
            let machine = registry.find(&tunnel.machine);
            !home.off(&tunnel.machine).exists()
                && machine.is_some_and(|machine| !gate::expired(machine.settings.valid_until, now))
        });
        if stands {
            return Some(STANDS);
        }
        // One that just starts is asked once it has its name.
        let (wanted, running) = (registry.units(home), running());
        if wanted.iter().any(|unit| !running.contains(unit)) {
            return Some(SOON);
        }
        let asks = running.iter().map(|unit| async move {
            let ask = wire::request("activity", Value::Null);
            let answer = wire::ask(home, Who::of(unit.as_deref()), &ask, ASK).await.ok()?;
            answer["idle_ms"].as_u64().map(Duration::from_millis)
        });
        // No answer is no proof that nothing runs there.
        let idle = futures_util::future::join_all(asks).await.into_iter().min().unwrap_or(Some(limit));
        let left = idle.map_or(SOON, |idle| limit.saturating_sub(idle));
        if !left.is_zero() {
            return Some(left);
        }
        (!finish(home, &running, Some(limit)).await).then_some(SOON)
    }
}

/// Ask each of `running` to take nothing any more, where it was idle for
/// `limit`; whether all do.
async fn finish(home: &Home, running: &[Option<String>], limit: Option<Duration>) -> bool {
    let idle_ms = limit.map(|limit| u64::try_from(limit.as_millis()).unwrap_or(u64::MAX));
    let asks = running.iter().map(|unit| async move {
        let ask = wire::request("finish", json!({"idle_ms": idle_ms}));
        wire::ask(home, Who::of(unit.as_deref()), &ask, ASK).await.is_ok_and(|answer| wire::yes(&answer))
    });
    futures_util::future::join_all(asks).await.into_iter().all(|yes| yes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The last word of a process: in use or used just now, it goes on; once
    /// it said yes, nobody begins.
    #[tokio::test(start_paused = true)]
    async fn a_process_ends_only_where_nothing_used_it_for_the_time() {
        let limit = Some(Duration::from_secs(5));
        let after = |seconds| tokio::time::sleep(Duration::from_secs(seconds));
        let activity = Activity::default();
        after(5).await;
        let user = activity.begin().unwrap();
        after(60).await;
        assert!(!activity.close(limit, || false), "a client is there");
        drop(user);
        after(4).await;
        assert!(!activity.close(limit, || false), "it was used 4 s ago");
        after(1).await;
        assert!(!activity.close(limit, || true), "a command runs with no client");
        after(4).await;
        assert_eq!(activity.idle(|| false), Duration::from_secs(4));
        after(1).await;
        assert!(activity.close(limit, || false));
        assert!(activity.begin().is_none());
        let other = Activity::default();
        let _user = other.begin();
        assert!(other.close(None, || true), "the process that it was for is gone");
    }

    /// A number that the system gave to another process is no life of the
    /// first one.
    #[tokio::test]
    async fn a_home_ends_with_its_process_and_not_with_its_number() {
        let dir = super::super::tests::scratch("owner");
        let home = Home::open(&dir, true).unwrap();
        let pid = std::process::id();
        let birth = process::born(pid);
        if !birth.is_empty() {
            let mut life = Life::new();
            let mut registry = Registry { while_pid: Some((pid, birth)), ..Registry::default() };
            assert!(life.ends(&home, &registry, Vec::new).await.is_none());
            registry.while_pid = Some((pid, "another birth".into()));
            let start = turn(&home, Duration::ZERO).await.unwrap().unwrap();
            assert!(life.ends(&home, &registry, Vec::new).await.is_none());
            drop(start);
            let (_why, ending) = life.ends(&home, &registry, Vec::new).await.unwrap();
            assert!(turn(&home, Duration::ZERO).await.unwrap().is_none());
            drop(ending);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_mark_of_a_stop_is_another_one() {
        let dir = super::super::tests::scratch("life-mark");
        let home = Home::open(&dir, true).unwrap();
        assert!(!is_stopped(&home));
        mark(&home).unwrap();
        assert!(home.stopped().exists() && !is_stopped(&home));
        assert!(super::super::spawn::guard_once(&home).unwrap().is_none());
        place::mark(&home.stopped()).unwrap();
        assert!(is_stopped(&home));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
