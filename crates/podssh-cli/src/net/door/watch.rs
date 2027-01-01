//! The thread that looks at the lists of the door (`super::lists`), one for the
//! process, as another process changes them (`podssh net take`, an editor); at
//! once when this process takes a newer document. No runtime: a file of a dead
//! file server holds this thread alone, never a session, and a second thread
//! says so.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::{Mutex, Once, PoisonError};
use std::time::{Duration, Instant};

use super::lists::{at, keys, lists, serials, List, Same, LOOK, WAKE};
use crate::net::store::{self, Place};

/// How long one look may take before the node says that it waits.
const SLOW: Duration = Duration::from_secs(30);

/// The file that a look reads now, and since when the look goes.
static READING: Mutex<Option<(Instant, String)>> = Mutex::new(None);

fn reading() -> std::sync::MutexGuard<'static, Option<(Instant, String)>> {
    READING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let named = |name: &str| std::thread::Builder::new().name(name.into());
        if let Err(e) = named("podssh-door").spawn(run) {
            podssh_ssh::err_line!(
                "podssh: no thread looks at the lists of the door ({}): an open session does not follow a change",
                podssh_ws::text::said(&e)
            );
        }
        // With none, a slow look is not said, and nothing else changes.
        let _ = named("podssh-door-slow").spawn(|| {
            let mut slow = Slow::default();
            loop {
                std::thread::sleep(SLOW / 3);
                if let Some(line) = slow.line(reading().clone(), Instant::now()) {
                    podssh_ssh::err_line!("podssh: the door: {line}");
                }
            }
        });
    });
}

fn run() {
    let mut told = false;
    loop {
        let ask = unharmed(look, &mut told, &|line| podssh_ssh::err_line!("podssh: the door: {line}"));
        *reading() = None;
        if ask {
            lists().changed_at = Some(Instant::now());
            podssh_relay::e2e::door().changed();
        }
        let lists = lists();
        if !lists.asked && !lists.changed {
            drop(WAKE.wait_timeout(lists, LOOK));
        }
    }
}

/// `look`, whose panic ends no thread: it is said once, and the open sessions
/// are asked, as a change that it found can be lost.
fn unharmed(look: impl FnOnce() -> bool, told: &mut bool, say: &dyn Fn(&str)) -> bool {
    catch_unwind(AssertUnwindSafe(look)).unwrap_or_else(|_| {
        if !std::mem::replace(told, true) {
            say("a look at its lists failed by a fault of podssh; the next look goes on");
        }
        true
    })
}

/// What was said of a look that takes long.
#[derive(Default)]
struct Slow {
    said: bool,
}

impl Slow {
    /// The line for a look that reads `now_reading`, once until a look was
    /// quick again.
    fn line(&mut self, now_reading: Option<(Instant, String)>, now: Instant) -> Option<String> {
        let slow = now_reading.filter(|(since, _)| now.duration_since(*since) >= SLOW);
        let Some((_, file)) = slow else {
            self.said = false;
            return None;
        };
        (!std::mem::replace(&mut self.said, true)).then(|| {
            format!(
                "{file} does not answer for {} s: the open sessions go on by the last good lists, and no change of a \
                 list ends one until it answers",
                SLOW.as_secs()
            )
        })
    }
}

/// One look at each file: whether the open sessions must be asked.
fn look() -> bool {
    let (nets, allows, revoked, mut ask) = {
        let mut lists = lists();
        lists.asked = false;
        let ask = std::mem::take(&mut lists.changed);
        fn places<K: Clone, T>(all: &[List<K, T>]) -> Vec<(K, u64)> {
            all.iter().map(|list| (list.at.clone(), list.seen)).collect()
        }
        (places(&lists.nets), places(&lists.allows), places(&lists.revoked), ask)
    };
    let since = Instant::now();
    let file = |shown: &str| *reading() = Some((since, shown.to_string()));
    let shown = |path: &Path| path.display().to_string();
    let mut say = Vec::new();
    // Each file is read before the lock is taken: a file that does not answer
    // must hold no session. A new session's reading that came meanwhile is
    // newer, and the next look reads again.
    for (place, seen) in nets {
        let shown = match &place {
            Place::File(path) => format!("the net's document {}", path.display()),
            _ => "the net's document".to_string(),
        };
        file(&shown);
        let got = store::latest_at(&place);
        if let Ok(Some(held)) = &got {
            crate::net::latch::note_each(&held.signed);
        }
        ask |= note(&mut lists().nets, (&place, seen), got, &shown, &mut say);
    }
    for (path, seen) in allows {
        file(&shown(&path));
        let got = keys(&path);
        ask |= note(&mut lists().allows, (&path, seen), got, &shown(&path), &mut say);
    }
    for (path, seen) in revoked {
        file(&shown(&path));
        let got = serials(&path);
        ask |= note(&mut lists().revoked, (&path, seen), got, &shown(&path), &mut say);
    }
    for line in say {
        podssh_ssh::err_line!("podssh: the door: {line}");
    }
    ask
}

fn note<K: PartialEq, T: Same>(
    all: &mut [List<K, T>],
    (place, seen): (&K, u64),
    got: Result<Option<T>, String>,
    shown: &str,
    say: &mut Vec<String>,
) -> bool {
    let Some(list) = at(all, place).filter(|list| list.seen == seen) else { return false };
    let (ask, line) = list.looked(got, shown, Instant::now());
    say.extend(line);
    ask
}

#[cfg(test)]
#[path = "watch_tests.rs"]
pub(super) mod tests;
