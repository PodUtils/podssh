//! How many dials a home does at once, and whose is next.
//!
//! - Toward one SSH server four at most, always: an sshd drops logins that are
//!   not done yet from ten on (`MaxStartups`), and other clients need some of
//!   them.
//! - Through one helper program or one relay, to servers that this end does
//!   not know, four to begin with. Each login that worked makes room for two
//!   more, and each dial that failed halves it, to four at the least: what
//!   carries the load is found out, not guessed.
//! - A machine that a command waits for goes before one that nobody waits for,
//!   and does not wait for the room of the helper to grow.
//! - `mux start --dials N` says the number for the whole home in its place.
//! - No dial holds the others up by hanging. A place through a helper is for
//!   the start alone: once the program runs and waits for its network it loads
//!   little. A dial that has no answer for longer than the slow ones need
//!   gives up each place. An sshd that had heard of it would have sent its
//!   greeting, so it is no login that a server counts.
//! - So many programs are there at the most: [`WIDEST`] dials, or `--dials`,
//!   and [`HUNG`] that hang. One takes some 16 MB where it is stock `ssh`
//!   over a tunnel program. Beyond that a hung one keeps its place.
//! - Who waited first is first, so a machine whose dials hang again and again
//!   comes after each one that was not tried yet.
//!
//! The machines of one process share a [`Dials`]. File locks count beyond the
//! process, where a home has several: the system frees the lock of a holder
//! that died, so no dead process keeps a place.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pod_core::lock::{FileLock, Mode};
use tokio::sync::Notify;

use crate::mux::engine::link::{self, BoxFuture, Hurry, Toward};

/// The dials toward one server, and the first ones through one helper.
pub const MOST: usize = 4;
/// The most through one helper, and in one process.
pub const WIDEST: usize = 32;
/// The dials that hang and hold nobody up, in one process.
pub const HUNG: usize = 16;
/// What `--dials` takes.
pub const GIVEN_MOST: u32 = 64;
/// More room through a helper after each login that worked.
const MORE: usize = 2;
/// How often a dial that waits looks for a place that another process gave
/// back.
const STEP: Duration = Duration::from_millis(60);
/// The names of the locks are so many at most, whatever servers a home knows:
/// two servers with one name share their places.
const NAMES: u64 = 64;

/// The longest pause before something that ended is started again.
pub const PAUSE_MOST: Duration = Duration::from_secs(30);

/// The pause before the next start after `failures` short runs.
pub fn pause(failures: u32) -> Duration {
    (Duration::from_millis(200) * failures.saturating_mul(failures)).min(PAUSE_MOST)
}

/// What the dials of one kind share: a server, or a helper.
#[derive(Debug, Clone, Copy)]
struct Group {
    runs: usize,
    /// The room through a helper.
    width: usize,
}

impl Default for Group {
    fn default() -> Group {
        Group { runs: 0, width: MOST }
    }
}

struct Waiter {
    id: u64,
    toward: Toward,
    hurry: Hurry,
}

#[derive(Default)]
struct State {
    /// `--dials`.
    given: Option<usize>,
    servers: BTreeMap<String, Group>,
    helpers: BTreeMap<String, Group>,
    runs: usize,
    hung: usize,
    waiters: Vec<Waiter>,
    next: u64,
}

impl State {
    /// The room for a dial `toward`, by the file locks' numbers: none where
    /// this process itself has no place for it now.
    fn room(&self, toward: &Toward, hurry: bool) -> Option<Room> {
        let most = self.given.unwrap_or(WIDEST);
        let server = toward.server.as_ref().map(|name| self.servers.get(name).copied().unwrap_or_default());
        let helper = toward.through.as_ref().map(|name| self.helpers.get(name).copied().unwrap_or_default());
        let width = |group: Group| match self.given {
            Some(given) => given,
            None if hurry => WIDEST,
            None => group.width,
        };
        let fits = self.runs < most
            && server.is_none_or(|group| group.runs < MOST.min(most))
            && helper.is_none_or(|group| group.runs < width(group));
        fits.then(|| Room { server: MOST.min(most), helper: helper.map_or(0, width) })
    }

    /// Whether another dial that waits could have the place that the one of
    /// `id` would take: one that a command waits for, or one that came first.
    fn yields(&self, id: u64, toward: &Toward, hurry: bool) -> bool {
        let full = self.runs + 1 >= self.given.unwrap_or(WIDEST);
        self.waiters.iter().any(|other| {
            let before = (!other.hurry.is(), other.id) < (!hurry, id);
            before && (full || other.toward.shares(toward)) && self.room(&other.toward, other.hurry.is()).is_some()
        })
    }

    fn groups(&mut self, toward: &Toward) -> impl Iterator<Item = &mut Group> {
        let server = toward.server.clone().map(|name| self.servers.entry(name).or_default());
        let helper = toward.through.clone().map(|name| self.helpers.entry(name).or_default());
        server.into_iter().chain(helper)
    }
}

/// How many locks of each name may be tried.
struct Room {
    server: usize,
    helper: usize,
}

/// The dials of the machines of one process.
pub struct Dials {
    dir: PathBuf,
    state: Mutex<State>,
    freed: Notify,
}

/// One dial's place, given back when it drops.
pub struct Ticket {
    dials: Arc<Dials>,
    /// What is still held: the server's place, and the helper's.
    toward: Toward,
    helper: Option<String>,
    server_lock: Option<FileLock>,
    helper_lock: Option<FileLock>,
    hangs: bool,
    /// It has its locks too: only such a place is news for who waits.
    whole: bool,
}

impl Ticket {
    /// Give the helper's place back.
    fn leave_helper(&mut self, state: &mut State) {
        self.helper_lock = None;
        if let Some(group) = self.toward.through.take().and_then(|name| state.helpers.get_mut(&name)) {
            group.runs -= 1;
        }
    }

    /// And the server's.
    fn leave_server(&mut self, state: &mut State) {
        self.server_lock = None;
        if let Some(name) = self.toward.server.take() {
            // A server that nobody dials is forgotten; a helper's room is kept.
            if let Some(group) = state.servers.get_mut(&name) {
                group.runs -= 1;
                if group.runs == 0 {
                    state.servers.remove(&name);
                }
            }
        }
    }
}

impl link::Place for Ticket {
    fn started(&mut self) {
        let dials = self.dials.clone();
        self.leave_helper(&mut dials.lock());
        dials.freed.notify_waiters();
    }

    fn hangs(&mut self) {
        let dials = self.dials.clone();
        let mut state = dials.lock();
        if state.hung >= HUNG {
            return;
        }
        self.hangs = true;
        (state.runs, state.hung) = (state.runs - 1, state.hung + 1);
        self.leave_helper(&mut state);
        self.leave_server(&mut state);
        drop(state);
        dials.freed.notify_waiters();
    }

    fn ended(self: Box<Self>, connected: bool) {
        if let Some(name) = &self.helper {
            let mut state = self.dials.lock();
            let group = state.helpers.entry(name.clone()).or_default();
            group.width = if connected { (group.width + MORE).min(WIDEST) } else { (group.width / 2).max(MOST) };
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let dials = self.dials.clone();
        let mut state = dials.lock();
        match self.hangs {
            true => state.hung -= 1,
            false => state.runs -= 1,
        }
        self.leave_helper(&mut state);
        self.leave_server(&mut state);
        drop(state);
        if self.whole {
            dials.freed.notify_waiters();
        }
    }
}

/// A dial that waits; it waits no more once this drops.
struct Waits<'a>(&'a Dials, u64);

impl Drop for Waits<'_> {
    fn drop(&mut self) {
        self.0.lock().waiters.retain(|waiter| waiter.id != self.1);
    }
}

impl Dials {
    /// Those of the home at `dir`; `given` is `--dials`.
    pub fn of(dir: &Path, given: Option<u32>) -> Arc<Dials> {
        let state = State { given: number(given), ..State::default() };
        Arc::new(Dials { dir: dir.join("run").join("dials"), state: Mutex::new(state), freed: Notify::new() })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `--dials` from now on; what dials goes on.
    pub fn give(&self, given: Option<u32>) {
        self.lock().given = number(given);
        self.freed.notify_waiters();
    }

    /// A place now for the dial of `id`, or none.
    fn try_take(self: &Arc<Self>, id: u64, toward: &Toward, hurry: bool) -> Option<Ticket> {
        let room = {
            let mut state = self.lock();
            let room = state.room(toward, hurry)?;
            if state.yields(id, toward, hurry) {
                return None;
            }
            // Counted before the files are tried, with no lock held then.
            state.runs += 1;
            state.groups(toward).for_each(|group| group.runs += 1);
            room
        };
        let mut ticket = Ticket {
            dials: self.clone(),
            toward: toward.clone(),
            helper: toward.through.clone(),
            server_lock: None,
            helper_lock: None,
            hangs: false,
            whole: false,
        };
        if let Some(name) = &toward.server {
            ticket.server_lock = self.file(name, room.server)?;
        }
        if let Some(name) = &toward.through {
            ticket.helper_lock = self.file(name, room.helper)?;
        }
        ticket.whole = true;
        Some(ticket)
    }

    /// One of the `most` file locks of `name`: none where other processes have
    /// them all. A home that takes no lock at all gives an empty one: a
    /// machine that nobody dials helps nobody.
    fn file(&self, name: &str, most: usize) -> Option<Option<FileLock>> {
        let _ = podssh_relay::cache::own_dir(&self.dir);
        let name = crate::mux::place::digest(name.as_bytes()) % NAMES;
        // Not each process from the first file, as they start together.
        let first = std::process::id() as usize;
        let mut broken = 0;
        for at in 0..most {
            let file = self.dir.join(format!("{name}-{}.lock", (first + at) % most + 1));
            match FileLock::try_lock(&file, Mode::Exclusive) {
                Ok(Some(lock)) => return Some(Some(lock)),
                Ok(None) => {}
                Err(_) => broken += 1,
            }
        }
        (broken == most).then_some(None)
    }

    /// A place, waiting as long as it takes.
    pub(crate) async fn take(self: &Arc<Self>, toward: Toward, hurry: Hurry) -> Ticket {
        let id = {
            let mut state = self.lock();
            state.next += 1;
            let id = state.next;
            state.waiters.push(Waiter { id, toward: toward.clone(), hurry: hurry.clone() });
            id
        };
        let _waits = Waits(self, id);
        loop {
            let freed = self.freed.notified();
            if let Some(ticket) = self.try_take(id, &toward, hurry.is()) {
                return ticket;
            }
            let _ = tokio::time::timeout(STEP, freed).await;
        }
    }
}

fn number(given: Option<u32>) -> Option<usize> {
    given.and_then(|n| usize::try_from(n).ok()).filter(|n| *n > 0)
}

/// The places for the one machine of a process.
pub struct Slots(Arc<Dials>);

impl Slots {
    /// For a mux of one host in the home at `dir`.
    pub fn alone(dir: &Path) -> Slots {
        Slots(Dials::of(dir, None))
    }
}

impl link::Slots for Slots {
    fn take(&self, toward: Toward, hurry: Hurry) -> BoxFuture<'_, link::Ticket> {
        Box::pin(async { Box::new(self.0.take(toward, hurry).await) as link::Ticket })
    }
}

#[cfg(test)]
#[path = "slots_tests.rs"]
mod tests;
